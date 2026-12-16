# Source with `. tools/env.sh`: activates the local ESP-IDF and the Rust toolchain for ESP (espup).
export IDF_PATH=${IDF_PATH:-$HOME/esp/esp-idf}
. "$IDF_PATH/export.sh" >/dev/null 2>&1
[ -f ~/export-esp.sh ] && . ~/export-esp.sh
[ -f ~/.cargo/env ] && . ~/.cargo/env
# Use the ESP-IDF activated above; don't let esp-idf-sys download another copy.
export ESP_IDF_TOOLS_INSTALL_DIR=fromenv
