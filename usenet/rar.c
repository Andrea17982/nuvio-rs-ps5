/* rar.c — Minimal RAR4 & RAR5 store-mode (uncompressed) header parser (GPL-3.0-or-later). */
#include "rar.h"
#include <string.h>

static uint16_t rd_u16(const uint8_t *p) {
    return (uint16_t)p[0] | ((uint16_t)p[1] << 8);
}

static uint32_t rd_u32(const uint8_t *p) {
    return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}

/* RAR5 variable-length integer (7 bits per byte, MSB continuation). */
static int rd_vint(const uint8_t *buf, size_t len, size_t *pos, uint64_t *out) {
    uint64_t val = 0;
    unsigned shift = 0;
    while (*pos < len && shift < 70) {
        uint8_t b = buf[(*pos)++];
        val |= (uint64_t)(b & 0x7Fu) << shift;
        if ((b & 0x80u) == 0) {
            *out = val;
            return 0;
        }
        shift += 7;
    }
    return -1;
}

RarVersion rar_detect(const uint8_t *buf, size_t len) {
    static const uint8_t sig4[7] = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00 };
    static const uint8_t sig5[8] = { 0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00 };
    if (len >= 8 && memcmp(buf, sig5, 8) == 0) return RAR_VER_5;
    if (len >= 7 && memcmp(buf, sig4, 7) == 0) return RAR_VER_4;
    return RAR_VER_NONE;
}

int is_direct_video_magic(const uint8_t *buf, size_t len) {
    /* Matroska / WebM EBML header */
    if (len >= 4 && buf[0] == 0x1A && buf[1] == 0x45 && buf[2] == 0xDF && buf[3] == 0xA3) return 1;
    /* MP4 / M4V / MOV ftyp box */
    if (len >= 8 && buf[4] == 'f' && buf[5] == 't' && buf[6] == 'y' && buf[7] == 'p') return 1;
    /* MPEG-TS sync byte */
    if (len >= 377 && buf[0] == 0x47 && buf[188] == 0x47 && buf[376] == 0x47) return 1;
    return 0;
}

static int parse_rar4(const uint8_t *buf, size_t len, RarEntry *out) {
    size_t pos = 7; /* after signature */
    while (pos + 7 <= len) {
        uint8_t htype = buf[pos + 2];
        uint16_t hflags = rd_u16(buf + pos + 3);
        uint16_t hsize = rd_u16(buf + pos + 5);
        if (hsize < 7 || pos + hsize > len) return -1;

        if (htype == 0x74) { /* FILE_HEAD */
            if (hsize < 32) return -2;
            uint32_t pack_lo = rd_u32(buf + pos + 7);
            uint32_t unp_lo  = rd_u32(buf + pos + 11);
            uint8_t method   = buf[pos + 25];
            uint16_t nlen    = rd_u16(buf + pos + 26);

            uint64_t pack_sz = pack_lo;
            uint64_t unp_sz  = unp_lo;
            size_t extra = pos + 32;
            if (hflags & 0x0100) { /* LARGE 64-bit sizes */
                if (extra + 8 > pos + hsize) return -3;
                pack_sz |= ((uint64_t)rd_u32(buf + extra) << 32);
                unp_sz  |= ((uint64_t)rd_u32(buf + extra + 4) << 32);
                extra += 8;
            }
            if (extra + nlen > pos + hsize) return -4;

            out->version = RAR_VER_4;
            out->split_before = (hflags & 0x0001) != 0;
            out->split_after  = (hflags & 0x0002) != 0;
            out->is_encrypted = (hflags & 0x0004) != 0;
            out->is_store     = (method == 0x30);
            out->data_offset  = pos + hsize;
            out->pack_size    = pack_sz;
            out->unpack_size  = unp_sz;
            size_t cp = nlen < sizeof(out->filename) - 1 ? nlen : sizeof(out->filename) - 1;
            memcpy(out->filename, buf + extra, cp);
            out->filename[cp] = '\0';
            return 0;
        }
        /* Skip non-file header (MAIN_HEAD etc.) */
        uint32_t more = 0; /* data behind the header, for example an archive comment */
        if (hflags & 0x8000) {
            if (hsize < 11 || pos + 11 > len) return -5;
            more = rd_u32(buf + pos + 7);
        }
        if (hsize > len - pos || more > len - pos - hsize) return -5;
        pos += hsize + more;
    }
    return -6;
}

static int parse_rar5(const uint8_t *buf, size_t len, RarEntry *out) {
    size_t pos = 8; /* after signature */
    while (pos + 5 <= len) {
        pos += 4; /* skip header CRC32 */
        uint64_t hdr_size = 0;
        if (rd_vint(buf, len, &pos, &hdr_size) != 0) return -1;
        size_t hdr_start = pos;
        size_t hdr_end = hdr_start + (size_t)hdr_size;
        if (hdr_size == 0 || hdr_size > len - hdr_start) return -2;

        uint64_t htype = 0, hflags = 0;
        if (rd_vint(buf, hdr_end, &pos, &htype) != 0) return -3;
        if (rd_vint(buf, hdr_end, &pos, &hflags) != 0) return -3;

        uint64_t extra_size = 0, data_size = 0;
        if (hflags & 0x0001) {
            if (rd_vint(buf, hdr_end, &pos, &extra_size) != 0) return -4;
        }
        if (hflags & 0x0002) {
            if (rd_vint(buf, hdr_end, &pos, &data_size) != 0) return -4;
        }

        if (htype == 1) { /* MAIN: says which part this is, except in the first */
            uint64_t aflags = 0, vol = 0;
            if (rd_vint(buf, hdr_end, &pos, &aflags) != 0) return -3;
            if ((aflags & 0x0002) && rd_vint(buf, hdr_end, &pos, &vol) == 0) out->volume = vol;
        }

        if (htype == 2) { /* FILE */
            uint64_t fflags = 0, unp_size = 0, attrs = 0, comp = 0, host_os = 0, nlen = 0;
            if (rd_vint(buf, hdr_end, &pos, &fflags) != 0) return -5;
            if (rd_vint(buf, hdr_end, &pos, &unp_size) != 0) return -5;
            if (rd_vint(buf, hdr_end, &pos, &attrs) != 0) return -5;
            if (fflags & 0x0002) { if (pos + 4 > hdr_end) return -5; pos += 4; } /* mtime */
            if (fflags & 0x0004) { if (pos + 4 > hdr_end) return -5; pos += 4; } /* data crc32 */
            if (rd_vint(buf, hdr_end, &pos, &comp) != 0) return -5;
            if (rd_vint(buf, hdr_end, &pos, &host_os) != 0) return -5;
            if (rd_vint(buf, hdr_end, &pos, &nlen) != 0) return -5;
            if (nlen > hdr_end - pos) return -6;

            /* compression method is bits 7..9 of comp (0 = store/uncompressed) */
            unsigned method = (unsigned)((comp >> 7) & 0x7u);
            out->version = RAR_VER_5;
            out->split_before = (hflags & 0x0008) != 0;
            out->split_after  = (hflags & 0x0010) != 0;
            out->is_store     = (method == 0);
            out->is_encrypted = 0;
            if (extra_size > 0 && hdr_end >= (size_t)extra_size) {
                /* Quick check: extra record type 0x01 = crypt */
                size_t ep = hdr_end - (size_t)extra_size;
                uint64_t esz = 0, etype = 0;
                if (rd_vint(buf, hdr_end, &ep, &esz) == 0 && rd_vint(buf, hdr_end, &ep, &etype) == 0) {
                    if (etype == 0x01) out->is_encrypted = 1;
                }
            }
            out->data_offset  = hdr_end;
            out->pack_size    = data_size;
            out->unpack_size  = unp_size;
            size_t cp = (size_t)nlen < sizeof(out->filename) - 1 ? (size_t)nlen : sizeof(out->filename) - 1;
            memcpy(out->filename, buf + pos, cp);
            out->filename[cp] = '\0';
            return 0;
        }
        /* Skip header + any attached data (e.g. MAIN_HEAD) */
        if (htype == 4) return -7; /* encrypted archive header */
        if (data_size > len - hdr_end) return -8;
        pos = hdr_end + (size_t)data_size;
    }
    return -8;
}

int rar_parse_first_file(const uint8_t *buf, size_t len, RarEntry *out) {
    memset(out, 0, sizeof(*out));
    RarVersion v = rar_detect(buf, len);
    if (v == RAR_VER_4) return parse_rar4(buf, len, out);
    if (v == RAR_VER_5) return parse_rar5(buf, len, out);
    return -1;
}
