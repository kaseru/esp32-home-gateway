//! Debug console over the UART port. Type "help" to list commands (same as the C build).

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
    println!("Uptime:     {}d {:02}:{:02}:{:02}", up / 86400, (up / 3600) % 24, (up / 60) % 60, up % 60);
    println!(
        "Free RAM:   {} bytes (lowest ever: {} bytes)",
        sys::esp_get_free_heap_size(),
        sys::esp_get_minimum_free_heap_size()
    );
    println!("Largest block: {} bytes", sys::heap_caps_get_largest_free_block(sys::MALLOC_CAP_DEFAULT));
    println!("Reset reason: {reason} ({code})");
    0
}

unsafe extern "C" fn cmd_reboot(_: c_int, _: *mut *mut c_char) -> c_int {
    println!("Restarting...");
    sys::esp_restart()
}

unsafe extern "C" fn cmd_wifi(_: c_int, _: *mut *mut c_char) -> c_int {
    let w = wifi::status();
    println!("State:        {}", w.state.as_str());
    println!("Network:      {}", if w.ssid.is_empty() { "(not set)" } else { &w.ssid });
    if !w.ip.is_empty() {
        println!("IP:           {}  (http://{}.local)", w.ip, wifi::HOSTNAME);
    }
    if w.state == wifi::State::Connected {
        println!("Signal:       {} dBm", w.rssi);
    }
    if !w.error.is_empty() {
        println!("Error:        {}", w.error);
    }
    println!("Setup WiFi:   {}", if w.ap_active { &w.ap_ssid } else { "off" });
    0
}

unsafe extern "C" fn cmd_wifi_set(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let a = args(argc, argv);
    if !(2..=3).contains(&a.len()) {
        println!("Usage: wifi_set <network name> [password]  (quote names that contain spaces)");
        return 1;
    }
    match wifi::set_credentials(&a[1], a.get(2).map(String::as_str).unwrap_or("")) {
        Ok(()) => {
            println!("Saved, connecting. Type \"wifi\" to see the result.");
            0
        }
        Err(_) => {
            println!("Error: invalid network name or password, or could not save");
            1
        }
    }
}

unsafe extern "C" fn cmd_wifi_forget(_: c_int, _: *mut *mut c_char) -> c_int {
    if wifi::in_setup_mode() {
        println!("Home WiFi cleared.");
    } else {
        println!("Home WiFi cleared. The gateway restarts into setup mode (setup WiFi on, Zigbee paused).");
    }
    wifi::forget();
    0
}

unsafe extern "C" fn cmd_web_reset(_: c_int, _: *mut *mut c_char) -> c_int {
    auth::reset();
    println!("Web password cleared. Open the gateway's web page to set a new password.");
    0
}

unsafe extern "C" fn cmd_zb(_: c_int, _: *mut *mut c_char) -> c_int {
    let z = zigbee::info();
    let state = match z.state {
        zigbee::State::Off => "paused (WiFi setup in progress)",
        zigbee::State::Starting => "starting",
        zigbee::State::Running => "running",
        zigbee::State::Error => "error",
        zigbee::State::Unsupported => "not supported (this chip has no Zigbee radio)",
    };
    println!("State:       {state}");
    println!("Channel:     {}", z.channel);
    println!("PAN ID:      0x{:04X}", z.pan_id);
    println!("Ext PAN ID:  {}", eui64::format(&z.ext_pan_id));
    if z.permit_left_s > 0 {
        println!("Permit join: {} seconds left", z.permit_left_s);
    } else {
        println!("Permit join: closed");
    }
    println!("Recently joined: {} devices", z.joins.len());
    for j in &z.joins {
        println!("  0x{:04X}  {}", j.short_addr, eui64::format(&j.ieee));
    }
    0
}

unsafe extern "C" fn cmd_zb_dev(_: c_int, _: *mut *mut c_char) -> c_int {
    let devs = devices::snapshot();
    let now = now_us();
    println!("{} devices", devs.len());
    for d in &devs {
        let mut line = format!(
            "0x{:04X} {} {:<10} manufacturer=\"{}\" model=\"{}\" name=\"{}\" power={} interviewed={}({} tries)",
            d.short_addr,
            eui64::format(&d.ieee),
            d.dev_type.as_str(),
            d.manufacturer,
            d.model,
            d.name,
            if d.power_source == 0xFF { -1 } else { d.power_source as i32 },
            if d.interviewed { "yes" } else { "no" },
            d.interview_tries
        );
        if let Some(l) = d.lqi {
            line += &format!(" lqi={l}");
        }
        if let Some(r) = d.rssi {
            line += &format!(" rssi={r}");
        }
        if d.parent != zgw_core::device::NO_ADDR {
            line += &format!(" parent=0x{:04X}", d.parent);
        }
        if d.last_seen_us != 0 {
            line += &format!(" seen {}s ago", (now - d.last_seen_us) / 1_000_000);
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
                println!("Scanning, run zb_map again in a few seconds to view");
                0
            }
            Err(()) => {
                println!("Error: Zigbee is busy");
                1
            }
        };
    }
    let (links, info) = devices::get_map();
    println!(
        "{}, {} routers, {} not responding, {} links",
        if info.scanning { "Scanning" } else { "Scanned" },
        info.routers_total,
        info.routers_failed,
        links.len()
    );
    for l in &links {
        let rel = ["parent", "child", "sibling", "other"].get(l.relation as usize).copied().unwrap_or("?");
        println!("0x{:04X} hears 0x{:04X}: lqi={:3} ({rel})", l.from, l.to, l.lqi);
    }
    0
}

unsafe extern "C" fn cmd_zb_permit(argc: c_int, argv: *mut *mut c_char) -> c_int {
    let a = args(argc, argv);
    let sec: i32 = a.get(1).map(|s| s.parse().unwrap_or(-1)).unwrap_or(180);
    if !(0..=254).contains(&sec) {
        println!("Usage: zb_permit [seconds 0-254], 0 to close pairing");
        return 1;
    }
    match zigbee::permit_join(sec as u8, None) {
        Ok(()) => {
            println!("OK");
            0
        }
        Err(zigbee::PermitErr::NotRunning) => {
            println!("Error: Zigbee is not running");
            1
        }
        Err(_) => {
            println!("Error: Zigbee did not accept the command");
            1
        }
    }
}

type CmdFn = unsafe extern "C" fn(c_int, *mut *mut c_char) -> c_int;

pub fn start() {
    let cmds: &[(&'static CStr, &'static CStr, CmdFn)] = &[
        (c"version", c"Firmware, ESP-IDF and Zigbee SDK versions", cmd_version),
        (c"sys", c"System info: chip, MAC, uptime, RAM", cmd_sys),
        (c"reboot", c"Restart the gateway", cmd_reboot),
        (c"wifi", c"WiFi status", cmd_wifi),
        (c"wifi_set", c"Set home WiFi: wifi_set <network name> [password]", cmd_wifi_set),
        (c"wifi_forget", c"Forget home WiFi, turn the setup WiFi back on", cmd_wifi_forget),
        (c"web_reset", c"Clear the web page password (if forgotten) and the API keys", cmd_web_reset),
        (c"zb", c"Zigbee network info", cmd_zb),
        (c"zb_dev", c"List Zigbee devices", cmd_zb_dev),
        (c"zb_map", c"Signal map: zb_map (view), zb_map scan (rescan)", cmd_zb_map),
        (c"zb_permit", c"Permit device pairing: zb_permit [seconds], 0 to close", cmd_zb_permit),
    ];
    unsafe {
        let repl_cfg = sys::esp_console_repl_config_t {
            max_history_len: 32,
            history_save_path: std::ptr::null(),
            task_stack_size: 4096,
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
