//! Danh sách thiết bị và bản đồ sóng (bản Rust của zb_devices.c).
//!
//! - Nhận diện: khi thiết bị vào mạng (hoặc lần đầu gateway nghe thấy nó), đọc một loạt thuộc tính của cluster Basic
//!   trong một lệnh, giống gateway Tuya: nhiều thiết bị Tuya chỉ chạy đúng sau khi được đọc kiểu này.
//! - Bản đồ sóng: đọc bảng hàng xóm của gateway, rồi hỏi lần lượt từng router (Mgmt_Lqi_req) xem nó nghe thấy ai,
//!   chất lượng sóng (LQI 0–255) bao nhiêu. Thiết bị chạy pin không trả lời lệnh này; nó hiện qua router cha.
//! - Hàm có hậu tố `_zb` phải chạy khi đang giữ khoá Zigbee (callback của stack, hoặc `zigbee::locked`).
//!   Thứ tự khoá luôn là: Zigbee trước, `ST` sau.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use log::{info, warn};
use zgw_core::device::*;
use zgw_core::{eui64, gw_lqi, store, zcl};

use crate::nvs::Nvs;
use crate::sched;
use crate::util::now_us;
use crate::zigbee::{self, Frame, LqiRsp, OnOff};

const TAG: &str = "ZB_DEV";
const NS: &str = "zbdev";
const INTERVIEW_TRIES: u8 = 5;
const INTERVIEW_GAP_US: i64 = 20_000_000;
const MAP_FIRST_MS: u64 = 20_000;
/// Mỗi router chỉ 1–2 gói nhỏ, quét dày để số sóng không bị cũ
const MAP_PERIOD_MS: u64 = 5 * 60 * 1000;
const MAP_REQ_TIMEOUT_MS: u64 = 6000;
const TICK_MS: u64 = 30_000;
const SETUP_GAP_US: i64 = 3_000_000;
/// Một bước thiết lập không có trả lời thì bỏ thiết bị, thử lại sau
const MS_STEP_TIMEOUT_MS: u64 = 8000;
const MS_RETRY_US: i64 = 5 * 60 * 1_000_000;
/// Thiết bị cắm điện im lặng quá lâu thì đọc lại trạng thái
const POLL_STALE_US: i64 = 60_000_000;
/// Chờ trả lời một lần đọc định kỳ
const READ_WAIT_US: i64 = 10_000_000;
const OFFLINE_MISSES: u8 = 3;
const CMD_TIMEOUT_MS: u64 = 3000;
const CMD_SLOTS: usize = 8;
pub const FRAME_LOG: usize = 32;
pub const FRAME_BYTES: usize = 24;

const READ_ONOFF: &[u16] = &[0x0000];
const READ_ELEC: &[u16] = &[0x050B, 0x0505, 0x0508];
const READ_ELEC_DIV: &[u16] = &[0x0604, 0x0605, 0x0600, 0x0601, 0x0602, 0x0603];
const READ_METER: &[u16] = &[0x0000];
const READ_METER_DIV: &[u16] = &[0x0301, 0x0302];
const T_BOOL: u8 = 0x10;
const T_UINT16: u8 = 0x21;
const T_UINT48: u8 = 0x25;
const T_INT16: u8 = 0x29;

#[derive(Clone, Copy)]
pub struct Link {
    /// Thiết bị đo (router/coordinator)
    pub from: u16,
    /// Thiết bị nó nghe thấy
    pub to: u16,
    /// 0–255, càng cao càng tốt
    pub lqi: u8,
    /// 0 cha, 1 con, 2 anh em, 3 khác
    pub relation: u8,
}

#[derive(Clone, Copy, Default)]
pub struct MapInfo {
    pub scanning: bool,
    /// Lúc quét xong lần gần nhất, 0 = chưa quét
    pub scanned_us: i64,
    pub routers_total: u8,
    /// Router không trả lời
    pub routers_failed: u8,
}

/// Gói ZCL nhận gần đây (để gỡ lỗi thiết bị lạ qua web)
#[derive(Clone)]
pub struct FrameLog {
    pub us: i64,
    pub src: u16,
    pub src_ep: u8,
    pub cluster: u16,
    pub cmd: u8,
    pub fc: u8,
    pub rssi: i8,
    pub lqi: u8,
    /// Độ dài payload thật, `data` chỉ chép tối đa FRAME_BYTES
    pub len: u16,
    pub data: Vec<u8>,
}

/// Thiết bị cắm điện đang được thiết lập (mỗi lúc một thiết bị)
#[derive(Default)]
struct Ms {
    busy: bool,
    addr: u16,
    /// 0 hỏi endpoint, 1 bind
    phase: u8,
    step: usize,
    /// Chống callback / hết giờ của yêu cầu cũ
    seq: u32,
}

#[derive(Clone, Copy)]
struct PendingCmd {
    addr: u16,
    ep: u8,
    cmd: OnOff,
    seq: u32,
    ieee: [u8; 8],
}

struct St {
    devs: Vec<Device>,
    links: Vec<Link>,
    map: MapInfo,
    /// Router cần hỏi trong lần quét hiện tại
    queue: Vec<u16>,
    queue_pos: usize,
    req_seq: u32,
    frames: VecDeque<FrameLog>,
    ms: Ms,
    cmds: [Option<PendingCmd>; CMD_SLOTS],
    cmd_seq: u32,
}

static ST: Mutex<St> = Mutex::new(St {
    devs: Vec::new(),
    links: Vec::new(),
    map: MapInfo { scanning: false, scanned_us: 0, routers_total: 0, routers_failed: 0 },
    queue: Vec::new(),
    queue_pos: 0,
    req_seq: 0,
    frames: VecDeque::new(),
    ms: Ms { busy: false, addr: 0, phase: 0, step: 0, seq: 0 },
    cmds: [None; CMD_SLOTS],
    cmd_seq: 0,
});

fn st() -> std::sync::MutexGuard<'static, St> {
    ST.lock().unwrap()
}

fn emit_simple(t: &str) {
    zigbee::emit(&format!("{{\"type\":\"{t}\"}}"));
}

// ---------- Lưu / đọc flash ----------
static SAVE_GEN: AtomicU32 = AtomicU32::new(0);

/// Lưu sau 2 giây (gộp nhiều thay đổi liền nhau thành một lần ghi flash).
fn schedule_save() {
    let g = SAVE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    sched::after(2000, move || {
        if SAVE_GEN.load(Ordering::SeqCst) == g {
            save();
        }
    });
}

fn save() {
    let (devs, eps) = {
        let s = st();
        (store::encode_devs(&s.devs), store::encode_eps(&s.devs))
    };
    let Ok(h) = Nvs::open(NS, true) else { return };
    let _ = h.set_u8("ver", store::DEVS_VERSION);
    let r = if devs.is_empty() { h.erase_key("devs") } else { h.set_blob("devs", &devs) };
    let _ = h.set_u8("eps_ver", store::EPS_VERSION);
    if let Err(e) = if eps.is_empty() { h.erase_key("eps") } else { h.set_blob("eps", &eps) } {
        warn!(target: TAG, "Lưu endpoint lỗi: {e}");
    }
    match r {
        Ok(()) => {
            let _ = h.commit();
        }
        Err(e) => warn!(target: TAG, "Lưu danh sách thiết bị lỗi: {e}"),
    }
}

/// Gọi trước khi bật Zigbee: đọc danh sách đã lưu.
pub fn init() {
    let mut s = st();
    if let Ok(h) = Nvs::open(NS, false) {
        if h.get_u8("ver") == Some(store::DEVS_VERSION) {
            if let Some(d) = h.get_blob("devs").and_then(|b| store::decode_devs(&b)) {
                s.devs = d;
            }
        }
        if h.get_u8("eps_ver") == Some(store::EPS_VERSION) {
            for (ieee, eps) in h.get_blob("eps").and_then(|b| store::decode_eps(&b)).unwrap_or_default() {
                if let Some(d) = s.devs.iter_mut().find(|d| d.ieee == ieee) {
                    d.eps_done = true;
                    d.eps = eps;
                }
            }
        }
    }
    info!(target: TAG, "Đã nhớ {} thiết bị", s.devs.len());
}

// ---------- Bảng thiết bị ----------
impl St {
    fn find_short(&self, a: u16) -> Option<usize> {
        self.devs.iter().position(|d| d.short_addr == a)
    }

    fn find_ieee(&self, ieee: &[u8; 8]) -> Option<usize> {
        self.devs.iter().position(|d| &d.ieee == ieee)
    }

    /// Thêm hoặc cập nhật thiết bị theo IEEE. None nếu đầy. `changed` = có gì cần lưu.
    fn upsert(&mut self, ieee: [u8; 8], short_addr: u16, typ: DevType, changed: &mut bool) -> Option<usize> {
        let i = match self.find_ieee(&ieee) {
            Some(i) => i,
            None => {
                if self.devs.len() >= DEV_MAX {
                    return None;
                }
                self.devs.push(Device::new(ieee, short_addr));
                *changed = true;
                self.devs.len() - 1
            }
        };
        if self.devs[i].short_addr != short_addr {
            // Địa chỉ ngắn đổi (thiết bị vào lại mạng): bỏ bản ghi cũ trùng địa chỉ nếu có
            if let Some(o) = self.find_short(short_addr).filter(|&o| o != i) {
                self.devs[o].short_addr = NO_ADDR;
            }
            self.devs[i].short_addr = short_addr;
            *changed = true;
        }
        if typ != DevType::Unknown && self.devs[i].dev_type != typ {
            self.devs[i].dev_type = typ;
            *changed = true;
        }
        Some(i)
    }
}

fn map_nwk_type(t: u8) -> DevType {
    match t {
        1 => DevType::Router,
        2 => DevType::EndDevice,
        _ => DevType::Unknown,
    }
}

// ---------- Nhận diện (đọc cluster Basic) ----------
fn send_interview_zb(d: &mut Device) {
    // Đọc nhiều thuộc tính trong một lần như gateway Tuya: hãng, phiên bản ZCL, phiên bản app, model, nguồn điện,
    // 0xFFFE (thuộc tính riêng Tuya hay hỏi)
    d.interview_tries += 1;
    d.interview_sent_us = now_us();
    let ok = zigbee::read_attrs(d.short_addr, 1, CL_BASIC, &[0x0004, 0x0000, 0x0001, 0x0005, 0x0007, 0xFFFE]);
    info!(
        target: TAG,
        "Nhận diện thiết bị 0x{:04x} (lần {}){}",
        d.short_addr,
        d.interview_tries,
        if ok { "" } else { ": gửi lỗi" }
    );
}

fn interview_due(d: &Device) -> bool {
    !d.interviewed
        && d.short_addr != NO_ADDR
        && d.interview_tries < INTERVIEW_TRIES
        && now_us() - d.interview_sent_us > INTERVIEW_GAP_US
}

// ---------- Cảm biến chạy pin: bind và đọc giá trị ban đầu ----------
/// Mỗi lần cảm biến thức làm một bước (thiết bị ngủ không nhận được nhiều lệnh dồn): bind cluster về gateway để nó
/// gửi báo cáo về đây, rồi đọc giá trị ban đầu. (bind?, cluster, thuộc tính cần đọc)
const SETUP_STEPS: &[(bool, u16, &[u16])] = &[
    (true, CL_TEMP, &[]),
    (true, CL_HUMIDITY, &[]),
    (true, CL_POWER, &[]),
    (false, CL_TEMP, &[0x0000]),
    (false, CL_HUMIDITY, &[0x0000]),
    (false, CL_POWER, &[0x0021, 0x0020]),
];

fn bind_rsp_cb(res: Option<u8>, ctx: u32) {
    let addr = (ctx & 0xFFFF) as u16;
    let step = (ctx >> 16) as u8;
    let mut s = st();
    let Some(i) = s.find_short(addr) else { return };
    let d = &mut s.devs[i];
    if d.setup_step != step {
        return;
    }
    let cluster = SETUP_STEPS[step as usize].1;
    match res {
        Some(status) => {
            info!(target: TAG, "Bind cluster 0x{cluster:04x} của 0x{addr:04x}: trạng thái 0x{status:02x}");
            d.setup_step += 1; // kể cả thiết bị báo không hỗ trợ: bỏ qua bước này
            d.setup_sent_us = 0; // nó đang thức: làm bước sau luôn
            setup_next_zb(d);
        }
        None => warn!(target: TAG, "Bind cluster 0x{cluster:04x} của 0x{addr:04x} không có trả lời, thử lại lần thức sau"),
    }
}

/// Gọi khi đang giữ khoá Zigbee và ST, ngay lúc vừa nghe thấy thiết bị (nó đang thức).
fn setup_next_zb(d: &mut Device) {
    if !d.interviewed
        || d.dev_type != DevType::EndDevice
        || !d.is_climate()
        || d.setup_step as usize >= SETUP_STEPS.len()
        || now_us() - d.setup_sent_us < SETUP_GAP_US
    {
        return;
    }
    let (bind, cluster, attrs) = SETUP_STEPS[d.setup_step as usize];
    d.setup_sent_us = now_us();
    if bind {
        let ctx = d.short_addr as u32 | (d.setup_step as u32) << 16;
        let ok = zigbee::bind_req(d.short_addr, d.ieee, 1, cluster, bind_rsp_cb, ctx);
        info!(
            target: TAG,
            "Bind cluster 0x{cluster:04x} của 0x{:04x} về gateway{}",
            d.short_addr,
            if ok { "" } else { ": gửi lỗi" }
        );
    } else {
        zigbee::read_attrs(d.short_addr, 1, cluster, attrs);
        info!(target: TAG, "Đọc số đo cluster 0x{cluster:04x} của 0x{:04x}", d.short_addr);
        d.setup_step += 1; // đọc không cần chờ: giá trị về lúc nào nhận lúc đó, thiết bị cũng tự báo định kỳ
    }
}

// ---------- Thiết bị cắm điện: endpoint, bind, báo cáo ----------
// Công tắc, ổ cắm luôn thức nên làm hết các bước một lượt, mỗi lúc một thiết bị:
// 1. Chưa biết endpoint: Active_EP_req, rồi Simple_Desc_req từng endpoint, lưu flash.
// 2. Mỗi endpoint có On/Off, và endpoint đầu tiên có 0x0B04 / 0x0702: bind về gateway, cài báo cáo, đọc giá trị ban
//    đầu. Làm lại mỗi lần gateway khởi động để web có trạng thái ngay.

fn send_read_zb(addr: u16, ep: u8, cluster: u16, attrs: &[u16]) {
    if !zigbee::read_attrs(addr, ep, cluster, attrs) {
        warn!(target: TAG, "Gửi lệnh đọc cluster 0x{cluster:04x} tới 0x{addr:04x}/{ep} lỗi");
    }
}

fn send_report_cfg_zb(addr: u16, ep: u8, cluster: u16, recs: &[zigbee::ReportCfg]) {
    if !zigbee::config_report(addr, ep, cluster, recs) {
        warn!(target: TAG, "Gửi lệnh cài báo cáo cluster 0x{cluster:04x} tới 0x{addr:04x}/{ep} lỗi");
    }
}

/// Cài báo cáo và đọc giá trị ban đầu của một cluster (sau khi bind)
fn configure_cluster_zb(addr: u16, ep: u8, cluster: u16) {
    match cluster {
        CL_ONOFF => {
            send_report_cfg_zb(addr, ep, cluster, &[(0x0000, T_BOOL, 0, 600, 0)]);
            send_read_zb(addr, ep, cluster, READ_ONOFF);
        }
        CL_ELEC => {
            // Ngưỡng tính theo đơn vị thô của thiết bị (TS011F: 1 W, 1 V, 1 mA)
            send_report_cfg_zb(
                addr,
                ep,
                cluster,
                &[(0x050B, T_INT16, 5, 300, 1), (0x0505, T_UINT16, 5, 300, 2), (0x0508, T_UINT16, 5, 300, 10)],
            );
            send_read_zb(addr, ep, cluster, READ_ELEC_DIV);
            send_read_zb(addr, ep, cluster, READ_ELEC);
        }
        CL_METER => {
            send_report_cfg_zb(addr, ep, cluster, &[(0x0000, T_UINT48, 10, 600, 1)]);
            send_read_zb(addr, ep, cluster, READ_METER_DIV);
            send_read_zb(addr, ep, cluster, READ_METER);
        }
        _ => {}
    }
}

fn ms_fail(s: &mut St, i: usize, why: &str) {
    let d = &mut s.devs[i];
    warn!(target: TAG, "Thiết lập thiết bị 0x{:04x} dừng: {why}, thử lại sau 5 phút", d.short_addr);
    d.ms_state = MsState::Failed;
    d.ms_us = now_us();
    s.ms.busy = false;
}

fn ms_timeout(seq: u32) {
    zigbee::locked(|| {
        let mut s = st();
        if s.ms.busy && s.ms.seq == seq {
            if let Some(i) = s.find_short(s.ms.addr) {
                ms_fail(&mut s, i, "không có trả lời");
            }
            s.ms.busy = false;
            ms_kick_zb(&mut s);
        }
    });
}

/// Gửi bước hiện tại của thiết bị đang thiết lập. false nếu thiết bị đã xong / dừng (ms.busy = false).
fn ms_step_zb(s: &mut St, i: usize) -> bool {
    s.ms.seq += 1;
    let ctx = s.ms.seq;
    let addr = s.devs[i].short_addr;
    let mut ok = true;
    if s.ms.phase == 0 {
        let step = s.ms.step;
        if step == 0 {
            ok = zigbee::active_ep_req(addr, active_ep_cb, ctx);
            info!(target: TAG, "Hỏi endpoint của 0x{addr:04x}");
        } else if step - 1 < s.devs[i].eps.len() {
            ok = zigbee::simple_desc_req(addr, s.devs[i].eps[step - 1].ep, simple_desc_cb, ctx);
        } else {
            let d = &mut s.devs[i];
            d.eps_done = true;
            info!(
                target: TAG,
                "Thiết bị 0x{addr:04x}: {} endpoint, On/Off {}, đo điện {}",
                d.eps.len(),
                if d.has_cluster(CL_ONOFF) { "có" } else { "không" },
                if d.has_cluster(CL_ELEC) || d.has_cluster(CL_METER) { "có" } else { "không" }
            );
            schedule_save();
            emit_simple("devices");
            s.ms.phase = 1;
            s.ms.step = 0;
        }
    }
    if s.ms.phase == 1 {
        let t = s.devs[i].bind_targets();
        if s.ms.step >= t.len() {
            s.devs[i].ms_state = MsState::Done;
            s.ms.busy = false;
            info!(target: TAG, "Thiết lập xong thiết bị 0x{addr:04x}");
            return false;
        }
        let (ep, cluster) = t[s.ms.step];
        ok = zigbee::bind_req(addr, s.devs[i].ieee, ep, cluster, ms_bind_cb, ctx);
        info!(target: TAG, "Bind cluster 0x{cluster:04x} endpoint {ep} của 0x{addr:04x} về gateway");
    }
    if !ok {
        ms_fail(s, i, "gửi lệnh lỗi");
        return false;
    }
    sched::after(MS_STEP_TIMEOUT_MS, move || ms_timeout(ctx));
    true
}

/// Bắt đầu thiết lập thiết bị cắm điện kế tiếp nếu đang rảnh. Gọi khi giữ khoá Zigbee và ST.
fn ms_kick_zb(s: &mut St) {
    let now = now_us();
    while !s.ms.busy {
        let Some(i) = s.devs.iter().position(|x| {
            x.interviewed
                && x.short_addr != NO_ADDR
                && x.is_mains()
                && (x.ms_state == MsState::Idle || (x.ms_state == MsState::Failed && now - x.ms_us > MS_RETRY_US))
        }) else {
            return;
        };
        s.ms = Ms { busy: true, addr: s.devs[i].short_addr, phase: if s.devs[i].eps_done { 1 } else { 0 }, step: 0, seq: s.ms.seq };
        s.devs[i].ms_state = MsState::Running;
        s.devs[i].ms_us = now;
        ms_step_zb(s, i);
    }
}

/// Thiết bị đang thiết lập, nếu callback còn đúng yêu cầu đang chờ.
fn ms_current(s: &mut St, ctx: u32) -> Option<usize> {
    if !s.ms.busy || ctx != s.ms.seq {
        return None;
    }
    let i = s.find_short(s.ms.addr);
    if i.is_none() {
        s.ms.busy = false;
    }
    i
}

fn ms_continue_zb(s: &mut St, i: usize) {
    if !ms_step_zb(s, i) {
        ms_kick_zb(s);
    }
}

fn active_ep_cb(res: Option<Vec<u8>>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "không trả lời danh sách endpoint");
            ms_kick_zb(&mut s);
        }
        Some(list) => {
            let d = &mut s.devs[i];
            // 242 là Green Power, không dùng
            d.eps = list.iter().filter(|&&ep| (1..=240).contains(&ep)).take(EP_MAX).map(|&ep| Ep::new(ep)).collect();
            if list.len() > EP_MAX {
                warn!(target: TAG, "Thiết bị 0x{:04x} có {} endpoint, chỉ nhớ {EP_MAX}", d.short_addr, list.len());
            }
            s.ms.step = 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

fn simple_desc_cb(res: Option<zigbee::Clusters>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "không trả lời cluster của endpoint");
            ms_kick_zb(&mut s);
        }
        Some((inputs, outputs)) => {
            let k = s.ms.step - 1;
            let d = &mut s.devs[i];
            if let Some(e) = d.eps.get_mut(k) {
                e.set_clusters(&inputs, &outputs);
                info!(
                    target: TAG,
                    "Endpoint {} của 0x{:04x}: {} cluster vào, {} cluster ra",
                    e.ep,
                    d.short_addr,
                    inputs.len(),
                    outputs.len()
                );
            }
            s.ms.step += 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

fn ms_bind_cb(res: Option<u8>, ctx: u32) {
    let mut s = st();
    let Some(i) = ms_current(&mut s, ctx) else {
        if !s.ms.busy {
            ms_kick_zb(&mut s);
        }
        return;
    };
    match res {
        None => {
            ms_fail(&mut s, i, "không trả lời lệnh bind");
            ms_kick_zb(&mut s);
        }
        Some(status) => {
            let t = s.devs[i].bind_targets();
            if let Some(&(ep, cluster)) = t.get(s.ms.step) {
                let addr = s.devs[i].short_addr;
                info!(target: TAG, "Bind cluster 0x{cluster:04x} endpoint {ep} của 0x{addr:04x}: trạng thái 0x{status:02x}");
                // Kể cả thiết bị báo không hỗ trợ bind: vẫn cài báo cáo và đọc giá trị ban đầu
                configure_cluster_zb(addr, ep, cluster);
            }
            s.ms.step += 1;
            ms_continue_zb(&mut s, i);
        }
    }
}

/// Định kỳ: đọc lại thiết bị cắm điện im lặng lâu, đếm lần không trả lời. true nếu có thiết bị vừa mất kết nối.
fn poll_mains_zb(s: &mut St) -> bool {
    let now = now_us();
    let mut changed = false;
    for d in s.devs.iter_mut() {
        if d.ms_state != MsState::Done || d.short_addr == NO_ADDR || d.eps.is_empty() {
            continue;
        }
        if d.read_pending && now - d.read_sent_us > READ_WAIT_US {
            d.read_pending = false;
            d.miss += 1;
            if d.miss >= OFFLINE_MISSES && !d.offline {
                d.offline = true;
                changed = true;
                warn!(
                    target: TAG,
                    "Thiết bị 0x{:04x} không trả lời {OFFLINE_MISSES} lần đọc liên tiếp: mất kết nối",
                    d.short_addr
                );
            }
        }
        let mut sent = false;
        if !d.read_pending && (d.last_seen_us == 0 || now - d.last_seen_us >= POLL_STALE_US) {
            for e in d.eps.iter().filter(|e| e.has_in(CL_ONOFF)) {
                send_read_zb(d.short_addr, e.ep, CL_ONOFF, READ_ONOFF);
                sent = true;
            }
        }
        // Ổ đo điện: đọc lại khi đang bật (hoặc công suất chưa về 0) mà lâu không có số đo mới
        if d.has_load() && !d.offline && (d.meas_us == 0 || now - d.meas_us >= POLL_STALE_US) {
            if let Some(ep) = d.first_ep_with(CL_ELEC) {
                send_read_zb(d.short_addr, ep, CL_ELEC, READ_ELEC);
                sent = true;
            }
            if let Some(ep) = d.first_ep_with(CL_METER) {
                send_read_zb(d.short_addr, ep, CL_METER, READ_METER);
                sent = true;
            }
        }
        if sent && !d.read_pending {
            d.read_pending = true;
            d.read_sent_us = now;
        }
    }
    changed
}

// ---------- Lệnh bật/tắt ----------
fn emit_onoff_result(ieee: &[u8; 8], ep: u8, ok: bool, error: &str) {
    zigbee::emit(
        &serde_json::json!({"type": "onoff_result", "ieee": eui64::format(ieee), "ep": ep, "ok": ok, "error": error})
            .to_string(),
    );
}

fn cmd_timeout(seq: u32) {
    let found = {
        let mut s = st();
        let slot = s.cmds.iter_mut().find(|c| c.is_some_and(|c| c.seq == seq));
        slot.and_then(|c| c.take())
    };
    if let Some(c) = found {
        warn!(target: TAG, "Thiết bị 0x{:04x} endpoint {} không trả lời lệnh bật/tắt sau {CMD_TIMEOUT_MS} ms", c.addr, c.ep);
        emit_onoff_result(&c.ieee, c.ep, false, "Thiết bị không trả lời");
    }
}

/// Thiết bị đã trả lời lệnh đang chờ của (addr, ep): bỏ khỏi danh sách chờ.
fn take_cmd(s: &mut St, addr: u16, ep: u8) -> Option<PendingCmd> {
    s.cmds.iter_mut().find(|c| c.is_some_and(|c| c.addr == addr && c.ep == ep)).and_then(|c| c.take())
}

pub enum CmdErr {
    NotFound,
    NotSupported,
    /// Đang chờ trả lời quá nhiều lệnh
    Full,
    Busy,
    Failed,
}

/// Gửi lệnh bật/tắt/đảo tới một endpoint. Trả về ngay khi đã gửi; kết quả đẩy qua sự kiện "onoff_result",
/// không trả lời trong 3 giây thì báo lỗi.
pub fn onoff(ieee: &[u8; 8], ep: u8, cmd: OnOff) -> Result<(), CmdErr> {
    let Some(_zb) = zigbee::lock(Some(2000)) else { return Err(CmdErr::Busy) };
    let mut s = st();
    let ret = (|| {
        let i = s.find_ieee(ieee).filter(|&i| s.devs[i].short_addr != NO_ADDR).ok_or(CmdErr::NotFound)?;
        let d = &s.devs[i];
        let addr = d.short_addr;
        if !d.ep_index(ep).is_some_and(|k| d.eps[k].has_in(CL_ONOFF)) {
            return Err(CmdErr::NotSupported);
        }
        // Lệnh mới thay lệnh cũ chưa có trả lời
        let slot = s
            .cmds
            .iter()
            .position(|c| c.is_some_and(|c| c.addr == addr && c.ep == ep))
            .or_else(|| s.cmds.iter().position(|c| c.is_none()))
            .ok_or(CmdErr::Full)?;
        if !zigbee::onoff(addr, ep, cmd) {
            s.cmds[slot] = None;
            return Err(CmdErr::Failed);
        }
        s.cmd_seq += 1;
        let seq = s.cmd_seq;
        s.cmds[slot] = Some(PendingCmd { addr, ep, cmd, seq, ieee: *ieee });
        sched::after(CMD_TIMEOUT_MS, move || cmd_timeout(seq));
        Ok(addr)
    })();
    drop(s);
    match ret {
        Ok(addr) => {
            info!(target: TAG, "Gửi lệnh {} tới 0x{addr:04x} endpoint {ep}", cmd.name());
            Ok(())
        }
        Err(e) => {
            warn!(target: TAG, "Không gửi được lệnh {} endpoint {ep}", cmd.name());
            Err(e)
        }
    }
}

// ---------- Gói nhận được ----------
fn log_frame(s: &mut St, f: &Frame) {
    if s.frames.len() >= FRAME_LOG {
        s.frames.pop_back();
    }
    s.frames.push_front(FrameLog {
        us: now_us(),
        src: f.src,
        src_ep: f.src_ep,
        cluster: f.cluster,
        cmd: f.cmd,
        fc: f.fc,
        rssi: f.rssi,
        lqi: f.lqi,
        len: f.payload.len() as u16,
        data: f.payload[..f.payload.len().min(FRAME_BYTES)].to_vec(),
    });
}

/// Mọi gói ZCL nhận được (trong task Zigbee): cập nhật "lần cuối thấy", sóng nếu nối thẳng, nhận diện nếu chưa.
pub fn on_frame(f: &Frame) {
    let src = f.src;
    let direct = zigbee::neighbors().into_iter().find(|n| n.short_addr == src);
    let (mut changed, mut added) = (false, false);
    let mut result: Option<(PendingCmd, bool, String)> = None; // lệnh bật/tắt vừa có trả lời
    let mut values = false;
    let ep = f.src_ep;

    let mut s = st();
    let mut idx = s.find_short(src);
    if idx.is_none() {
        if let Some(ieee) = zigbee::ieee_by_short(src).filter(|i| !eui64::is_zero(i)) {
            let typ = direct.map(|n| map_nwk_type(n.device_type)).unwrap_or(DevType::Unknown);
            idx = s.upsert(ieee, src, typ, &mut changed);
            added = idx.is_some();
        }
    }
    log_frame(&mut s, f);
    if let Some(i) = idx {
        let now = now_us();
        let general = zcl::is_general(f.fc);
        {
            let d = &mut s.devs[i];
            values = d.apply_frame(f.fc, f.cmd, ep, f.cluster, f.payload, now);
            d.last_seen_us = now;
            d.miss = 0;
            d.read_pending = false;
            if d.offline {
                d.offline = false;
                values = true;
                info!(target: TAG, "Thiết bị 0x{src:04x} đã trả lời lại");
            }
        }
        if general && f.cmd == 0x07 && !f.payload.is_empty() {
            // Configure Reporting Response: một số model Tuya không nhận nhưng vẫn tự báo sau khi bind
            if f.payload[0] == 0 {
                info!(target: TAG, "0x{src:04x}/{ep} nhận cài báo cáo cluster 0x{:04x}", f.cluster);
            } else {
                info!(
                    target: TAG,
                    "0x{src:04x}/{ep} không nhận cài báo cáo cluster 0x{:04x} (mã 0x{:02x}), vẫn chờ nó tự báo",
                    f.cluster,
                    f.payload[0]
                );
            }
        }
        if f.cluster == CL_ONOFF && general {
            if f.cmd == 0x0B && f.payload.len() >= 2 && f.payload[0] <= 0x02 {
                // Default Response cho lệnh Off(0)/On(1)/Toggle(2)
                if let Some(c) = take_cmd(&mut s, src, ep) {
                    let d = &mut s.devs[i];
                    if f.payload[1] == 0 {
                        if let Some(k) = d.ep_index(ep) {
                            match (c.cmd, d.onoff(k)) {
                                (OnOff::Toggle, Some(on)) => d.set_onoff(k, !on),
                                (OnOff::Toggle, None) => send_read_zb(src, ep, CL_ONOFF, READ_ONOFF),
                                (cmd, _) => d.set_onoff(k, cmd == OnOff::On),
                            }
                            values = true;
                        }
                        result = Some((c, true, String::new()));
                    } else {
                        result = Some((c, false, format!("Thiết bị từ chối lệnh (mã 0x{:02x})", f.payload[1])));
                    }
                }
            } else if values {
                // Thiết bị báo trạng thái mới thay cho Default Response
                result = take_cmd(&mut s, src, ep).map(|c| (c, true, String::new()));
            }
        }
        let d = &mut s.devs[i];
        if let Some(n) = direct {
            d.lqi = Some(gw_lqi(n.rssi, n.lqi));
            d.rssi = Some(n.rssi);
            d.parent = 0x0000;
        }
        if interview_due(d) {
            send_interview_zb(d);
        } else {
            setup_next_zb(d);
        }
    }
    drop(s);
    if changed {
        schedule_save();
    }
    if let Some((c, ok, err)) = result {
        emit_onoff_result(&c.ieee, ep, ok, &err);
    }
    if added || values {
        emit_simple("devices");
    }
}

/// Trả lời đọc cluster Basic (trong task Zigbee).
pub fn on_basic_rsp(src: u16, manuf: &str, model: &str, power: Option<u8>) {
    let mut changed = false;
    let mut s = st();
    if let Some(i) = s.find_short(src) {
        let d = &mut s.devs[i];
        if !manuf.is_empty() && d.manufacturer != manuf {
            d.manufacturer = manuf.to_string();
            changed = true;
        }
        if !model.is_empty() && d.model != model {
            d.model = model.to_string();
            changed = true;
        }
        if let Some(p) = power.filter(|&p| p != 0xFF && p != d.power_source) {
            d.power_source = p;
            changed = true;
        }
        if !d.interviewed && (!d.manufacturer.is_empty() || !d.model.is_empty()) {
            d.interviewed = true;
            changed = true;
        }
        setup_next_zb(d); // vừa trả lời nên đang thức
        ms_kick_zb(&mut s); // thiết bị cắm điện: hỏi endpoint, bind, đọc trạng thái
    }
    drop(s);
    info!(
        target: TAG,
        "Thiết bị 0x{src:04x}: hãng \"{manuf}\", model \"{model}\", nguồn 0x{:02x}",
        power.unwrap_or(0xFF)
    );
    if changed {
        schedule_save();
        emit_simple("devices");
    }
}

// ---------- Bản đồ sóng ----------
fn add_link(s: &mut St, from: u16, to: u16, lqi: u8, relation: u8) {
    if let Some(l) = s.links.iter_mut().find(|l| l.from == from && l.to == to) {
        l.lqi = lqi;
        l.relation = relation;
    } else if s.links.len() < LINK_MAX {
        s.links.push(Link { from, to, lqi, relation });
    }
}

fn enqueue_router(s: &mut St, a: u16) {
    if a != 0x0000 && !s.queue.contains(&a) && s.queue.len() < DEV_MAX + 1 {
        s.queue.push(a);
    }
}

/// LQI liên kết giữa a và b: lấy chiều yếu hơn nếu đo được cả hai chiều.
fn link_lqi(links: &[Link], a: u16, b: u16) -> Option<u8> {
    links.iter().filter(|l| (l.from == a && l.to == b) || (l.from == b && l.to == a)).map(|l| l.lqi).min()
}

/// Quét xong: tính sóng của từng thiết bị không nối thẳng gateway (theo router cha / router tốt nhất).
fn finish_scan_zb(s: &mut St) {
    let links = s.links.clone();
    for d in s.devs.iter_mut().filter(|d| d.short_addr != NO_ADDR) {
        let best = if d.dev_type == DevType::EndDevice && d.parent != NO_ADDR {
            link_lqi(&links, d.short_addr, d.parent)
        } else {
            // Router: liên kết tốt nhất tới router khác hoặc gateway
            links
                .iter()
                .filter(|l| l.from == d.short_addr || l.to == d.short_addr)
                .filter_map(|l| link_lqi(&links, l.from, l.to))
                .max()
        };
        if let Some(b) = best {
            if !(d.rssi.is_some() && d.parent == 0x0000) {
                d.lqi = Some(b);
            }
        }
    }
    s.map.scanning = false;
    s.map.scanned_us = now_us();
    s.map.routers_total = s.queue.len() as u8;
    info!(
        target: TAG,
        "Quét bản đồ xong: {} thiết bị, {} liên kết, {}/{} router không trả lời",
        s.devs.len(),
        s.links.len(),
        s.map.routers_failed,
        s.map.routers_total
    );
    emit_simple("map");
    // Thiết bị cắm điện chưa nhận diện: hỏi luôn
    for d in s.devs.iter_mut() {
        if d.dev_type != DevType::EndDevice && interview_due(d) {
            send_interview_zb(d);
        }
    }
}

fn next_router_zb(s: &mut St) {
    match s.queue.get(s.queue_pos).copied() {
        None => finish_scan_zb(s),
        Some(r) => send_lqi_req_zb(s, r, 0),
    }
}

fn router_failed_zb(s: &mut St) {
    s.map.routers_failed += 1;
    s.queue_pos += 1;
    next_router_zb(s);
}

fn lqi_timeout(seq: u32) {
    zigbee::locked(|| {
        let mut s = st();
        if seq != s.req_seq || !s.map.scanning {
            return;
        }
        warn!(target: TAG, "Router 0x{:04x} không trả lời bảng hàng xóm", s.queue[s.queue_pos]);
        s.req_seq += 1;
        router_failed_zb(&mut s);
    });
}

fn lqi_rsp_cb(res: Option<LqiRsp>, seq: u32) {
    let our_pan = zigbee::ext_pan_id();
    let mut changed = false;
    let mut s = st();
    if seq != s.req_seq || !s.map.scanning {
        return; // đã hết giờ chờ, bỏ
    }
    s.req_seq += 1;
    let router = s.queue[s.queue_pos];
    let Some(rsp) = res else {
        warn!(target: TAG, "Router 0x{router:04x} trả lỗi bảng hàng xóm");
        router_failed_zb(&mut s);
        return;
    };
    for e in rsp.list.iter().filter(|e| e.ext_pan_id == our_pan) {
        add_link(&mut s, router, e.nwk_addr, e.lqi, e.relation);
        if e.device_type == 0 {
            continue; // coordinator
        }
        if !eui64::is_zero(&e.ieee) && e.ieee != [0xFF; 8] {
            if let Some(i) = s.upsert(e.ieee, e.nwk_addr, map_nwk_type(e.device_type), &mut changed) {
                if e.relation == 1 {
                    s.devs[i].parent = router;
                }
            }
        }
        if e.device_type == 1 {
            enqueue_router(&mut s, e.nwk_addr);
        }
    }
    if changed {
        schedule_save();
        emit_simple("devices");
    }
    let next = rsp.start_index as usize + rsp.list.len();
    if !rsp.list.is_empty() && next < rsp.entries as usize {
        send_lqi_req_zb(&mut s, router, next as u8); // còn trang sau
    } else {
        s.queue_pos += 1;
        next_router_zb(&mut s);
    }
}

fn send_lqi_req_zb(s: &mut St, dst: u16, start: u8) {
    s.req_seq += 1;
    let seq = s.req_seq;
    if !zigbee::lqi_req(dst, start, lqi_rsp_cb, seq) {
        warn!(target: TAG, "Gửi Mgmt_Lqi_req tới 0x{dst:04x} lỗi");
        router_failed_zb(s);
        return;
    }
    sched::after(MAP_REQ_TIMEOUT_MS, move || lqi_timeout(seq));
}

fn start_scan_zb() {
    let nbs = zigbee::neighbors();
    let mut changed = false;
    let mut s = st();
    if s.map.scanning {
        return;
    }
    s.map.scanning = true;
    s.map.routers_failed = 0;
    s.links.clear();
    s.queue.clear();
    s.queue_pos = 0;
    for d in s.devs.iter_mut() {
        d.parent = NO_ADDR;
        if d.rssi.is_none() {
            d.lqi = None;
        }
        d.rssi = None;
    }
    // Hàng xóm của chính gateway: đo trực tiếp, có cả RSSI
    for nb in &nbs {
        let lqi = gw_lqi(nb.rssi, nb.lqi);
        add_link(&mut s, 0x0000, nb.short_addr, lqi, nb.relationship);
        if !eui64::is_zero(&nb.ieee) {
            if let Some(i) = s.upsert(nb.ieee, nb.short_addr, map_nwk_type(nb.device_type), &mut changed) {
                let d = &mut s.devs[i];
                d.lqi = Some(lqi);
                d.rssi = Some(nb.rssi);
                // Nằm trong bảng hàng xóm của gateway = nối thẳng vào gateway (con hoặc router cạnh)
                d.parent = 0x0000;
            }
        }
        if nb.device_type == 1 {
            enqueue_router(&mut s, nb.short_addr);
        }
    }
    // Router đã biết mà không nằm trong bảng hàng xóm của gateway cũng hỏi luôn
    let routers: Vec<u16> =
        s.devs.iter().filter(|d| d.dev_type == DevType::Router && d.short_addr != NO_ADDR).map(|d| d.short_addr).collect();
    for r in routers {
        enqueue_router(&mut s, r);
    }
    info!(target: TAG, "Bắt đầu quét bản đồ sóng ({} router cần hỏi)", s.queue.len());
    if changed {
        schedule_save();
        emit_simple("devices");
    }
    emit_simple("map");
    next_router_zb(&mut s);
}

fn scan_alarm() {
    zigbee::locked(start_scan_zb);
    sched::after(MAP_PERIOD_MS, scan_alarm);
}

/// Định kỳ: thử nhận diện lại thiết bị cắm điện chưa nhận diện được, thiết lập thiết bị cắm điện còn thiếu,
/// đọc lại công tắc / ổ cắm im lặng quá 60 giây.
fn tick() {
    let offline_changed = zigbee::locked(|| {
        let mut s = st();
        for d in s.devs.iter_mut() {
            if d.dev_type != DevType::EndDevice && interview_due(d) {
                send_interview_zb(d);
            }
        }
        ms_kick_zb(&mut s);
        poll_mains_zb(&mut s)
    });
    if offline_changed {
        emit_simple("devices");
    }
    sched::after(TICK_MS, tick);
}

// ---------- API ----------
/// Mạng đã chạy (gọi một lần, trong task Zigbee): hẹn quét bản đồ, tick, thiết lập lại công tắc / ổ cắm để web có
/// trạng thái ngay.
pub fn on_network_ready() {
    sched::after(MAP_FIRST_MS, scan_alarm);
    sched::after(TICK_MS, tick);
    sched::after(5000, || zigbee::locked(|| ms_kick_zb(&mut st())));
}

/// Thiết bị vào mạng / vào lại (trong task Zigbee).
pub fn on_announce(short_addr: u16, ieee: [u8; 8]) {
    let mut changed = false;
    let mut s = st();
    let Some(i) = s.upsert(ieee, short_addr, DevType::Unknown, &mut changed) else {
        warn!(target: TAG, "Danh sách thiết bị đã đầy ({DEV_MAX})");
        return;
    };
    let d = &mut s.devs[i];
    d.last_seen_us = now_us();
    d.interview_tries = 0;
    d.interview_sent_us = 0;
    d.setup_step = 0; // vào lại mạng (thường sau reset): bảng bind trên thiết bị đã mất, làm lại
    d.setup_sent_us = 0;
    d.eps_done = false; // có thể đã đổi firmware / là thiết bị khác: hỏi lại endpoint
    d.eps.clear();
    d.ms_state = MsState::Idle;
    d.onoff_known = 0;
    d.offline = false;
    d.miss = 0;
    d.read_pending = false;
    if s.ms.busy && s.ms.addr == short_addr {
        s.ms.busy = false; // bỏ lượt thiết lập dở, làm lại từ đầu
    }
    drop(s);
    if changed {
        schedule_save();
    }
    emit_simple("devices");
    // Chờ thiết bị xong bước vào mạng (nhận khoá, xin địa chỉ) rồi mới hỏi
    sched::after(1500, move || {
        zigbee::locked(|| {
            let mut s = st();
            if let Some(i) = s.find_short(short_addr) {
                if interview_due(&s.devs[i]) {
                    send_interview_zb(&mut s.devs[i]);
                } else {
                    setup_next_zb(&mut s.devs[i]);
                    ms_kick_zb(&mut s);
                }
            }
        })
    });
}

pub fn snapshot() -> Vec<Device> {
    st().devs.clone()
}

pub enum RenameErr {
    NotFound,
    TooLong,
}

pub fn rename(ieee: &[u8; 8], name: &str) -> Result<(), RenameErr> {
    if name.len() > NAME_MAX {
        return Err(RenameErr::TooLong);
    }
    {
        let mut s = st();
        let i = s.find_ieee(ieee).ok_or(RenameErr::NotFound)?;
        s.devs[i].name = name.to_string();
    }
    schedule_save();
    emit_simple("devices");
    Ok(())
}

/// Bắt đầu quét bản đồ sóng (chạy ngầm vài giây tới vài chục giây). Err nếu Zigbee bận.
pub fn scan_map() -> Result<(), ()> {
    let _g = zigbee::lock(Some(2000)).ok_or(())?;
    start_scan_zb();
    Ok(())
}

pub fn get_map() -> (Vec<Link>, MapInfo) {
    let s = st();
    let mut info = s.map;
    if s.map.scanning {
        info.routers_total = s.queue.len() as u8;
    }
    (s.links.clone(), info)
}

/// Gói ZCL nhận gần đây, mới nhất trước.
pub fn get_frames() -> Vec<FrameLog> {
    st().frames.iter().cloned().collect()
}
