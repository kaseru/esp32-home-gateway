use std::process::Command;

fn main() {
    embuild::espidf::sysenv::output();

    // Set by esp-idf-sys from the chip and sdkconfig
    println!("cargo:rustc-check-cfg=cfg(esp_idf_zb_enabled, esp32, esp32s2, esp32s3, esp32c3, esp32c5, esp32c6)");

    // Our functions run instead of the Zigbee library's (src/zigbee.rs); no effect on chips without Zigbee
    for f in ["nwk_neighbor_set_outgoing_cost", "nwk_route_table_add_rev_route", "nwk_is_permit_joining", "nwk_frame_write_hdr", "aps_secur_tc_setup_key_pair", "aps_send_frame_confirm", "aps_forget_device", "aps_check_duplicates"] {
        println!("cargo:rustc-link-arg=-Wl,--wrap={f}");
    }

    // Firmware version: git commit hash, same as ESP-IDF sets for the C build.
    let ver = run("git", &["describe", "--always", "--dirty", "--exclude", "*"]).unwrap_or_else(|| "unknown".into());
    // Build date/time in the C build's format ("Dec 16 2026", "08:11:09").
    let date = run("date", &["+%b %d %Y"]).unwrap_or_default();
    let time = run("date", &["+%H:%M:%S"]).unwrap_or_default();
    println!("cargo:rustc-env=FW_VERSION={ver}");
    println!("cargo:rustc-env=FW_BUILD_DATE={date}");
    println!("cargo:rustc-env=FW_BUILD_TIME={time}");
    // Pack the web/ directory (gzip, ETag) into web_files.rs in OUT_DIR
    let out = std::env::var("OUT_DIR").unwrap();
    let ok = Command::new("python3")
        .args(["../tools/pack_web.py", "../web", "--rust", &out])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "Packing web/ failed (python3 required)");
    println!("cargo:rerun-if-changed=../web");
    println!("cargo:rerun-if-changed=../tools/pack_web.py");

    // Rebuild on a new commit or when source files change
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/index");
    println!("cargo:rerun-if-changed=src");
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
