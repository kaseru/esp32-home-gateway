//! Cập nhật firmware qua web: ghi vào phân vùng OTA còn lại, kiểm tra đầu file, xác nhận bản mới sau 60 giây.

use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use esp_idf_svc::sys;
use log::{info, warn};

use crate::util::{cstr, err_name, timer};

const TAG: &str = "OTA";
const HEAD_LEN: usize = size_of::<sys::esp_image_header_t>() + size_of::<sys::esp_image_segment_header_t>() + size_of::<sys::esp_app_desc_t>();

static PENDING: AtomicBool = AtomicBool::new(false);

struct Upd {
    handle: sys::esp_ota_handle_t,
    target: *const sys::esp_partition_t,
    written: usize,
    expected: usize,
    header_ok: bool,
    head: Vec<u8>,
}

// SAFETY: con trỏ phân vùng trỏ vào bảng phân vùng tĩnh của ESP-IDF
unsafe impl Send for Upd {}

static UPD: Mutex<Option<Upd>> = Mutex::new(None);

pub fn running_label() -> &'static str {
    let run = unsafe { sys::esp_ota_get_running_partition() };
    if run.is_null() {
        "?"
    } else {
        cstr(unsafe { &(*run).label })
    }
}

pub fn running_partition() -> &'static sys::esp_partition_t {
    unsafe { &*sys::esp_ota_get_running_partition() }
}

pub fn pending_verify() -> bool {
    PENDING.load(Ordering::Relaxed)
}

/// Gọi lúc khởi động: bản vừa cập nhật thì chờ 60 giây chạy ổn rồi mới xác nhận (lỗi trước đó thì bootloader quay về bản cũ).
pub fn boot_check() {
    info!(target: TAG, "Đang chạy từ phân vùng {}", running_label());
    let run = unsafe { sys::esp_ota_get_running_partition() };
    let mut st = 0;
    if !run.is_null()
        && unsafe { sys::esp_ota_get_state_partition(run, &mut st) } == sys::ESP_OK
        && st == sys::esp_ota_img_states_t_ESP_OTA_IMG_PENDING_VERIFY
    {
        PENDING.store(true, Ordering::Relaxed);
        warn!(target: TAG, "Bản firmware vừa cập nhật, chờ 60 giây chạy ổn mới xác nhận");
        let t = timer(|| {
            if unsafe { sys::esp_ota_mark_app_valid_cancel_rollback() } == sys::ESP_OK {
                PENDING.store(false, Ordering::Relaxed);
                info!(target: TAG, "Bản firmware mới chạy ổn, đã xác nhận (không quay về bản cũ nữa)");
            }
        });
        let _ = t.after(Duration::from_secs(60));
        std::mem::forget(t);
    }
}

pub fn begin(image_size: usize) -> Result<(), String> {
    let mut u = UPD.lock().unwrap();
    if u.is_some() {
        return Err("Đang có một lần cập nhật khác".into());
    }
    let t = unsafe { sys::esp_ota_get_next_update_partition(std::ptr::null()) };
    if t.is_null() {
        return Err("Không tìm thấy phân vùng để cập nhật".into());
    }
    let size = unsafe { (*t).size } as usize;
    if image_size < HEAD_LEN || image_size > size {
        return Err(format!("File không hợp lệ ({image_size} byte, tối đa {size})"));
    }
    let mut handle = 0;
    let e = unsafe { sys::esp_ota_begin(t, image_size, &mut handle) };
    if e != sys::ESP_OK {
        return Err(format!("Không xoá được phân vùng: {}", err_name(e)));
    }
    info!(target: TAG, "Bắt đầu nhận firmware {image_size} byte vào {}", cstr(unsafe { &(*t).label }));
    *u = Some(Upd { handle, target: t, written: 0, expected: image_size, header_ok: false, head: Vec::with_capacity(HEAD_LEN) });
    Ok(())
}

/// Kiểm tra đầu file: đúng firmware cho chip này và đúng dự án, tránh nạp nhầm file.
fn check_header(head: &[u8]) -> Result<(), String> {
    // SAFETY: head đủ HEAD_LEN byte; đọc không căn lề
    let h: sys::esp_image_header_t = unsafe { std::ptr::read_unaligned(head.as_ptr() as *const _) };
    if h.magic as u32 != sys::ESP_IMAGE_HEADER_MAGIC {
        return Err("Không phải file firmware ESP32 (.bin của app)".into());
    }
    if h.chip_id as u32 != sys::CONFIG_IDF_FIRMWARE_CHIP_ID {
        return Err("Firmware dành cho chip khác".into());
    }
    let off = size_of::<sys::esp_image_header_t>() + size_of::<sys::esp_image_segment_header_t>();
    let d: sys::esp_app_desc_t = unsafe { std::ptr::read_unaligned(head[off..].as_ptr() as *const _) };
    let me = unsafe { &*sys::esp_app_get_description() };
    if d.magic_word != sys::ESP_APP_DESC_MAGIC_WORD || cstr(&d.project_name) != cstr(&me.project_name) {
        return Err("File không phải firmware Zigbee Gateway".into());
    }
    info!(target: TAG, "Firmware mới: phiên bản {}, build {} {}", cstr(&d.version), cstr(&d.date), cstr(&d.time));
    Ok(())
}

pub fn write(data: &[u8]) -> Result<(), String> {
    let mut g = UPD.lock().unwrap();
    let u = g.as_mut().ok_or("Chưa bắt đầu cập nhật")?;
    if !u.header_ok {
        let n = data.len().min(HEAD_LEN - u.head.len());
        u.head.extend_from_slice(&data[..n]);
        if u.head.len() == HEAD_LEN {
            check_header(&u.head)?;
            u.header_ok = true;
        }
    }
    let e = unsafe { sys::esp_ota_write(u.handle, data.as_ptr() as *const _, data.len()) };
    if e != sys::ESP_OK {
        return Err(format!("Ghi flash lỗi: {}", err_name(e)));
    }
    u.written += data.len();
    Ok(())
}

pub fn end() -> Result<(), String> {
    let mut g = UPD.lock().unwrap();
    let u = g.take().ok_or("Chưa bắt đầu cập nhật")?;
    if u.written != u.expected || !u.header_ok {
        unsafe { sys::esp_ota_abort(u.handle) };
        warn!(target: TAG, "Huỷ cập nhật firmware");
        return Err(format!("Nhận thiếu dữ liệu ({}/{} byte)", u.written, u.expected));
    }
    let mut e = unsafe { sys::esp_ota_end(u.handle) }; // kiểm tra checksum / SHA256 của cả file
    if e == sys::ESP_OK {
        e = unsafe { sys::esp_ota_set_boot_partition(u.target) };
    }
    if e != sys::ESP_OK {
        return Err(if e == sys::ESP_ERR_OTA_VALIDATE_FAILED {
            "File firmware hỏng (sai checksum)".into()
        } else {
            format!("Không đặt được bản mới: {}", err_name(e))
        });
    }
    info!(target: TAG, "Đã nhận đủ firmware, lần khởi động sau sẽ chạy từ {}", cstr(unsafe { &(*u.target).label }));
    Ok(())
}

pub fn abort() {
    if let Some(u) = UPD.lock().unwrap().take() {
        unsafe { sys::esp_ota_abort(u.handle) };
        warn!(target: TAG, "Huỷ cập nhật firmware");
    }
}

/// Kích thước ảnh firmware đang chạy (đọc cả ảnh để đo nên chỉ làm một lần).
pub fn app_size() -> Option<u32> {
    static SIZE: std::sync::OnceLock<Option<u32>> = std::sync::OnceLock::new();
    *SIZE.get_or_init(|| {
        let run = running_partition();
        let pos = sys::esp_partition_pos_t { offset: run.address, size: run.size };
        let mut meta = sys::esp_image_metadata_t::default();
        (unsafe { sys::esp_image_verify(sys::esp_image_load_mode_t_ESP_IMAGE_VERIFY_SILENT, &pos, &mut meta) }
            == sys::ESP_OK)
            .then_some(meta.image_len)
    })
}
