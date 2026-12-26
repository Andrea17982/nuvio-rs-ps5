/* rar.h — Minimal RAR4 & RAR5 store-mode header parser for Usenet streaming (GPL-3.0-or-later). */
#pragma once
#include <stddef.h>
#include <stdint.h>

typedef enum {
    RAR_VER_NONE = 0,
    RAR_VER_4    = 4,
    RAR_VER_5    = 5
} RarVersion;

typedef struct {
    RarVersion version;
    int is_store;          /* 1 if uncompressed (method 0) */
    int is_encrypted;      /* 1 if file data is encrypted (cannot direct-stream without key) */
    int split_before;      /* continues from previous volume */
    int split_after;       /* continues into next volume */
    uint64_t data_offset;  /* byte offset inside this volume where file payload starts */
    uint64_t pack_size;    /* payload bytes inside this volume */
    uint64_t unpack_size;  /* total unpacked file size (0 if unknown) */
    char filename[256];
    uint64_t volume;       /* RAR5 only: number of this part, from 0 */
} RarEntry;

/* Detect RAR4 (52 61 72 21 1A 07 00) or RAR5 (52 61 72 21 1A 07 01 00). */
RarVersion rar_detect(const uint8_t *buf, size_t len);

/* Parse the first FILE header inside a RAR4 or RAR5 volume header buffer.
 * Returns 0 on success, negative on error/unsupported. */
int rar_parse_first_file(const uint8_t *buf, size_t len, RarEntry *out);

/* Detect direct container magic (MKV/WebM EBML or MP4/MOV ftyp). */
int is_direct_video_magic(const uint8_t *buf, size_t len);
