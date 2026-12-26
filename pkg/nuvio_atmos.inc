/* Which sound tracks carry Atmos. Included by nuvio_engine.c.
 * The file does not say so: it shows in the sound itself, so the first packets
 * of every Dolby track are looked at. Reader thread only, except for the answer. */
#define ATMOS_STREAMS 64
#define ATMOS_TRIES   260   /* TrueHD can only be read from every 128th packet or so */
static volatile uint8_t g_atmos[ATMOS_STREAMS];   /* 0 not known, 1 yes, 2 no */
static uint16_t         g_atmos_tries[ATMOS_STREAMS];
static AVCodecContext  *g_atmos_ctx[ATMOS_STREAMS];

static void atmos_reset(void) {
    for (int i = 0; i < ATMOS_STREAMS; i++) {
        if (g_atmos_ctx[i]) avcodec_free_context(&g_atmos_ctx[i]);
        g_atmos[i] = 0;
        g_atmos_tries[i] = 0;
    }
}

static void atmos_look(const AVFormatContext *f, const AVPacket *pkt) {
    int i = pkt->stream_index;
    if (i < 0 || i >= ATMOS_STREAMS || g_atmos[i]) return;
    const AVCodecParameters *par = f->streams[i]->codecpar;
    if (par->codec_id != AV_CODEC_ID_EAC3 && par->codec_id != AV_CODEC_ID_TRUEHD) { g_atmos[i] = 2; return; }
    if (!g_atmos_ctx[i]) {
        const AVCodec *dec = avcodec_find_decoder(par->codec_id);
        AVCodecContext *c = dec ? avcodec_alloc_context3(dec) : NULL;
        if (!c || avcodec_parameters_to_context(c, par) < 0 || avcodec_open2(c, dec, NULL) < 0) {
            avcodec_free_context(&c);
            g_atmos[i] = 2;
            return;
        }
        g_atmos_ctx[i] = c;
    }
    AVCodecContext *c = g_atmos_ctx[i];
    AVFrame *frm = av_frame_alloc();
    int got = 0;
    if (frm && avcodec_send_packet(c, pkt) == 0)
        while (avcodec_receive_frame(c, frm) == 0) { got = 1; av_frame_unref(frm); }
    av_frame_free(&frm);
    if (got) g_atmos[i] = (c->profile == AV_PROFILE_EAC3_DDP_ATMOS || c->profile == AV_PROFILE_TRUEHD_ATMOS) ? 1 : 2;
    else if (++g_atmos_tries[i] >= ATMOS_TRIES) g_atmos[i] = 2;
    if (g_atmos[i]) avcodec_free_context(&g_atmos_ctx[i]);
}

int nuvio_player_track_atmos(int stream_index) {
    return stream_index >= 0 && stream_index < ATMOS_STREAMS && g_atmos[stream_index] == 1;
}
