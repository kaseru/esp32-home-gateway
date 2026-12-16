# Nạp bằng `. tools/env.sh`: bật ESP-IDF trên máy và toolchain Rust cho ESP (espup).
export IDF_PATH=${IDF_PATH:-$HOME/esp/esp-idf}
. "$IDF_PATH/export.sh" >/dev/null 2>&1
[ -f ~/export-esp.sh ] && . ~/export-esp.sh
[ -f ~/.cargo/env ] && . ~/.cargo/env
# Dùng ESP-IDF đã bật ở trên, không để esp-idf-sys tự tải một bản khác.
export ESP_IDF_TOOLS_INSTALL_DIR=fromenv
