//! Console gỡ lỗi qua cổng UART. Gõ "help" để xem danh sách lệnh (giống bản C).

use std::ffi::{c_char, c_int, CStr};

use esp_idf_svc::sys;
use zgw_core::eui64;

use crate::util::{cstr, now_us};
use crate::{auth, devices, wifi, zigbee};

fn args(argc: c_int, argv: *mut *mut c_char) -> Vec<String> {
    (0..argc as usize)
        .map(|i| unsafe { CStr::from_ptr(*argv.add(i)) }.to_string_lossy().into_owned())
        .collect()
}

unsafe extern "C" fn cmd_version(_: c_int, _: *mut *mut c_char) -> c_int {
    let app = &*sys::esp_app_get_description();
    println!("Firmware: {} {} (Rust)", cstr(&app.project_name), cstr(&app.version));
    println!("Build:    {} {}", cstr(&app.date), cstr(&app.time));
    println!("ESP-IDF:  {}", crate::util::cstr_ptr(sys::esp_get_idf_version()));
    println!("Zigbee:   {}", zigbee::version());
    0
}

unsafe extern "C" fn cmd_sys(_: c_int, _: *mut *mut c_char) -> c_int {
    let up = now_us() / 1_000_000;
    let (code, reason) = crate::util::reset_reason();
    println!("Chip:       {}", crate::util::chip_desc());
    println!("MAC:        {}", crate::util::mac_str(&crate::util::read_mac(sys::esp_mac_type_t_ESP_MAC_BASE)));
    println!("Chạy được:  {}d {:02}:{:02}:{:02}", up / 86400, (up / 3600) % 24, (up / 60) % 60, up % 60);
    println!(
        "RAM trống:  {} byte (thấp nhất từng có: {} byte)",
        sys::esp_get_free_heap_size(),
        sys::esp_get_minimum_free_heap_size()
    );
    println!("Khối lớn nhất: {} byte", sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_DEFAULT));
    println!("Lý do khởi động: {reason} ({code})");
    0
}

unsafe extern "C" fn cmd_reboot(_: c_int, _: *mut *mut c_char) -> c_int {
    println!("Khởi động lại...");
    sys::esp_restart()
}

unsafe extern "C" fn cmd_wifi(_: c_int, _: *mut *mut c_char) -> c_int {
    let w = wifi::status();
    println!("Trạng thái:   {}", w.state.as_str());
    println!("Mạng:         {}", if w.ssid.is_empty() { "(chưa cài)" } else { &w.ssid });
    if !w.ip.is_empty() {
        println!("IP:           {}  (http://{}.local)", w.ip, wifi::HOSTNAME);
    }
    if w.state == wifi::State::Connected {
        println!("Tín hiệu:     {} dBm", w.rssi);
    }
    if !w.error.is_empty() {
        println!("Lỗi:          {}", w.error);
    }
    println!("WiFi cài đặt: {}", if w.ap_active { &w.ap_ssid } else { "tắt" });
    0
}

unsafe extern "C" fn cmd_wifi_set(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let a = args(argc, argv);
    if !(2..=3).contains(&a.len()) {
        println!("Cách dùng: wifi_set <tên mạng> [mật khẩu]  (tên có dấu cách thì đặt trong ngoặc kép)");
        return 1;
    }
    match wifi::set_credentials(&a[1], a.get(2).map(String::as_str).unwrap_or("")) {
        Ok(()) => {
            println!("Đã lưu, đang kết nối. Gõ \"wifi\" để xem kết quả.");
            0
        }
        Err(_) => {
            println!("Lỗi: tên mạng hoặc mật khẩu không hợp lệ, hoặc không lưu được");
            1
        }
    }
}

unsafe extern "C" fn cmd_wifi_forget(_: c_int, _: *mut *mut c_char) -> c_int {
    if wifi::in_setup_mode() {
        println!("Đã xóa WiFi nhà.");
    } else {
        println!("Đã xóa WiFi nhà. Gateway khởi động lại vào chế độ cài đặt (WiFi cài đặt bật, Zigbee tạm tắt).");
    }
    wifi::forget();
    0
}

unsafe extern "C" fn cmd_web_reset(_: c_int, _: *mut *mut c_char) -> c_int {
    auth::reset();
    println!("Đã xóa mật khẩu web. Mở trang web của gateway để đặt mật khẩu mới.");
    0
}

unsafe extern "C" fn cmd_zb(_: c_int, _: *mut *mut c_char) -> c_int {
    let z = zigbee::info();
    let state = match z.state {
        zigbee::State::Off => "tạm tắt (đang cài WiFi)",
        zigbee::State::Starting => "đang khởi động",
        zigbee::State::Running => "đang chạy",
        zigbee::State::Error => "lỗi",
    };
    println!("Trạng thái:  {state}");
    println!("Kênh:        {}", z.channel);
    println!("PAN ID:      0x{:04X}", z.pan_id);
    println!("Ext PAN ID:  {}", eui64::format(&z.ext_pan_id));
    if z.permit_left_s > 0 {
        println!("Mở ghép:     còn {} giây", z.permit_left_s);
    } else {
        println!("Mở ghép:     đang đóng");
    }
    println!("Vừa vào mạng: {} thiết bị", z.joins.len());
    for j in &z.joins {
        println!("  0x{:04X}  {}", j.short_addr, eui64::format(&j.ieee));
    }
    0
}

unsafe extern "C" fn cmd_zb_dev(_: c_int, _: *mut *mut c_char) -> c_int {
    let devs = devices::snapshot();
    let now = now_us();
    println!("{} thiết bị", devs.len());
    for d in &devs {
        let mut line = format!(
            "0x{:04X} {} {:<10} hãng=\"{}\" model=\"{}\" tên=\"{}\" nguồn={} nhận diện={}({} lần)",
            d.short_addr,
            eui64::format(&d.ieee),
            d.dev_type.as_str(),
            d.manufacturer,
            d.model,
            d.name,
            if d.power_source == 0xFF { -1 } else { d.power_source as i32 },
            if d.interviewed { "rồi" } else { "chưa" },
            d.interview_tries
        );
        if let Some(l) = d.lqi {
            line += &format!(" lqi={l}");
        }
        if let Some(r) = d.rssi {
            line += &format!(" rssi={r}");
        }
        if d.parent != zgw_core::device::NO_ADDR {
            line += &format!(" cha=0x{:04X}", d.parent);
        }
        if d.last_seen_us != 0 {
            line += &format!(" thấy {}s trước", (now - d.last_seen_us) / 1_000_000);
        }
        println!("{line}");
    }
    0
}

unsafe extern "C" fn cmd_zb_map(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let a = args(argc, argv);
    if a.get(1).map(String::as_str) == Some("scan") {
        return match devices::scan_map() {
            Ok(()) => {
                println!("Đang quét, gõ zb_map sau vài giây để xem");
                0
            }
            Err(()) => {
                println!("Lỗi: Zigbee đang bận");
                1
            }
        };
    }
    let (links, info) = devices::get_map();
    println!(
        "{}, {} router, {} không trả lời, {} liên kết",
        if info.scanning { "Đang quét" } else { "Đã quét" },
        info.routers_total,
        info.routers_failed,
        links.len()
    );
    for l in &links {
        let rel = ["cha", "con", "anh em", "khác"].get(l.relation as usize).copied().unwrap_or("?");
        println!("0x{:04X} nghe 0x{:04X}: lqi={:3} ({rel})", l.from, l.to, l.lqi);
    }
    0
}

unsafe extern "C" fn cmd_zb_permit(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let a = args(argc, argv);
    let sec: i32 = a.get(1).map(|s| s.parse().unwrap_or(-1)).unwrap_or(180);
    if !(0..=254).contains(&sec) {
        println!("Cách dùng: zb_permit [giây 0-254], 0 để đóng ghép");
        return 1;
    }
    match zigbee::permit_join(sec as u8) {
        Ok(()) => {
            println!("OK");
            0
        }
        Err(zigbee::PermitErr::NotRunning) => {
            println!("Lỗi: Zigbee chưa chạy");
            1
        }
        Err(_) => {
            println!("Lỗi: Zigbee không nhận lệnh");
            1
        }
    }
}

type CmdFn = unsafe extern "C" fn(c_int, *mut *mut c_char) -> c_int;

pub fn start() {
    let cmds: &[(&'static CStr, &'static CStr, CmdFn)] = &[
        (c"version", c"Phiên bản firmware, ESP-IDF, Zigbee SDK", cmd_version),
        (c"sys", c"Thông tin hệ thống: chip, MAC, thời gian chạy, RAM", cmd_sys),
        (c"reboot", c"Khởi động lại gateway", cmd_reboot),
        (c"wifi", c"Trạng thái WiFi", cmd_wifi),
        (c"wifi_set", c"Đặt WiFi nhà: wifi_set <tên mạng> [mật khẩu]", cmd_wifi_set),
        (c"wifi_forget", c"Xóa WiFi nhà, bật lại WiFi cài đặt", cmd_wifi_forget),
        (c"web_reset", c"Xóa mật khẩu trang web (khi quên mật khẩu)", cmd_web_reset),
        (c"zb", c"Thông tin mạng Zigbee", cmd_zb),
        (c"zb_dev", c"Danh sách thiết bị Zigbee", cmd_zb_dev),
        (c"zb_map", c"Bản đồ sóng: zb_map (xem), zb_map scan (quét lại)", cmd_zb_map),
        (c"zb_permit", c"Mở ghép thiết bị: zb_permit [giây], 0 để đóng", cmd_zb_permit),
    ];
    unsafe {
        let repl_cfg = sys::esp_console_repl_config_t {
            max_history_len: 32,
            history_save_path: std::ptr::null(),
            task_stack_size: 6144,
            task_priority: 2,
            task_core_id: i32::MAX,
            prompt: c"zgw>".as_ptr(),
            max_cmdline_length: 256,
        };
        let uart_cfg = sys::esp_console_dev_uart_config_t {
            channel: sys::CONFIG_ESP_CONSOLE_UART_NUM as i32,
            baud_rate: sys::CONFIG_ESP_CONSOLE_UART_BAUDRATE as i32,
            tx_gpio_num: -1,
            rx_gpio_num: -1,
        };
        let mut repl: *mut sys::esp_console_repl_t = std::ptr::null_mut();
        sys::esp!(sys::esp_console_new_repl_uart(&uart_cfg, &repl_cfg, &mut repl)).expect("console");
        sys::esp!(sys::esp_console_register_help_command()).unwrap();
        for &(name, help, f) in cmds {
            let c = sys::esp_console_cmd_t {
                command: name.as_ptr(),
                help: help.as_ptr(),
                func: Some(f),
                ..Default::default()
            };
            sys::esp!(sys::esp_console_cmd_register(&c)).unwrap();
        }
        sys::esp!(sys::esp_console_start_repl(repl)).unwrap();
    }
}
