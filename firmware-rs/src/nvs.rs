//! Thin wrapper around ESP-IDF NVS: open a namespace, read/write strings, blobs, numbers. Closed when dropped.

use std::ffi::CString;

use esp_idf_svc::sys::{self, esp, EspError};

pub struct Nvs(sys::nvs_handle_t);

fn key(k: &str) -> CString {
    CString::new(k).expect("NVS key")
}

impl Nvs {
    pub fn open(ns: &str, write: bool) -> Result<Self, EspError> {
        let mode = if write { sys::nvs_open_mode_t_NVS_READWRITE } else { sys::nvs_open_mode_t_NVS_READONLY };
        let mut h = 0;
        esp!(unsafe { sys::nvs_open(key(ns).as_ptr(), mode, &mut h) })?;
        Ok(Self(h))
    }

    pub fn get_str(&self, k: &str) -> Option<String> {
        let k = key(k);
        let mut len = 0usize;
        if unsafe { sys::nvs_get_str(self.0, k.as_ptr(), std::ptr::null_mut(), &mut len) } != sys::ESP_OK || len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len];
        if unsafe { sys::nvs_get_str(self.0, k.as_ptr(), buf.as_mut_ptr() as *mut _, &mut len) } != sys::ESP_OK {
            return None;
        }
        buf.truncate(buf.iter().position(|&c| c == 0).unwrap_or(buf.len()));
        String::from_utf8(buf).ok()
    }

    pub fn set_str(&self, k: &str, v: &str) -> Result<(), EspError> {
        let v = CString::new(v).map_err(|_| EspError::from_infallible::<{ sys::ESP_ERR_INVALID_ARG }>())?;
        esp!(unsafe { sys::nvs_set_str(self.0, key(k).as_ptr(), v.as_ptr()) })
    }

    pub fn get_blob(&self, k: &str) -> Option<Vec<u8>> {
        let k = key(k);
        let mut len = 0usize;
        if unsafe { sys::nvs_get_blob(self.0, k.as_ptr(), std::ptr::null_mut(), &mut len) } != sys::ESP_OK {
            return None;
        }
        let mut buf = vec![0u8; len];
        if unsafe { sys::nvs_get_blob(self.0, k.as_ptr(), buf.as_mut_ptr() as *mut _, &mut len) } != sys::ESP_OK {
            return None;
        }
        buf.truncate(len);
        Some(buf)
    }

    pub fn set_blob(&self, k: &str, v: &[u8]) -> Result<(), EspError> {
        esp!(unsafe { sys::nvs_set_blob(self.0, key(k).as_ptr(), v.as_ptr() as *const _, v.len()) })
    }

    pub fn get_u32(&self, k: &str) -> Option<u32> {
        let mut v = 0;
        (unsafe { sys::nvs_get_u32(self.0, key(k).as_ptr(), &mut v) } == sys::ESP_OK).then_some(v)
    }

    pub fn set_u32(&self, k: &str, v: u32) -> Result<(), EspError> {
        esp!(unsafe { sys::nvs_set_u32(self.0, key(k).as_ptr(), v) })
    }

    pub fn get_u8(&self, k: &str) -> Option<u8> {
        let mut v = 0;
        (unsafe { sys::nvs_get_u8(self.0, key(k).as_ptr(), &mut v) } == sys::ESP_OK).then_some(v)
    }

    pub fn set_u8(&self, k: &str, v: u8) -> Result<(), EspError> {
        esp!(unsafe { sys::nvs_set_u8(self.0, key(k).as_ptr(), v) })
    }

    /// Erase a key; a missing key also counts as success.
    pub fn erase_key(&self, k: &str) -> Result<(), EspError> {
        match unsafe { sys::nvs_erase_key(self.0, key(k).as_ptr()) } {
            sys::ESP_ERR_NVS_NOT_FOUND => Ok(()),
            e => esp!(e),
        }
    }

    pub fn erase_all(&self) -> Result<(), EspError> {
        esp!(unsafe { sys::nvs_erase_all(self.0) })
    }

    pub fn commit(&self) -> Result<(), EspError> {
        esp!(unsafe { sys::nvs_commit(self.0) })
    }
}

impl Drop for Nvs {
    fn drop(&mut self) {
        unsafe { sys::nvs_close(self.0) };
    }
}

/// NVS entries used / total.
pub fn stats() -> Option<(usize, usize)> {
    let mut st = sys::nvs_stats_t::default();
    (unsafe { sys::nvs_get_stats(std::ptr::null(), &mut st) } == sys::ESP_OK).then(|| (st.used_entries, st.total_entries))
}
