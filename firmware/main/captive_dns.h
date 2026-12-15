#pragma once

/* DNS đơn giản cho WiFi cài đặt: trả mọi tên miền về 192.168.4.1 để điện thoại tự mở trang cài đặt. */
void captive_dns_start(void);
void captive_dns_stop(void);
