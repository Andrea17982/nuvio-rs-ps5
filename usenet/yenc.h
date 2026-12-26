/* yenc.h — Minimal streaming yEnc decoder for PS5 Usenet (GPL-3.0-or-later). */
#pragma once
#include <stddef.h>
#include <stdint.h>

typedef struct {
    int seen_begin;
    int seen_part;
    int seen_end;
    int escaped;
    uint64_t total_size;
    uint64_t part_begin;   /* 1-based from =ypart */
    uint64_t part_end;     /* 1-based from =ypart */
    uint64_t part_size;    /* =yend size= */
    uint32_t expected_pcrc32;
    int has_pcrc32;
    uint32_t expected_crc32;
    int has_crc32;
    uint32_t running_crc;
    size_t decoded_bytes;
} YencState;

void yenc_init(YencState *st);

/* Decode one NNTP article body line (dot-unstuffing already handled by caller or here).
 * Writes decoded bytes into out[0..out_cap-1], returns bytes written or -1 on overflow. */
int yenc_feed_line(YencState *st, const char *line, size_t len,
                   uint8_t *out, size_t out_cap, size_t *out_pos);

/* Returns 1 if decoded CRC matches expected pcrc32/crc32 (or if no CRC header present). */
int yenc_verify_crc(const YencState *st);

uint32_t yenc_crc32_update(uint32_t crc, const uint8_t *buf, size_t len);
