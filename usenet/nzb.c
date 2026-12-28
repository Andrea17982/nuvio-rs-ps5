/* nzb.c — Minimal NZB XML parser (zero external deps, GPL-3.0-or-later). */
#include "nzb.h"
#include <ctype.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>

static int xml_unescape(const char *src, size_t len, char *dst, size_t dst_sz) {
    size_t j = 0;
    for (size_t i = 0; i < len && j + 1 < dst_sz; ) {
        if (src[i] == '&') {
            if (len - i >= 4 && strncmp(src + i, "&lt;", 4) == 0) { dst[j++] = '<'; i += 4; continue; }
            if (len - i >= 4 && strncmp(src + i, "&gt;", 4) == 0) { dst[j++] = '>'; i += 4; continue; }
            if (len - i >= 5 && strncmp(src + i, "&amp;", 5) == 0) { dst[j++] = '&'; i += 5; continue; }
            if (len - i >= 6 && strncmp(src + i, "&quot;", 6) == 0) { dst[j++] = '"'; i += 6; continue; }
            if (len - i >= 6 && strncmp(src + i, "&apos;", 6) == 0) { dst[j++] = '\''; i += 6; continue; }
        }
        dst[j++] = src[i++];
    }
    dst[j] = '\0';
    return (int)j;
}

static int get_attr(const char *tag, const char *tag_end, const char *name, char *dst, size_t dst_sz) {
    size_t nlen = strlen(name);
    const char *p = tag;
    while (p < tag_end) {
        if (strncasecmp(p, name, nlen) == 0 && p + nlen < tag_end && p[nlen] == '=') {
            const char *q = p + nlen + 1;
            if (q >= tag_end) return -1;
            char quote = *q;
            if (quote != '"' && quote != '\'') return -1;
            q++;
            const char *end = memchr(q, quote, (size_t)(tag_end - q));
            if (!end) return -1;
            xml_unescape(q, (size_t)(end - q), dst, dst_sz);
            return 0;
        }
        p++;
    }
    return -1;
}

static void extract_filename_from_subject(const char *subj, char *out, size_t out_sz) {
    /* Common Usenet format: ... "movie.2026.2160p.mkv" yEnc (1/500) */
    const char *q1 = strchr(subj, '"');
    if (q1) {
        const char *q2 = strchr(q1 + 1, '"');
        if (q2 && q2 > q1 + 1) {
            size_t len = (size_t)(q2 - q1 - 1);
            if (len >= out_sz) len = out_sz - 1;
            memcpy(out, q1 + 1, len);
            out[len] = '\0';
            return;
        }
    }
    size_t slen = strlen(subj);
    if (slen >= out_sz) slen = out_sz - 1;
    memcpy(out, subj, slen);
    out[slen] = '\0';
}

static int cmp_seg(const void *a, const void *b) {
    const NzbSegment *sa = (const NzbSegment *)a;
    const NzbSegment *sb = (const NzbSegment *)b;
    return (sa->number > sb->number) - (sa->number < sb->number);
}

int nzb_parse(const char *xml, size_t len, NzbDoc *doc) {
    memset(doc, 0, sizeof(*doc));
    const char *p = xml;
    const char *end = xml + len;

    size_t fcap = 0;
    while (p < end) {
        const char *ftag = strstr(p, "<file");
        if (!ftag || ftag >= end) break;
        const char *ftag_end = strchr(ftag, '>');
        if (!ftag_end || ftag_end >= end) break;
        const char *fclose_tag = strstr(ftag_end + 1, "</file>");
        if (!fclose_tag || fclose_tag >= end) break;

        if (doc->file_count >= fcap) {
            size_t ncap = fcap ? fcap * 2 : 8;
            NzbFile *nf = (NzbFile *)realloc(doc->files, ncap * sizeof(NzbFile));
            if (!nf) { nzb_free(doc); return -1; }
            doc->files = nf;
            fcap = ncap;
        }
        NzbFile *f = &doc->files[doc->file_count];
        memset(f, 0, sizeof(*f));
        get_attr(ftag, ftag_end, "subject", f->subject, sizeof(f->subject));
        extract_filename_from_subject(f->subject, f->filename, sizeof(f->filename));

        const char *sp = ftag_end + 1;
        size_t scap = 0;
        while (sp < fclose_tag) {
            const char *stag = strstr(sp, "<segment ");
            if (!stag || stag >= fclose_tag) break;
            const char *stag_end = strchr(stag, '>');
            if (!stag_end || stag_end >= fclose_tag) break;
            const char *sclose = strstr(stag_end + 1, "</segment>");
            if (!sclose || sclose >= fclose_tag) break;

            if (f->segment_count >= scap) {
                size_t ncap = scap ? scap * 2 : 32;
                NzbSegment *ns = (NzbSegment *)realloc(f->segments, ncap * sizeof(NzbSegment));
                if (!ns) { nzb_free(doc); return -1; }
                f->segments = ns;
                scap = ncap;
            }
            NzbSegment *seg = &f->segments[f->segment_count];
            memset(seg, 0, sizeof(*seg));
            char num_s[32] = {0}, bytes_s[32] = {0};
            get_attr(stag, stag_end, "number", num_s, sizeof(num_s));
            get_attr(stag, stag_end, "bytes", bytes_s, sizeof(bytes_s));
            seg->number = atoi(num_s);
            seg->bytes = strtoull(bytes_s, NULL, 10);
            xml_unescape(stag_end + 1, (size_t)(sclose - (stag_end + 1)),
                         seg->msgid, sizeof(seg->msgid));
            if (seg->number > 0 && seg->msgid[0]) {
                f->approx_total_bytes += seg->bytes;
                f->segment_count++;
            }
            sp = sclose + 10;
        }
        if (f->segment_count > 1) {
            qsort(f->segments, f->segment_count, sizeof(NzbSegment), cmp_seg);
            size_t kept = 1;
            for (size_t i = 1; i < f->segment_count; i++) { /* some are listed twice */
                NzbSegment *have = &f->segments[kept - 1], *more = &f->segments[i];
                if (more->number != have->number) { f->segments[kept++] = *more; continue; }
                /* The smaller one was probably cut off while posting. */
                f->approx_total_bytes -= more->bytes < have->bytes ? more->bytes : have->bytes;
                if (more->bytes > have->bytes) *have = *more;
            }
            f->segment_count = kept;
        }
        f->gap = f->segment_count > 0 && f->segments[f->segment_count - 1].number != (int)f->segment_count;
        doc->file_count++;
        p = fclose_tag + 7;
    }
    return doc->file_count > 0 ? 0 : -1;
}

void nzb_free(NzbDoc *doc) {
    if (!doc) return;
    for (size_t i = 0; i < doc->file_count; i++) {
        free(doc->files[i].segments);
    }
    free(doc->files);
    memset(doc, 0, sizeof(*doc));
}

static int is_video_ext(const char *name) {
    const char *dot = strrchr(name, '.');
    if (!dot) return 0;
    return strcasecmp(dot, ".mkv") == 0 ||
           strcasecmp(dot, ".mp4") == 0 ||
           strcasecmp(dot, ".m2ts") == 0 ||
           strcasecmp(dot, ".ts") == 0 ||
           strcasecmp(dot, ".avi") == 0;
}

/* Repair data, checksums and notes: never the video. */
static int is_extra(const char *name) {
    static const char *ext[] = {".par2", ".nfo", ".sfv", ".srr", ".srs", ".nzb", ".jpg", ".png", ".txt", ".md5"};
    const char *dot = strrchr(name, '.');
    if (!dot) return 0;
    for (size_t i = 0; i < sizeof(ext) / sizeof(ext[0]); i++)
        if (strcasecmp(dot, ext[i]) == 0) return 1;
    return 0;
}

int nzb_is_video_name(const char *name) { return is_video_ext(name); }
int nzb_is_extra_name(const char *name) { return is_extra(name); }

/* Part number (from 0) and length of the shared name; -1 when not a part. */
static int part_number(const char *name, size_t *base_len) {
    size_t n = strlen(name);
    if (n < 5 || is_extra(name)) return -1;
    const char *e = name + n - 4;
    if (e[0] != '.') return -1;
    int d1 = e[2] >= '0' && e[2] <= '9', d2 = e[3] >= '0' && e[3] <= '9';
    if (strcasecmp(e, ".rar") == 0) {
        const char *p = e;
        while (p > name && p[-1] >= '0' && p[-1] <= '9') p--;
        if (p < e && p - name >= 5 && strncasecmp(p - 5, ".part", 5) == 0) {
            *base_len = (size_t)(p - name);
            return atoi(p);
        }
        *base_len = (size_t)(e - name);
        return 0;
    }
    if (d1 && d2) {
        int num = (e[2] - '0') * 10 + (e[3] - '0');
        *base_len = (size_t)(e - name);
        if (e[1] >= '0' && e[1] <= '9') return (e[1] - '0') * 100 + num;
        if (e[1] >= 'r' && e[1] <= 'z') return (e[1] - 'r') * 100 + num + 1;
        if (e[1] >= 'R' && e[1] <= 'Z') return (e[1] - 'R') * 100 + num + 1;
    }
    return -1;
}

size_t nzb_split_set(const NzbDoc *doc, const NzbFile **out, size_t cap, int *gap) {
    *gap = 0;
    uint64_t best = 0, video = 0;
    const NzbFile *lead = NULL;
    size_t lead_len = 0;
    for (size_t i = 0; i < doc->file_count; i++) {
        const NzbFile *f = &doc->files[i];
        if (is_video_ext(f->filename) && f->approx_total_bytes > video) video = f->approx_total_bytes;
        size_t bl = 0;
        if (part_number(f->filename, &bl) < 0) continue;
        if (lead && bl == lead_len && strncasecmp(f->filename, lead->filename, bl) == 0) continue;
        uint64_t sum = 0;
        for (size_t k = 0; k < doc->file_count; k++) {
            size_t kl = 0;
            if (part_number(doc->files[k].filename, &kl) >= 0 && kl == bl &&
                strncasecmp(doc->files[k].filename, f->filename, bl) == 0) sum += doc->files[k].approx_total_bytes;
        }
        if (sum > best) { best = sum; lead = f; lead_len = bl; }
    }
    if (!lead || best <= video) return 0;
    size_t count = 0;
    for (size_t k = 0; k < doc->file_count; k++) {
        size_t kl = 0;
        const NzbFile *f = &doc->files[k];
        int num = part_number(f->filename, &kl);
        if (num < 0 || kl != lead_len || f->segment_count == 0 ||
            strncasecmp(f->filename, lead->filename, kl) != 0) continue;
        size_t at = count;
        int dup = 0;
        for (size_t j = 0; j < count; j++) {
            size_t jl = 0;
            int jn = part_number(out[j]->filename, &jl);
            if (jn == num) { /* posted twice */
                if (out[j]->gap && !f->gap) out[j] = f;
                dup = 1;
                break;
            }
            if (jn > num) { at = j; break; }
        }
        if (dup) continue;
        if (count >= cap) return 0;
        for (size_t j = count; j > at; j--) out[j] = out[j - 1];
        out[at] = f;
        count++;
    }
    size_t l = 0;
    int first = count ? part_number(out[0]->filename, &l) : 0, last = count ? part_number(out[count - 1]->filename, &l) : 0;
    const char *ext = count ? out[count - 1]->filename + l : "";
    if (ext[0] == '.' && ext[1] >= '0' && ext[1] <= '9') *gap = first > 1 || last - first + 1 != (int)count;
    return count;
}

const NzbFile *nzb_pick_video_file(const NzbDoc *doc) {
    const NzbFile *best_vid = NULL;
    const NzbFile *best_any = NULL;
    for (size_t i = 0; i < doc->file_count; i++) {
        const NzbFile *f = &doc->files[i];
        if (is_extra(f->filename)) continue;
        if (!best_any || f->approx_total_bytes > best_any->approx_total_bytes) best_any = f;
        if (is_video_ext(f->filename)) {
            if (!best_vid || f->approx_total_bytes > best_vid->approx_total_bytes) best_vid = f;
        }
    }
    return best_vid ? best_vid : best_any;
}
