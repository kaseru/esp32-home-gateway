//! Mật khẩu quản trị và phiên đăng nhập web.
//! - Mật khẩu: PBKDF2-HMAC-SHA256, salt 16 byte ngẫu nhiên, lưu trong NVS "auth" (cùng chỗ, cùng định dạng bản C).
//! - Phiên: tối đa 4 token ngẫu nhiên, lưu NVS để khởi động lại không phải đăng nhập lại, hết hạn sau 30 ngày dùng.

use std::sync::Mutex;

use esp_idf_svc::sys;
use log::{info, warn};
use zgw_core::store::{self, Session, SESSIONS, TOKEN_LEN};

use crate::nvs::Nvs;
use crate::util::now_us;

const TAG: &str = "AUTH";
const NS: &str = "auth";
const PBKDF2_ITER: u32 = 2000;
const SESSION_TTL_S: u32 = 30 * 24 * 3600;
const LOCK_AFTER: u32 = 5;
const LOCK_SECONDS: i64 = 30;
pub const MIN_PASSWORD: usize = 8;
pub const MAX_PASSWORD: usize = 64;

struct State {
    has_pw: bool,
    salt: [u8; 16],
    hash: [u8; 32],
    sessions: [Session; SESSIONS],
    fails: u32,
    locked_until_us: i64,
    /// Thời gian chạy tích luỹ của các lần khởi động trước (đủ để hết hạn phiên, không cần đồng hồ thật)
    uptime_base_s: u32,
}

static ST: Mutex<State> = Mutex::new(State {
    has_pw: false,
    salt: [0; 16],
    hash: [0; 32],
    sessions: [const { Session { token: String::new(), last_used_s: 0 } }; SESSIONS],
    fails: 0,
    locked_until_us: 0,
    uptime_base_s: 0,
});

pub enum CheckErr {
    /// Sai nhiều lần, chờ bấy nhiêu giây
    Locked(u32),
    Wrong,
}

fn uptime_total(s: &State) -> u32 {
    s.uptime_base_s.wrapping_add((now_us() / 1_000_000) as u32)
}

fn derive(pw: &str, salt: &[u8; 16]) -> [u8; 32] {
    let mut out = [0u8; 32];
    unsafe {
        sys::mbedtls_pkcs5_pbkdf2_hmac_ext(
            sys::mbedtls_md_type_t_MBEDTLS_MD_SHA256,
            pw.as_ptr(),
            pw.len(),
            salt.as_ptr(),
            salt.len(),
            PBKDF2_ITER,
            32,
            out.as_mut_ptr(),
        )
    };
    out
}

fn ct_equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn random(buf: &mut [u8]) {
    unsafe { sys::esp_fill_random(buf.as_mut_ptr() as *mut _, buf.len()) };
}

fn save_sessions(s: &State) {
    if let Ok(h) = Nvs::open(NS, true) {
        let _ = h.set_blob("sess", &store::encode_sessions(&s.sessions));
        let _ = h.set_u32("uptime", uptime_total(s));
        let _ = h.commit();
    }
}

pub fn init() {
    let mut s = ST.lock().unwrap();
    if let Ok(h) = Nvs::open(NS, false) {
        let salt = h.get_blob("salt");
        let hash = h.get_blob("hash");
        if let (Some(salt), Some(hash)) = (salt, hash) {
            if salt.len() == 16 && hash.len() == 32 {
                s.salt.copy_from_slice(&salt);
                s.hash.copy_from_slice(&hash);
                s.has_pw = true;
            }
        }
        if let Some(sess) = h.get_blob("sess").and_then(|b| store::decode_sessions(&b)) {
            s.sessions = sess;
        }
        s.uptime_base_s = h.get_u32("uptime").unwrap_or(0);
    }
    info!(target: TAG, "Mật khẩu quản trị: {}", if s.has_pw { "đã đặt" } else { "chưa đặt" });
}

pub fn has_password() -> bool {
    ST.lock().unwrap().has_pw
}

pub fn valid_len(pw: &str) -> bool {
    (MIN_PASSWORD..=MAX_PASSWORD).contains(&pw.len())
}

/// Đặt mật khẩu mới, xoá mọi phiên cũ.
pub fn set_password(pw: &str) -> Result<(), ()> {
    if !valid_len(pw) {
        return Err(());
    }
    let mut salt = [0u8; 16];
    random(&mut salt);
    let hash = derive(pw, &salt);
    let h = Nvs::open(NS, true).map_err(|_| ())?;
    h.set_blob("salt", &salt).and_then(|_| h.set_blob("hash", &hash)).and_then(|_| h.commit()).map_err(|_| ())?;
    drop(h);

    let mut s = ST.lock().unwrap();
    s.salt = salt;
    s.hash = hash;
    s.has_pw = true;
    s.sessions = Default::default();
    save_sessions(&s);
    info!(target: TAG, "Đã đặt mật khẩu quản trị mới");
    Ok(())
}

pub fn check_password(pw: Option<&str>) -> Result<(), CheckErr> {
    let now = now_us();
    let (has_pw, salt, hash) = {
        let s = ST.lock().unwrap();
        if now < s.locked_until_us {
            return Err(CheckErr::Locked(((s.locked_until_us - now) / 1_000_000) as u32 + 1));
        }
        (s.has_pw, s.salt, s.hash)
    };
    let Some(pw) = pw.filter(|_| has_pw) else { return Err(CheckErr::Wrong) };
    // Tính PBKDF2 ngoài khoá (mất ~100 ms)
    let ok = ct_equal(&derive(pw, &salt), &hash);
    let mut s = ST.lock().unwrap();
    if ok {
        s.fails = 0;
        return Ok(());
    }
    s.fails += 1;
    if s.fails >= LOCK_AFTER {
        s.fails = 0;
        s.locked_until_us = now + LOCK_SECONDS * 1_000_000;
        warn!(target: TAG, "Nhập sai mật khẩu {LOCK_AFTER} lần, khóa đăng nhập {LOCK_SECONDS} giây");
    }
    Err(CheckErr::Wrong)
}

pub fn session_create() -> String {
    let mut rnd = [0u8; TOKEN_LEN / 2];
    random(&mut rnd);
    let token: String = rnd.iter().map(|b| format!("{b:02x}")).collect();
    let mut s = ST.lock().unwrap();
    // Thay phiên trống hoặc lâu không dùng nhất
    let mut slot = 0;
    for i in 0..SESSIONS {
        if s.sessions[i].token.is_empty() {
            slot = i;
            break;
        }
        if s.sessions[i].last_used_s < s.sessions[slot].last_used_s {
            slot = i;
        }
    }
    let now = uptime_total(&s);
    s.sessions[slot] = Session { token: token.clone(), last_used_s: now };
    save_sessions(&s);
    token
}

pub fn session_valid(token: &str) -> bool {
    if token.len() != TOKEN_LEN {
        return false;
    }
    let mut s = ST.lock().unwrap();
    let now = uptime_total(&s);
    let Some(i) = s.sessions.iter().position(|x| !x.token.is_empty() && ct_equal(x.token.as_bytes(), token.as_bytes()))
    else {
        return false;
    };
    let age = now.wrapping_sub(s.sessions[i].last_used_s);
    if age > SESSION_TTL_S {
        s.sessions[i] = Session::default();
        save_sessions(&s);
        return false;
    }
    // Ghi lại mốc dùng tối đa mỗi giờ một lần để đỡ ghi flash
    if age > 3600 {
        s.sessions[i].last_used_s = now;
        save_sessions(&s);
    }
    true
}

pub fn session_delete(token: &str) {
    let mut s = ST.lock().unwrap();
    let mut changed = false;
    for x in s.sessions.iter_mut().filter(|x| !x.token.is_empty() && x.token == token) {
        *x = Session::default();
        changed = true;
    }
    if changed {
        save_sessions(&s);
    }
}

/// Xoá mật khẩu (quên mật khẩu, gõ lệnh qua cổng serial).
pub fn reset() {
    if let Ok(h) = Nvs::open(NS, true) {
        let _ = h.erase_all();
        let _ = h.commit();
    }
    let mut s = ST.lock().unwrap();
    s.has_pw = false;
    s.sessions = Default::default();
    warn!(target: TAG, "Đã xóa mật khẩu quản trị, mở trang web để đặt lại");
}
