/* bs_test <in.mkv> <pass|enc> <out.spdif>: packs the first sound track and
 * prints how much play time went in and came out. */
#include "../pkg/bs_packer.h"
#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    AVFormatContext *f = NULL;
    if (avformat_open_input(&f, argv[1], NULL, NULL) < 0) return 3;
    avformat_find_stream_info(f, NULL);
    int a = av_find_best_stream(f, AVMEDIA_TYPE_AUDIO, -1, -1, NULL, 0);
    AVCodecParameters *par = f->streams[a]->codecpar;
    int pcm = !strcmp(argv[2], "pcm"), enc = pcm || !strcmp(argv[2], "enc");
    AVCodecContext *d = NULL;
    BsPacker p;
    if (enc) {
        const AVCodec *c = avcodec_find_decoder(par->codec_id);
        d = avcodec_alloc_context3(c);
        avcodec_parameters_to_context(d, par);
        if (avcodec_open2(d, c, NULL) < 0) return 4;
    }
    if (pcm ? bsp_open_pcm(&p) : enc ? bsp_open_encoder(&p) : bsp_open(&p, par)) { printf("open failed\n"); return 5; }
    size_t rate = 48000 * (pcm ? 16 : 4);
    if (!enc && par->codec_id == AV_CODEC_ID_EAC3) rate = 192000 * 4;
    if (!enc && par->codec_id == AV_CODEC_ID_TRUEHD) rate = 192000 * 16;
    FILE *o = fopen(argv[3], "wb");
    AVPacket *k = av_packet_alloc();
    AVFrame *fr = av_frame_alloc();
    size_t total = 0;
    int bad = 0, n = 0;
    double t0 = -1, t1 = 0, worst = 0;
    while (av_read_frame(f, k) >= 0) {
        if (k->stream_index == a) {
            double t = k->pts * av_q2d(f->streams[a]->time_base);
            /* The sound must keep its place in time: compare before adding. */
            if (t0 >= 0) { double off = (t - t0) - (double)total / rate; if (off > worst) worst = off; if (off < -worst) worst = -off; }
            int rc = 0;
            if (enc) {
                if (avcodec_send_packet(d, k) == 0)
                    while (avcodec_receive_frame(d, fr) == 0) { if (bsp_frame(&p, fr)) rc = -1; av_frame_unref(fr); }
            } else rc = bsp_packet(&p, k);
            if (rc) bad++;
            else if (t0 < 0) t0 = t;
            t1 = t;
            n++;
            /* Halfway: what a jump does. */
            if (n == 100) { fwrite(p.buf, 1, p.len, o); total += p.len; p.len = 0; if (bsp_reset(&p)) return 6; t0 = -1; total = 0; }
            if (p.len) { fwrite(p.buf, 1, p.len, o); total += p.len; bsp_consume(&p, p.len); }
        }
        av_packet_unref(k);
    }
    fclose(o);
    printf("%s %s ch=%d rate=%d packets=%d bad=%d in=%.3fs out=%.3fs worst offset=%.0f ms\n", avcodec_get_name(par->codec_id), argv[2],
           par->ch_layout.nb_channels, par->sample_rate, n, bad, t1 - t0, (double)total / rate, worst * 1000);
    bsp_close(&p);
    av_packet_free(&k);
    av_frame_free(&fr);
    if (d) avcodec_free_context(&d);
    avformat_close_input(&f);
    return bad != 0;
}
