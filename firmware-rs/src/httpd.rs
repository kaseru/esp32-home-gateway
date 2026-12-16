//! Thin wrapper around esp_http_server: register Rust functions as handlers, read/send requests, WebSocket event push.
//! The server runs in a single task; handlers should respond quickly.

use std::ffi::{c_void, CStr, CString};
use std::sync::atomic::{AtomicPtr, Ordering};

use esp_idf_svc::sys;

pub type Handler = fn(&mut Req) -> sys::esp_err_t;

static SERVER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

pub struct Req {
    r: *mut sys::httpd_req_t,
    /// Header/status strings must live until the response has been sent
    keep: Vec<CString>,
}

pub const GET: u32 = sys::http_method_HTTP_GET;
pub const POST: u32 = sys::http_method_HTTP_POST;

impl Req {
    pub fn method(&self) -> u32 {
        unsafe { (*self.r).method as u32 }
    }

    pub fn uri(&self) -> &str {
        crate::util::cstr(unsafe { &(*self.r).uri })
    }

    pub fn content_len(&self) -> usize {
        unsafe { (*self.r).content_len }
    }

    fn cs(&mut self, s: &str) -> *const std::ffi::c_char {
        let c = CString::new(s.replace('\0', "")).unwrap();
        let p = c.as_ptr();
        self.keep.push(c);
        p
    }

    pub fn has_header(&mut self, name: &str) -> bool {
        let n = self.cs(name);
        unsafe { sys::httpd_req_get_hdr_value_len(self.r, n) > 0 }
    }

    pub fn header(&mut self, name: &str) -> Option<String> {
        let n = self.cs(name);
        let len = unsafe { sys::httpd_req_get_hdr_value_len(self.r, n) };
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len + 1];
        if unsafe { sys::httpd_req_get_hdr_value_str(self.r, n, buf.as_mut_ptr() as *mut _, buf.len()) } != sys::ESP_OK {
            return None;
        }
        buf.truncate(len);
        String::from_utf8(buf).ok()
    }

    pub fn cookie(&mut self, name: &str) -> Option<String> {
        let n = self.cs(name);
        let mut buf = [0u8; 64];
        let mut len = buf.len();
        if unsafe { sys::httpd_req_get_cookie_val(self.r, n, buf.as_mut_ptr() as *mut _, &mut len) } != sys::ESP_OK {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf8(buf[..end].to_vec()).ok()
    }

    /// Read part of the request body. Returns the byte count (> 0), or an HTTPD_SOCK_ERR_* error code (≤ 0).
    pub fn recv(&mut self, buf: &mut [u8]) -> i32 {
        unsafe { sys::httpd_req_recv(self.r, buf.as_mut_ptr() as *mut _, buf.len()) }
    }

    pub fn set_status(&mut self, status: &str) {
        let s = self.cs(status);
        unsafe { sys::httpd_resp_set_status(self.r, s) };
    }

    pub fn set_type(&mut self, t: &str) {
        let s = self.cs(t);
        unsafe { sys::httpd_resp_set_type(self.r, s) };
    }

    pub fn set_header(&mut self, name: &str, value: &str) {
        let (n, v) = (self.cs(name), self.cs(value));
        unsafe { sys::httpd_resp_set_hdr(self.r, n, v) };
    }

    pub fn send(&mut self, body: &[u8]) -> sys::esp_err_t {
        unsafe { sys::httpd_resp_send(self.r, body.as_ptr() as *const _, body.len() as isize) }
    }

    pub fn send_404(&mut self, msg: &str) -> sys::esp_err_t {
        let m = self.cs(msg);
        unsafe { sys::httpd_resp_send_err(self.r, sys::httpd_err_code_t_HTTPD_404_NOT_FOUND, m) };
        sys::ESP_OK
    }

    /// Read and discard a WebSocket frame sent by the browser.
    pub fn ws_drain(&mut self) -> sys::esp_err_t {
        let mut f = sys::httpd_ws_frame_t::default();
        if unsafe { sys::httpd_ws_recv_frame(self.r, &mut f, 0) } != sys::ESP_OK {
            return sys::ESP_FAIL;
        }
        if f.len > 0 && f.len < 256 {
            let mut buf = [0u8; 256];
            f.payload = buf.as_mut_ptr();
            unsafe { sys::httpd_ws_recv_frame(self.r, &mut f, f.len) };
        }
        sys::ESP_OK
    }
}

unsafe extern "C" fn trampoline(r: *mut sys::httpd_req_t) -> sys::esp_err_t {
    let h: Handler = std::mem::transmute((*r).user_ctx);
    let mut req = Req { r, keep: Vec::new() };
    h(&mut req)
}

pub fn start() -> Result<(), sys::EspError> {
    let cfg = sys::httpd_config_t {
        task_priority: 5,
        stack_size: 8192,
        core_id: i32::MAX, // tskNO_AFFINITY
        task_caps: sys::MALLOC_CAP_INTERNAL | sys::MALLOC_CAP_8BIT,
        max_req_hdr_len: sys::CONFIG_HTTPD_MAX_REQ_HDR_LEN as usize,
        max_uri_len: sys::CONFIG_HTTPD_MAX_URI_LEN as usize,
        server_port: 80,
        ctrl_port: 32768,
        max_open_sockets: 8,
        max_uri_handlers: 28,
        max_resp_headers: 8,
        backlog_conn: 5,
        lru_purge_enable: true,
        // Firmware upload: slow flash erases sometimes delay socket reads
        recv_wait_timeout: 15,
        send_wait_timeout: 5,
        uri_match_fn: Some(sys::httpd_uri_match_wildcard),
        ..Default::default()
    };
    let mut h: sys::httpd_handle_t = std::ptr::null_mut();
    sys::esp!(unsafe { sys::httpd_start(&mut h, &cfg) })?;
    SERVER.store(h, Ordering::SeqCst);
    Ok(())
}

pub fn register(uri: &'static CStr, method: u32, handler: Handler, websocket: bool) {
    let u = sys::httpd_uri_t {
        uri: uri.as_ptr(),
        method,
        handler: Some(trampoline),
        user_ctx: handler as *mut c_void,
        is_websocket: websocket,
        ..Default::default()
    };
    sys::esp!(unsafe { sys::httpd_register_uri_handler(SERVER.load(Ordering::SeqCst), &u) }).expect("register URI");
}

unsafe extern "C" fn broadcast_work(arg: *mut c_void) {
    let msg = Box::from_raw(arg as *mut String);
    let server = SERVER.load(Ordering::SeqCst);
    let mut fds = [0i32; sys::CONFIG_LWIP_MAX_SOCKETS as usize];
    let mut n = fds.len();
    if sys::httpd_get_client_list(server, &mut n, fds.as_mut_ptr()) != sys::ESP_OK {
        return;
    }
    let mut f = sys::httpd_ws_frame_t {
        type_: sys::httpd_ws_type_t_HTTPD_WS_TYPE_TEXT,
        payload: msg.as_ptr() as *mut u8,
        len: msg.len(),
        ..Default::default()
    };
    for &fd in &fds[..n] {
        if sys::httpd_ws_get_fd_info(server, fd) == sys::httpd_ws_client_info_t_HTTPD_WS_CLIENT_WEBSOCKET {
            sys::httpd_ws_send_frame_async(server, fd, &mut f);
        }
    }
}

/// Send a message to every browser with an open WebSocket (callable from any task).
pub fn broadcast(msg: &str) {
    let server = SERVER.load(Ordering::SeqCst);
    if server.is_null() {
        return;
    }
    let arg = Box::into_raw(Box::new(msg.to_string())) as *mut c_void;
    if unsafe { sys::httpd_queue_work(server, Some(broadcast_work), arg) } != sys::ESP_OK {
        drop(unsafe { Box::from_raw(arg as *mut String) });
    }
}
