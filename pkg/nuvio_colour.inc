/* What kind of picture a video holds. Included by nuvio_engine.c.
 * avformat_find_stream_info() is skipped, so the demuxer often knows nothing
 * about the colours: the label sits in the video's own headers. */

/* Fills in the colour fields of `par` from the headers (extradata). */
static void colour_from_headers(AVCodecParameters *par) {
    if (par->color_trc != AVCOL_TRC_UNSPECIFIED && par->color_trc != AVCOL_TRC_RESERVED0) return;
    if (!par->extradata || par->extradata_size <= 0) return;
    const AVCodec *dec = avcodec_find_decoder(par->codec_id);
    AVCodecContext *c = dec ? avcodec_alloc_context3(dec) : NULL;
    if (!c) return;
    c->thread_count = 1;
    /* Opening it reads the headers; no picture is decoded. */
    if (avcodec_parameters_to_context(c, par) >= 0 && avcodec_open2(c, dec, NULL) >= 0 &&
        c->color_trc != AVCOL_TRC_RESERVED0) {
        par->color_trc = c->color_trc;
        if (par->color_primaries == AVCOL_PRI_UNSPECIFIED) par->color_primaries = c->color_primaries;
        if (par->color_space == AVCOL_SPC_UNSPECIFIED) par->color_space = c->colorspace;
        if (par->color_range == AVCOL_RANGE_UNSPECIFIED) par->color_range = c->color_range;
    }
    avcodec_free_context(&c);
}

/* Dolby Vision 7 and 8 have a normal picture underneath; the record says which. */
static void colour_from_dovi(AVCodecParameters *par) {
    const AVPacketSideData *sd = av_packet_side_data_get(par->coded_side_data, par->nb_coded_side_data, AV_PKT_DATA_DOVI_CONF);
    if (!sd || sd->size < sizeof(AVDOVIDecoderConfigurationRecord)) return;
    const AVDOVIDecoderConfigurationRecord *d = (const AVDOVIDecoderConfigurationRecord *)sd->data;
    if (d->dv_profile != 7 && d->dv_profile != 8) return;
    if (par->color_trc == AVCOL_TRC_SMPTE2084 || par->color_trc == AVCOL_TRC_ARIB_STD_B67) return;
    if (d->dv_bl_signal_compatibility_id == 4) par->color_trc = AVCOL_TRC_ARIB_STD_B67;
    else if (d->dv_bl_signal_compatibility_id != 2) par->color_trc = AVCOL_TRC_SMPTE2084;
}

/* The brightest the film gets in nits, 0 when it does not say. */
static int colour_peak(const AVCodecParameters *par) {
    const AVPacketSideData *sd = av_packet_side_data_get(par->coded_side_data, par->nb_coded_side_data, AV_PKT_DATA_CONTENT_LIGHT_LEVEL);
    if (sd && sd->size >= sizeof(AVContentLightMetadata)) {
        unsigned n = ((const AVContentLightMetadata *)sd->data)->MaxCLL;
        if (n >= 100 && n <= 10000) return (int)n;
    }
    sd = av_packet_side_data_get(par->coded_side_data, par->nb_coded_side_data, AV_PKT_DATA_MASTERING_DISPLAY_METADATA);
    if (sd && sd->size >= sizeof(AVMasteringDisplayMetadata)) {
        const AVMasteringDisplayMetadata *m = (const AVMasteringDisplayMetadata *)sd->data;
        if (m->has_luminance && m->max_luminance.den > 0) {
            int n = m->max_luminance.num / m->max_luminance.den;
            if (n >= 100 && n <= 10000) return n;
        }
    }
    return 0;
}
