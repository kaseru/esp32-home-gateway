use std::process::Command;

fn main() {
    embuild::espidf::sysenv::output();

    // Phiên bản firmware: mã commit git, giống cách ESP-IDF đặt cho bản C.
    let ver = run("git", &["describe", "--always", "--dirty", "--exclude", "*"]).unwrap_or_else(|| "unknown".into());
    // Ngày giờ build theo định dạng bản C ("Dec 16 2026", "08:11:09").
    let date = run("date", &["+%b %d %Y"]).unwrap_or_default();
    let time = run("date", &["+%H:%M:%S"]).unwrap_or_default();
    println!("cargo:rustc-env=FW_VERSION={ver}");
    println!("cargo:rustc-env=FW_BUILD_DATE={date}");
    println!("cargo:rustc-env=FW_BUILD_TIME={time}");
    // Đóng gói thư mục web/ (nén gzip, ETag) thành web_files.rs trong OUT_DIR, dùng chung script với bản C
    let out = std::env::var("OUT_DIR").unwrap();
    let ok = Command::new("python3")
        .args(["../tools/pack_web.py", "../web", "--rust", &out])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    assert!(ok, "Đóng gói web/ lỗi (cần python3)");
    println!("cargo:rerun-if-changed=../web");
    println!("cargo:rerun-if-changed=../tools/pack_web.py");

    // Build lại khi có commit mới hoặc sửa file nguồn
    println!("cargo:rerun-if-changed=../.git/HEAD");
    println!("cargo:rerun-if-changed=../.git/index");
    println!("cargo:rerun-if-changed=src");
}

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}
