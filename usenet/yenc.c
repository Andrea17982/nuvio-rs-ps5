/* yenc.c — Minimal streaming yEnc decoder with CRC32 validation (GPL-3.0-or-later). */
#include "yenc.h"
#include <stdlib.h>
#include <string.h>

static uint32_t g_crc_table[256];
static int g_crc_init = 0;

static void init_crc_table(void) {
    if (g_crc_init) return;
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t c = i;
        for (int j = 0; j < 8; j++) {
            c = (c & 1) ? (0xEDB88320u ^ (c >> 1)) : (c >> 1);
        }
        g_crc_table[i] = c;
    }
    g_crc_init = 1;
}

uint32_t yenc_crc32_update(uint32_t crc, const uint8_t *buf, size_t len) {
    init_crc_table();
    crc = ~crc;
    for (size_t i = 0; i < len; i++) {
        crc = g_crc_table[(crc ^ buf[i]) & 0xFFu] ^ (crc >> 8);
    }
    return ~crc;
}

void yenc_init(YencState *st) {
    memset(st, 0, sizeof(*st));
    init_crc_table();
}

static int parse_u64_kv(const char *line, const char *key, uint64_t *out) {
    const char *p = strstr(line, key);
    if (!p) return 0;
    p += strlen(key);
    *out = strtoull(p, NULL, 10);
    return 1;
}

static int parse_hex32_kv(const char *line, const char *key, uint32_t *out) {
    const char *p = strstr(line, key);
    if (!p) return 0;
    p += strlen(key);
    *out = (uint32_t)strtoul(p, NULL, 16);
    return 1;
}

int yenc_feed_line(YencState *st, const char *line, size_t len,
                   uint8_t *out, size_t out_cap, size_t *out_pos) {
    /* Strip trailing CR/LF */
    while (len > 0 && (line[len - 1] == '\r' || line[len - 1] == '\n')) len--;
    if (len == 0) return 0;

    /* NNTP dot-unstuffing */
    if (line[0] == '.' && len > 1 && line[1] == '.') {
        line++;
        len--;
    }

    /* Make a NUL-terminated copy only for header/trailer lines */
    if (len >= 7 && strncmp(line, "=y", 2) == 0) {
        char tmp[512];
        size_t cp = len < sizeof(tmp) - 1 ? len : sizeof(tmp) - 1;
        memcpy(tmp, line, cp);
        tmp[cp] = '\0';

        if (strncmp(tmp, "=ybegin ", 8) == 0) {
            st->seen_begin = 1;
            parse_u64_kv(tmp, "size=", &st->total_size);
            return 0;
        }
        if (strncmp(tmp, "=ypart ", 7) == 0) {
            st->seen_part = 1;
            parse_u64_kv(tmp, "begin=", &st->part_begin);
            parse_u64_kv(tmp, "end=", &st->part_end);
            return 0;
        }
        if (strncmp(tmp, "=yend ", 6) == 0) {
            st->seen_end = 1;
            parse_u64_kv(tmp, "size=", &st->part_size);
            st->has_pcrc32 = parse_hex32_kv(tmp, "pcrc32=", &st->expected_pcrc32);
            st->has_crc32  = parse_hex32_kv(tmp, " crc32=", &st->expected_crc32);
            return 0;
        }
    }

    if (!st->seen_begin || st->seen_end) return 0;

    size_t start_pos = *out_pos;
    for (size_t i = 0; i < len; i++) {
        uint8_t b = (uint8_t)line[i];
        if (st->escaped) {
            b = (uint8_t)((b - 64u) & 0xFFu);
            st->escaped = 0;
        } else if (b == '=') {
            st->escaped = 1;
            continue;
        }
        b = (uint8_t)((b - 42u) & 0xFFu);
        if (*out_pos >= out_cap) return -1;
        out[(*out_pos)++] = b;
    }

    size_t added = *out_pos - start_pos;
    if (added > 0) {
        st->running_crc = yenc_crc32_update(st->running_crc, out + start_pos, added);
        st->decoded_bytes += added;
    }
    return (int)added;
}

int yenc_verify_crc(const YencState *st) {
    if (!st->seen_begin || !st->seen_end) return 0;
    /* In a multi-part post a lone crc32= covers the whole file, not this part. */
    if (st->seen_part && !st->has_pcrc32) return 1;
    if (st->has_pcrc32) return st->running_crc == st->expected_pcrc32;
    if (st->has_crc32)  return st->running_crc == st->expected_crc32;
    return 1;
}
