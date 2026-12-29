/* nzb.h — Lightweight NZB XML parser for direct-play video streaming (GPL-3.0-or-later). */
#pragma once
#include <stddef.h>
#include <stdint.h>

typedef struct {
    int number;
    uint64_t bytes;        /* encoded bytes from NZB attribute */
    char msgid[256];       /* without angle brackets */
} NzbSegment;

typedef struct {
    char subject[512];
    char filename[256];
    NzbSegment *segments;
    size_t segment_count;
    uint64_t approx_total_bytes;
    int gap;               /* the list does not name every segment from 1 on */
} NzbFile;

typedef struct {
    NzbFile *files;
    size_t file_count;
} NzbDoc;

int nzb_parse(const char *xml, size_t len, NzbDoc *doc);
void nzb_free(NzbDoc *doc);

/* Pick the best playable video file (.mkv/.mp4/.m2ts/.ts, or largest file if none match). */
const NzbFile *nzb_pick_video_file(const NzbDoc *doc);

/* Names: a video, or repair data and notes. */
int nzb_is_video_name(const char *name);
int nzb_is_extra_name(const char *name);

/* The largest multi-part set (.partNN.rar, .rar/.r00/.r01, .001/.002), in order.
 * Returns the number of parts written to out, 0 when there is none that is
 * larger than the best plain video file. `gap` is set when a .001 part is not
 * there; the sizes in the headers of a RAR set tell the same later. */
size_t nzb_split_set(const NzbDoc *doc, const NzbFile **out, size_t cap, int *gap);
