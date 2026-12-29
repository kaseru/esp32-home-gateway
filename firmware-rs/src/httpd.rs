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

/// Response body sent piece by piece, so a long answer never has to fit in memory. One that fits in a single piece goes
/// out as a plain response. Call `finish` at the end.
pub struct Body<'a> {
    r: &'a mut Req,
    buf: Vec<u8>,
    chunked: bool,
}

impl<'a> Body<'a> {
    const PIECE: usize = 2048;

    pub fn new(r: &'a mut Req) -> Self {
        Self { r, buf: Vec::with_capacity(Self::PIECE), chunked: false }
    }

    fn send_piece(&mut self) -> std::io::Result<()> {
        self.chunked = true;
        let e = unsafe { sys::httpd_resp_send_chunk(self.r.r, self.buf.as_ptr() as *const _, self.buf.len() as isize) };
        self.buf.clear();
        if e == sys::ESP_OK { Ok(()) } else { Err(std::io::ErrorKind::ConnectionAborted.into()) }
    }

    pub fn finish(mut self) -> sys::esp_err_t {
        if !self.chunked {
            return self.r.send(&self.buf);
        }
        // An empty piece ends the response, so only send the rest if there is any
        if !self.buf.is_empty() && self.send_piece().is_err() {
            return sys::ESP_FAIL;
        }
        unsafe { sys::httpd_resp_send_chunk(self.r.r, std::ptr::null(), 0) }
    }
}

impl std::io::Write for Body<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.buf.len() == Self::PIECE {
            self.send_piece()?;
        }
        let n = data.len().min(Self::PIECE - self.buf.len());
        self.buf.extend_from_slice(&data[..n]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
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
        max_uri_handlers: 42,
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

/// Register a WebSocket URI whose handler also receives control frames (PING, PONG, CLOSE), to track live clients.
pub fn register_ws_ctrl(uri: &'static CStr, handler: Handler) {
    let u = sys::httpd_uri_t {
        uri: uri.as_ptr(),
        method: GET,
        handler: Some(trampoline),
        user_ctx: handler as *mut c_void,
        is_websocket: true,
        handle_ws_control_frames: true,
        ..Default::default()
    };
    sys::esp!(unsafe { sys::httpd_register_uri_handler(SERVER.load(Ordering::SeqCst), &u) }).expect("register URI");
}

pub const WS_TEXT: u32 = sys::httpd_ws_type_t_HTTPD_WS_TYPE_TEXT;
pub const WS_CLOSE: u32 = sys::httpd_ws_type_t_HTTPD_WS_TYPE_CLOSE;
pub const WS_PING: u32 = sys::httpd_ws_type_t_HTTPD_WS_TYPE_PING;
pub const WS_PONG: u32 = sys::httpd_ws_type_t_HTTPD_WS_TYPE_PONG;

impl Req {
    /// Socket of this request (stays the same for a WebSocket connection).
    pub fn sockfd(&self) -> i32 {
        unsafe { sys::httpd_req_to_sockfd(self.r) }
    }

    /// Receive a WebSocket frame (payload up to 125 bytes kept, longer is read and dropped). Returns its type.
    pub fn ws_recv(&mut self) -> Option<(u32, Vec<u8>)> {
        let mut f = sys::httpd_ws_frame_t::default();
        if unsafe { sys::httpd_ws_recv_frame(self.r, &mut f, 0) } != sys::ESP_OK {
            return None;
        }
        let mut buf = vec![0u8; f.len];
        if f.len > 0 {
            f.payload = buf.as_mut_ptr();
            if unsafe { sys::httpd_ws_recv_frame(self.r, &mut f, f.len) } != sys::ESP_OK {
                return None;
            }
        }
        buf.truncate(125);
        Some((f.type_, buf))
    }

    /// Send a WebSocket frame on this connection (from its handler).
    pub fn ws_send(&mut self, type_: u32, payload: &[u8]) -> sys::esp_err_t {
        let mut f = sys::httpd_ws_frame_t {
            final_: true,
            type_,
            payload: payload.as_ptr() as *mut u8,
            len: payload.len(),
            ..Default::default()
        };
        unsafe { sys::httpd_ws_send_frame(self.r, &mut f) }
    }
}

unsafe extern "C" fn run_work(arg: *mut c_void) {
    let f = Box::from_raw(arg as *mut Box<dyn FnOnce() + Send>);
    f();
}

/// Run `f` in the web server task (callable from any task). Sockets may only be written from there.
pub fn queue(f: impl FnOnce() + Send + 'static) {
    let server = SERVER.load(Ordering::SeqCst);
    if server.is_null() {
        return;
    }
    let b: Box<Box<dyn FnOnce() + Send>> = Box::new(Box::new(f));
    let arg = Box::into_raw(b) as *mut c_void;
    if unsafe { sys::httpd_queue_work(server, Some(run_work), arg) } != sys::ESP_OK {
        drop(unsafe { Box::from_raw(arg as *mut Box<dyn FnOnce() + Send>) });
    }
}

/// Open WebSocket connections (call in the web server task).
pub fn ws_clients() -> Vec<i32> {
    let server = SERVER.load(Ordering::SeqCst);
    let mut fds = [0i32; sys::CONFIG_LWIP_MAX_SOCKETS as usize];
    let mut n = fds.len();
    if server.is_null() || unsafe { sys::httpd_get_client_list(server, &mut n, fds.as_mut_ptr()) } != sys::ESP_OK {
        return Vec::new();
    }
    fds[..n]
        .iter()
        .copied()
        .filter(|&fd| {
            let info = unsafe { sys::httpd_ws_get_fd_info(server, fd) };
            info == sys::httpd_ws_client_info_t_HTTPD_WS_CLIENT_WEBSOCKET
        })
        .collect()
}

/// Send a frame to one WebSocket connection (call in the web server task).
pub fn ws_send_to(fd: i32, type_: u32, payload: &[u8]) {
    let server = SERVER.load(Ordering::SeqCst);
    let mut f = sys::httpd_ws_frame_t {
        final_: true,
        type_,
        payload: payload.as_ptr() as *mut u8,
        len: payload.len(),
        ..Default::default()
    };
    unsafe { sys::httpd_ws_send_frame_async(server, fd, &mut f) };
}

/// Close a connection (call in the web server task).
pub fn close(fd: i32) {
    unsafe { sys::httpd_sess_trigger_close(SERVER.load(Ordering::SeqCst), fd) };
}

/// Send a text message to every open WebSocket for which `to(fd)` is true (callable from any task).
pub fn broadcast_to(msg: &str, to: fn(i32) -> bool) {
    let msg = msg.to_string();
    queue(move || {
        for fd in ws_clients().into_iter().filter(|&fd| to(fd)) {
            ws_send_to(fd, WS_TEXT, msg.as_bytes());
        }
    });
}
