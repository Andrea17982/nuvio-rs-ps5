/* Picture subtitles (Blu-ray PGS and DVD). Included by nuvio_engine.c.
 * The demuxer only stores the packets of every track; the UI thread unpacks the
 * chosen track when its time comes, so switching is instant and costs nothing. */

#define SUBP_RING  512
#define SUBP_BYTES (6 * 1024 * 1024)   /* per track */

typedef struct {
    int64_t  pts_us;
    int64_t  dur_us;
    int      size;
    uint8_t *data;
} SubPkt;

typedef struct SubPktRing {
    SubPkt  p[SUBP_RING];
    int64_t first, next;               /* running numbers; slot = number % SUBP_RING */
    int64_t bytes;
} SubPktRing;

static volatile int g_sub_epoch = 0;   /* a jump empties the rings */
static volatile int g_sub_delay_ms = 0;

/* Only touched by the UI thread. */
static struct {
    int      stream, epoch;
    int64_t  next;
    int64_t  start_us, end_us;
    int      n, cw, ch;
    struct { int x, y, w, h; uint32_t *px; } r[4];
    int      shown;
} g_simg = { -1, -1, 0, 0, 0, 0, 0, 0, {{0}}, 0 };

static int sub_is_image(int codec_id) {
    return codec_id == AV_CODEC_ID_HDMV_PGS_SUBTITLE || codec_id == AV_CODEC_ID_DVD_SUBTITLE;
}

static void subp_drop_oldest(SubPktRing *q) {
    SubPkt *o = &q->p[q->first % SUBP_RING];
    q->bytes -= o->size;
    free(o->data);
    o->data = NULL;
    q->first++;
}

/* Call with g_sub_mtx held. */
static void subp_clear(SubPktRing *q) {
    while (q && q->first < q->next) subp_drop_oldest(q);
}

static void subp_push(SubPktRing *q, const AVPacket *pkt, int64_t pts_us, int64_t dur_us) {
    if (!q || pkt->size <= 0 || pkt->size > SUBP_BYTES) return;
    uint8_t *d = (uint8_t *)malloc((size_t)pkt->size + AV_INPUT_BUFFER_PADDING_SIZE);
    if (!d) return;
    memcpy(d, pkt->data, (size_t)pkt->size);
    memset(d + pkt->size, 0, AV_INPUT_BUFFER_PADDING_SIZE);
    pthread_mutex_lock(&g_sub_mtx);
    while (q->first < q->next && (q->next - q->first >= SUBP_RING || q->bytes + pkt->size > SUBP_BYTES)) subp_drop_oldest(q);
    SubPkt *n = &q->p[q->next % SUBP_RING];
    n->pts_us = pts_us;
    n->dur_us = dur_us;
    n->size = pkt->size;
    n->data = d;
    q->bytes += pkt->size;
    q->next++;
    pthread_mutex_unlock(&g_sub_mtx);
}

static void simg_clear(void) {
    for (int i = 0; i < g_simg.n; i++) { free(g_simg.r[i].px); g_simg.r[i].px = NULL; }
    g_simg.n = 0;
}

static void simg_reset(int stream) {
    simg_clear();
    g_simg.stream = stream;
    g_simg.epoch = g_sub_epoch;
    g_simg.next = -1;
}

/* A PGS set that needs nothing from before it. DVD pictures all stand alone. */
static int subp_is_start(int codec_id, const SubPkt *k) {
    if (codec_id != AV_CODEC_ID_HDMV_PGS_SUBTITLE) return 1;
    return k->size > 10 && k->data[0] == 0x16 && (k->data[10] & 0xC0);
}

static void simg_store(const AVSubtitle *s, const AVCodecContext *c, int64_t pts_us, int64_t dur_us) {
    simg_clear();
    g_simg.cw = c->width > 0 ? c->width : 1920;
    g_simg.ch = c->height > 0 ? c->height : 1080;
    g_simg.start_us = pts_us + (int64_t)s->start_display_time * 1000LL;
    /* PGS stays until the next set replaces it; the muxer often knows the length. */
    g_simg.end_us = pts_us + (dur_us > 0 ? dur_us : 60000000LL);
    if (c->codec_id == AV_CODEC_ID_DVD_SUBTITLE && s->end_display_time > s->start_display_time && s->end_display_time < 60000)
        g_simg.end_us = pts_us + (int64_t)s->end_display_time * 1000LL;
    for (unsigned i = 0; i < s->num_rects && g_simg.n < 4; i++) {
        const AVSubtitleRect *r = s->rects[i];
        if (!r || r->type != SUBTITLE_BITMAP || r->w <= 0 || r->h <= 0 || r->w > 4096 || r->h > 2304 || !r->data[0] || !r->data[1]) continue;
        uint32_t *px = (uint32_t *)malloc((size_t)r->w * (size_t)r->h * 4);
        if (!px) continue;
        const uint32_t *pal = (const uint32_t *)r->data[1];
        for (int y = 0; y < r->h; y++) {
            const uint8_t *src = r->data[0] + (ptrdiff_t)y * r->linesize[0];
            for (int x = 0; x < r->w; x++) px[(size_t)y * r->w + x] = pal[src[x]];
        }
        int n = g_simg.n++;
        g_simg.r[n].x = r->x; g_simg.r[n].y = r->y;
        g_simg.r[n].w = r->w; g_simg.r[n].h = r->h;
        g_simg.r[n].px = px;
    }
}

/* Brings the chosen picture subtitle up to date. 1 = the picture on screen has
 * to change, 0 = nothing new. *visible says whether there is one now. */
int nuvio_player_subtitle_image_update(int *visible) {
    if (visible) *visible = 0;
    if (!g_fmt) return 0;
    int64_t t_us = (g_audio_clock_valid ? g_audio_clock_us : g_last_pos_us) - (int64_t)g_sub_delay_ms * 1000;
    int sidx = g_sidx, changed = 0;
    SubTrack *t = sidx >= 0 ? sub_find_track_by_stream(sidx) : NULL;
    if (!t || !t->ring || !t->ctx) {
        if (g_simg.shown) { simg_reset(-1); g_simg.shown = 0; return 1; }
        return 0;
    }
    if (g_simg.stream != sidx || g_simg.epoch != g_sub_epoch) {
        simg_reset(sidx);
        avcodec_flush_buffers(t->ctx);
        changed = g_simg.shown;
    }
    AVPacket *pkt = av_packet_alloc();
    if (!pkt) return 0;
    for (int guard = 0; guard < 64; guard++) {
        int64_t pts = 0, dur = 0;
        int have = 0;
        pthread_mutex_lock(&g_sub_mtx);
        SubPktRing *q = t->ring;
        if (g_simg.next < q->first) {
            /* Fresh start: the last full set before now. */
            g_simg.next = q->first;
            for (int64_t i = q->next - 1; i >= q->first; i--) {
                const SubPkt *k = &q->p[i % SUBP_RING];
                if (k->pts_us <= t_us && subp_is_start(t->codec_id, k)) { g_simg.next = i; break; }
            }
        }
        if (g_simg.next < q->next) {
            const SubPkt *k = &q->p[g_simg.next % SUBP_RING];
            if (k->pts_us <= t_us && av_new_packet(pkt, k->size) == 0) {
                memcpy(pkt->data, k->data, (size_t)k->size);
                pts = k->pts_us;
                dur = k->dur_us;
                have = 1;
                g_simg.next++;
            }
        }
        pthread_mutex_unlock(&g_sub_mtx);
        if (!have) break;
        AVSubtitle s;
        memset(&s, 0, sizeof(s));
        int got = 0;
        if (avcodec_decode_subtitle2(t->ctx, &s, &got, pkt) >= 0 && got) {
            simg_store(&s, t->ctx, pts, dur);
            changed = 1;
        }
        avsubtitle_free(&s);
        av_packet_unref(pkt);
    }
    av_packet_free(&pkt);
    int now = g_simg.n > 0 && t_us >= g_simg.start_us && t_us < g_simg.end_us;
    if (now != g_simg.shown) changed = 1;
    g_simg.shown = now;
    if (visible) *visible = now;
    return changed;
}

/* Draws it into the see-through OSD picture (ARGB). `floor_y` keeps it above the
 * controls. */
void nuvio_player_subtitle_image_draw(uint32_t *fb, int w, int h, int floor_y) {
    if (!fb || !g_simg.shown) return;
    int cw = g_simg.cw, ch = g_simg.ch;
    int dw = w, dh = h;                 /* the subtitle canvas on screen */
    if (cw >= 1280) dh = (int)((int64_t)w * ch / cw);
    int oy = (h - dh) / 2;
    for (int i = 0; i < g_simg.n; i++) {
        int rw = g_simg.r[i].w, rh = g_simg.r[i].h;
        int x0 = (int)((int64_t)g_simg.r[i].x * dw / cw), y0 = oy + (int)((int64_t)g_simg.r[i].y * dh / ch);
        int tw = (int)((int64_t)rw * dw / cw), th = (int)((int64_t)rh * dh / ch);
        if (y0 + th > floor_y && y0 > h / 2) y0 = floor_y - th;
        if (tw < 1 || th < 1) continue;
        for (int y = 0; y < th; y++) {
            int dy = y0 + y;
            if (dy < 0 || dy >= h) continue;
            const uint32_t *src = g_simg.r[i].px + (size_t)((int64_t)y * rh / th) * rw;
            uint32_t *dst = fb + (size_t)dy * w;
            for (int x = 0; x < tw; x++) {
                int dx = x0 + x;
                if (dx < 0 || dx >= w) continue;
                uint32_t s = src[(int64_t)x * rw / tw], sa = s >> 24;
                if (!sa) continue;
                uint32_t d = dst[dx], da = d >> 24;
                if (sa == 255 || !da) { dst[dx] = s; continue; }
                uint32_t inv = 255 - sa, oa = sa + da * inv / 255, out = oa << 24;
                for (int sh = 0; sh <= 16; sh += 8) {
                    uint32_t v = (((s >> sh) & 255) * sa * 255 + ((d >> sh) & 255) * da * inv) / (oa * 255);
                    out |= (v > 255 ? 255 : v) << sh;
                }
                dst[dx] = out;
            }
        }
    }
}

/* Later when positive, for text and picture subtitles. */
void nuvio_player_set_subtitle_delay(int ms) { g_sub_delay_ms = ms; }
