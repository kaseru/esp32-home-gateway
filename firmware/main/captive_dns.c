#include <string.h>

#include "esp_log.h"
#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "lwip/sockets.h"

#include "captive_dns.h"

static const char *TAG = "DNS";

#define AP_IP_BYTES 192, 168, 4, 1

static volatile bool s_run;
static TaskHandle_t  s_task;

/* Answer the first question in the packet: an A record (if A was asked) pointing to the gateway's IP. */
static int build_reply(uint8_t *buf, int len, int cap)
{
    if (len < 12 || (buf[2] & 0x80)) {
        return -1; /* not a query */
    }
    uint16_t qdcount = (buf[4] << 8) | buf[5];
    if (qdcount < 1) {
        return -1;
    }
    /* Skip the domain name in the question */
    int p = 12;
    while (p < len && buf[p]) {
        if ((buf[p] & 0xC0) == 0xC0) { p += 1; break; }
        p += buf[p] + 1;
    }
    p += 1;
    if (p + 4 > len) {
        return -1;
    }
    uint16_t qtype = (buf[p] << 8) | buf[p + 1];
    int      qend  = p + 4;

    buf[2]  = 0x84 | (buf[2] & 0x01); /* QR=1, AA=1, keep RD */
    buf[3]  = 0x80;                   /* RA=1, RCODE=0 */
    buf[4]  = 0; buf[5] = 1;          /* 1 question */
    buf[8]  = 0; buf[9] = 0;
    buf[10] = 0; buf[11] = 0;
    if (qtype != 1) { /* answer only A, other types get an empty answer */
        buf[6] = 0; buf[7] = 0;
        return qend;
    }
    if (qend + 16 > cap) {
        return -1;
    }
    buf[6] = 0; buf[7] = 1; /* 1 answer */
    uint8_t ans[] = {0xC0, 0x0C, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4, AP_IP_BYTES};
    memcpy(buf + qend, ans, sizeof(ans));
    return qend + sizeof(ans);
}

static void dns_task(void *arg)
{
    int sock = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_port = htons(53), .sin_addr.s_addr = htonl(INADDR_ANY)};
    struct timeval tv = {.tv_sec = 1};
    if (sock < 0 || bind(sock, (struct sockaddr *)&addr, sizeof(addr)) < 0) {
        ESP_LOGE(TAG, "Could not open DNS port");
        if (sock >= 0) close(sock);
        s_task = NULL;
        vTaskDelete(NULL);
    }
    setsockopt(sock, SOL_SOCKET, SO_RCVTIMEO, &tv, sizeof(tv));
    uint8_t buf[512];
    while (s_run) {
        struct sockaddr_in from;
        socklen_t          flen = sizeof(from);
        int                n    = recvfrom(sock, buf, sizeof(buf), 0, (struct sockaddr *)&from, &flen);
        if (n <= 0) continue;
        int out = build_reply(buf, n, sizeof(buf));
        if (out > 0) sendto(sock, buf, out, 0, (struct sockaddr *)&from, flen);
    }
    close(sock);
    s_task = NULL;
    vTaskDelete(NULL);
}

void captive_dns_start(void)
{
    if (s_task) return;
    s_run = true;
    xTaskCreate(dns_task, "captive_dns", 3072, NULL, 4, &s_task);
}

void captive_dns_stop(void)
{
    s_run = false; /* the task exits on its own within ≤ 1 second */
}
