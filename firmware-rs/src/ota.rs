//! Firmware update via web: write to the other OTA partition, check the file header, confirm the new firmware after 60 seconds.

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

// SAFETY: partition pointers point into ESP-IDF's static partition table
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

/// Call at startup: a freshly updated firmware is confirmed only after running fine for 60 seconds (if it fails before then, the bootloader rolls back).
pub fn boot_check() {
    info!(target: TAG, "Running from partition {}", running_label());
    let run = unsafe { sys::esp_ota_get_running_partition() };
    let mut st = 0;
    if !run.is_null()
        && unsafe { sys::esp_ota_get_state_partition(run, &mut st) } == sys::ESP_OK
        && st == sys::esp_ota_img_states_t_ESP_OTA_IMG_PENDING_VERIFY
    {
        PENDING.store(true, Ordering::Relaxed);
        warn!(target: TAG, "Firmware was just updated, waiting 60 seconds of stable running before confirming");
        let t = timer(|| {
            if unsafe { sys::esp_ota_mark_app_valid_cancel_rollback() } == sys::ESP_OK {
                PENDING.store(false, Ordering::Relaxed);
                info!(target: TAG, "New firmware is running fine, confirmed (no more rollback)");
            }
        });
        let _ = t.after(Duration::from_secs(60));
        std::mem::forget(t);
    }
}

pub fn begin(image_size: usize) -> Result<(), String> {
    let mut u = UPD.lock().unwrap();
    if u.is_some() {
        return Err("Another update is in progress".into());
    }
    let t = unsafe { sys::esp_ota_get_next_update_partition(std::ptr::null()) };
    if t.is_null() {
        return Err("No partition available for the update".into());
    }
    let size = unsafe { (*t).size } as usize;
    if image_size < HEAD_LEN || image_size > size {
        return Err(format!("Invalid file ({image_size} bytes, max {size})"));
    }
    let mut handle = 0;
    let e = unsafe { sys::esp_ota_begin(t, image_size, &mut handle) };
    if e != sys::ESP_OK {
        return Err(format!("Could not erase the partition: {}", err_name(e)));
    }
    info!(target: TAG, "Receiving {image_size}-byte firmware into {}", cstr(unsafe { &(*t).label }));
    *u = Some(Upd { handle, target: t, written: 0, expected: image_size, header_ok: false, head: Vec::with_capacity(HEAD_LEN) });
    Ok(())
}

/// Check the file header: firmware for this chip and this project, to avoid flashing the wrong file.
fn check_header(head: &[u8]) -> Result<(), String> {
    // SAFETY: head has HEAD_LEN bytes; unaligned read
    let h: sys::esp_image_header_t = unsafe { std::ptr::read_unaligned(head.as_ptr() as *const _) };
    if h.magic as u32 != sys::ESP_IMAGE_HEADER_MAGIC {
        return Err("Not an ESP32 firmware file (app .bin)".into());
    }
    if h.chip_id as u32 != sys::CONFIG_IDF_FIRMWARE_CHIP_ID {
        return Err("Firmware is for a different chip".into());
    }
    let off = size_of::<sys::esp_image_header_t>() + size_of::<sys::esp_image_segment_header_t>();
    let d: sys::esp_app_desc_t = unsafe { std::ptr::read_unaligned(head[off..].as_ptr() as *const _) };
    let me = unsafe { &*sys::esp_app_get_description() };
    if d.magic_word != sys::ESP_APP_DESC_MAGIC_WORD || cstr(&d.project_name) != cstr(&me.project_name) {
        return Err("File is not Zigbee Gateway firmware".into());
    }
    info!(target: TAG, "New firmware: version {}, build {} {}", cstr(&d.version), cstr(&d.date), cstr(&d.time));
    Ok(())
}

pub fn write(data: &[u8]) -> Result<(), String> {
    let mut g = UPD.lock().unwrap();
    let u = g.as_mut().ok_or("Update not started")?;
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
        return Err(format!("Flash write failed: {}", err_name(e)));
    }
    u.written += data.len();
    Ok(())
}

pub fn end() -> Result<(), String> {
    let mut g = UPD.lock().unwrap();
    let u = g.take().ok_or("Update not started")?;
    if u.written != u.expected || !u.header_ok {
        unsafe { sys::esp_ota_abort(u.handle) };
        warn!(target: TAG, "Firmware update aborted");
        return Err(format!("Incomplete upload ({}/{} bytes)", u.written, u.expected));
    }
    let mut e = unsafe { sys::esp_ota_end(u.handle) }; // verifies the checksum / SHA256 of the whole file
    if e == sys::ESP_OK {
        e = unsafe { sys::esp_ota_set_boot_partition(u.target) };
    }
    if e != sys::ESP_OK {
        return Err(if e == sys::ESP_ERR_OTA_VALIDATE_FAILED {
            "Corrupted firmware file (checksum mismatch)".into()
        } else {
            format!("Could not activate the new firmware: {}", err_name(e))
        });
    }
    info!(target: TAG, "Firmware fully received, next boot will run from {}", cstr(unsafe { &(*u.target).label }));
    Ok(())
}

pub fn abort() {
    if let Some(u) = UPD.lock().unwrap().take() {
        unsafe { sys::esp_ota_abort(u.handle) };
        warn!(target: TAG, "Firmware update aborted");
    }
}

/// Size of the running firmware image (measuring reads the whole image, so it is done only once).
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
