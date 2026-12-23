/* C headers of the Zigbee library that Rust needs to call. esp-idf-sys generates Rust bindings from this file
 * (module esp_idf_svc::sys::zb). Empty on chips without a Zigbee radio. */
#include "sdkconfig.h"
#ifdef CONFIG_ZB_ENABLED
#include "esp_zigbee.h"
#include "esp_zigbee_version.h"
#include "ezbee/zha.h"
#include "ezbee/zcl.h"
#include "ezbee/zdo.h"
#include "ezbee/nwk.h"
#include "ezbee/bdb.h"
#include "ezbee/aps.h"
#include "ezbee/af.h"
#include "ezbee/app_signals.h"
#endif
