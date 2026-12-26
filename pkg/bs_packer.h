/* Turns compressed audio into IEC 61937 bursts, the form in which it travels
 * over HDMI. No console calls in here, so it also runs in tests on a PC. */
#ifndef BS_PACKER_H
#define BS_PACKER_H

#include <stddef.h>
#include <stdint.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libswresample/swresample.h>

typedef struct {
    AVFormatContext *mux;       /* FFmpeg "spdif" muxer writing into buf */
    AVCodecParameters *par;     /* what the muxer was opened for */
    uint8_t *buf;               /* bursts waiting for the port */
    size_t   len, cap;
    int      oom;
    int64_t  seq;               /* packets numbered for the muxer */
    /* Only when the track is converted to Dolby Digital 5.1. */
    AVCodecContext *enc;
    struct SwrContext *swr;
    int      in_rate, in_fmt, in_ch;
    AVFrame *efrm;              /* 1536 samples being collected */
    int      efill;
    AVPacket *epkt;
    int      pcm;               /* unpacked to 7.1 instead, see bsp_open_pcm() */
} BsPacker;

/* Passes `par` through untouched. 0 = ok. */
int  bsp_open(BsPacker *p, const AVCodecParameters *par);
/* Converts decoded sound to Dolby Digital 5.1 at 640 kbit/s. 0 = ok. */
int  bsp_open_encoder(BsPacker *p);
/* No bursts: 48 kHz S16 in 8 channels, FL FR FC LFE BL BR SL SR. 0 = ok. */
int  bsp_open_pcm(BsPacker *p);
/* Forgets everything half done (after a jump). 0 = ok. */
int  bsp_reset(BsPacker *p);
void bsp_close(BsPacker *p);
/* One packet of the track. Negative when it could not be used. */
int  bsp_packet(BsPacker *p, const AVPacket *pkt);
/* One decoded frame, for bsp_open_encoder() and bsp_open_pcm(). */
int  bsp_frame(BsPacker *p, const AVFrame *frm);
void bsp_consume(BsPacker *p, size_t n);

#endif
