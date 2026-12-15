idf_component_register(SRCS "main.c" "zb_gateway.c" "app_console.c"
                       PRIV_INCLUDE_DIRS "."
                       PRIV_REQUIRES nvs_flash console esp_app_format esp_system esp_timer example_common)
