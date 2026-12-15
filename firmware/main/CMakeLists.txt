idf_component_register(SRCS "main.c" "hw_mon.c" "zb_gateway.c" "zb_devices.c" "ota_mgr.c" "app_console.c" "sys_util.c" "wifi_mgr.c" "captive_dns.c"
                            "auth.c" "web_server.c"
                       PRIV_INCLUDE_DIRS "."
                       PRIV_REQUIRES app_update bootloader_support esp_driver_tsens spi_flash nvs_flash console esp_app_format esp_system esp_timer esp_wifi esp_netif
                                     esp_event esp_http_server esp_coex json mbedtls lwip example_common)

# Đóng gói thư mục web/ thành www_files.c mỗi khi file giao diện thay đổi
set(WEB_DIR "${CMAKE_CURRENT_LIST_DIR}/../../web")
set(PACK_SCRIPT "${CMAKE_CURRENT_LIST_DIR}/../../tools/pack_web.py")
file(GLOB_RECURSE WEB_SOURCES CONFIGURE_DEPENDS "${WEB_DIR}/*.html" "${WEB_DIR}/*.css" "${WEB_DIR}/*.js" "${WEB_DIR}/*.woff2")
set(WEB_C "${CMAKE_CURRENT_BINARY_DIR}/www_files.c")
add_custom_command(OUTPUT "${WEB_C}"
                   COMMAND ${python} "${PACK_SCRIPT}" "${WEB_DIR}" "${WEB_C}"
                   DEPENDS ${WEB_SOURCES} "${PACK_SCRIPT}"
                   COMMENT "Đóng gói giao diện web"
                   VERBATIM)
target_sources(${COMPONENT_LIB} PRIVATE "${WEB_C}")
