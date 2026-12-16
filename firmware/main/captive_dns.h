#pragma once

/* Simple DNS for the setup WiFi: resolves every domain to 192.168.4.1 so phones open the setup page automatically. */
void captive_dns_start(void);
void captive_dns_stop(void);
