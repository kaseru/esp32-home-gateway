//! DNS giả cho WiFi cài đặt: mọi tên miền đều trỏ về 192.168.4.1 để điện thoại tự mở trang cài đặt.

use std::net::UdpSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use log::error;

const TAG: &str = "DNS";
static RUN: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicBool = AtomicBool::new(false);

pub fn start() {
    RUN.store(true, Ordering::SeqCst);
    if ALIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::util::spawn(c"captive_dns", 3072, 4, || {
        match UdpSocket::bind("0.0.0.0:53") {
            Ok(sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));
                let mut buf = [0u8; 512];
                while RUN.load(Ordering::SeqCst) {
                    let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
                    if let Some(out) = zgw_core::dns::build_reply(&mut buf, n, [192, 168, 4, 1]) {
                        let _ = sock.send_to(&buf[..out], from);
                    }
                }
            }
            Err(e) => error!(target: TAG, "Không mở được cổng DNS: {e}"),
        }
        ALIVE.store(false, Ordering::SeqCst);
    });
}

/// Task tự thoát trong ≤ 1 giây.
pub fn stop() {
    RUN.store(false, Ordering::SeqCst);
}
