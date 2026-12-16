//! Firmware description (esp_app_desc_t) at the start of the .bin file.
//!
//! Defined from Rust instead of the one ESP-IDF generates (project name "libespidf"). The project name must be
//! "zigbee_gateway" like the C build: web OTA checks this name before flashing.

use esp_idf_svc::sys;

const fn cstr_array<const N: usize>(s: &str) -> [core::ffi::c_char; N] {
    let b = s.as_bytes();
    assert!(b.len() < N);
    let mut out = [0 as core::ffi::c_char; N];
    let mut i = 0;
    while i < b.len() {
        out[i] = b[i] as core::ffi::c_char;
        i += 1;
    }
    out
}

#[no_mangle]
#[used]
#[link_section = ".rodata_desc"]
#[allow(non_upper_case_globals)]
pub static esp_app_desc: sys::esp_app_desc_t = sys::esp_app_desc_t {
    magic_word: sys::ESP_APP_DESC_MAGIC_WORD,
    secure_version: 0,
    reserv1: [0; 2],
    version: cstr_array(env!("FW_VERSION")),
    project_name: cstr_array("zigbee_gateway"),
    time: cstr_array(env!("FW_BUILD_TIME")),
    date: cstr_array(env!("FW_BUILD_DATE")),
    idf_ver: cstr_array(sys::const_format::formatcp!(
        "v{}.{}.{}",
        sys::ESP_IDF_VERSION_MAJOR,
        sys::ESP_IDF_VERSION_MINOR,
        sys::ESP_IDF_VERSION_PATCH
    )),
    // esptool writes the elf file's sha256 here when creating the .bin (--elf-sha256-offset 0xb0)
    app_elf_sha256: [0; 32],
    min_efuse_blk_rev_full: sys::CONFIG_ESP_EFUSE_BLOCK_REV_MIN_FULL as u16,
    max_efuse_blk_rev_full: sys::CONFIG_ESP_EFUSE_BLOCK_REV_MAX_FULL as u16,
    mmu_page_size: sys::CONFIG_MMU_PAGE_SIZE.trailing_zeros() as u8,
    reserv3: [0; 3],
    reserv2: [0; 18],
};
