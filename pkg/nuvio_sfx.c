/*
 * nuvio_sfx.c - Short menu sounds (move, select, back), made here from sine waves.
 *
 * They have a stereo port of their own that opens with the first sound. The
 * player calls nuvio_sfx_stop() before it starts: the port is closed then, so
 * nothing here can touch the sound of a film.
 */
// SPDX-License-Identifier: GPL-3.0-or-later
#include <math.h>
#include <pthread.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

extern int32_t sceAudioOutInit(void);
extern int32_t sceAudioOutOpen(int32_t user_id, int32_t type, int32_t index, uint32_t len, uint32_t freq, uint32_t param);
extern int32_t sceAudioOutOutput(int32_t handle, const void *ptr);
extern int32_t sceAudioOutClose(int32_t handle);

#define PI 3.14159265358979
#define RATE 48000
#define GRAIN 256
#define KINDS 3        /* 0 move, 1 select, 2 back */
#define MAX_LEN 6720   /* 140 ms */
#define VOICES 4
#define TAIL_BLOCKS 24 /* silence after the last sound, so it does not end in a click */

typedef struct { int kind, at, vol; } Voice;

static int16_t g_wave[KINDS][MAX_LEN];
static int g_len[KINDS];
static Voice g_voice[VOICES];
static pthread_mutex_t g_mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_cv = PTHREAD_COND_INITIALIZER;
static int g_started, g_stop, g_tail;
static int g_port = -1, g_open_rc;

/* Adds a tone that starts softly and dies away. */
static void tone(int kind, int from_ms, int len_ms, double hz, double level, double fade_ms) {
    int from = from_ms * RATE / 1000, n = len_ms * RATE / 1000, soft = RATE / 500; /* 2 ms */
    for (int i = 0; i < n && from + i < MAX_LEN; ++i) {
        double t = (double)i / RATE;
        double v = sin(2 * PI * hz * t) + 0.25 * sin(4 * PI * hz * t);
        v *= exp(-t * 1000.0 / fade_ms);
        if (i < soft) v *= (double)i / soft;
        if (n - i < 2 * soft) v *= (double)(n - i) / (2 * soft);
        g_wave[kind][from + i] = (int16_t)(g_wave[kind][from + i] + v * level * 32767.0);
        if (g_len[kind] < from + i + 1) g_len[kind] = from + i + 1;
    }
}

static void make_waves(void) {
    tone(0, 0, 40, 880, 0.12, 9);
    tone(1, 0, 90, 659.26, 0.15, 24);
    tone(1, 45, 95, 987.77, 0.15, 28);
    tone(2, 0, 80, 587.33, 0.14, 22);
    tone(2, 40, 90, 440, 0.14, 26);
}

/* One block of everything that is playing. Returns 0 when nothing is. */
static int mix(int16_t *out) {
    int busy = 0;
    int32_t sum[GRAIN] = {0};
    for (int v = 0; v < VOICES; ++v) {
        Voice *p = &g_voice[v];
        if (p->vol <= 0) continue;
        for (int i = 0; i < GRAIN && p->at < g_len[p->kind]; ++i, ++p->at) sum[i] += g_wave[p->kind][p->at] * p->vol / 100;
        if (p->at >= g_len[p->kind]) p->vol = 0;
        busy = 1;
    }
    for (int i = 0; i < GRAIN; ++i) {
        int32_t s = sum[i] > 32767 ? 32767 : sum[i] < -32768 ? -32768 : sum[i];
        out[2 * i] = out[2 * i + 1] = (int16_t)s;
    }
    return busy;
}

static void *sfx_main(void *arg) {
    static int16_t block[GRAIN * 2];
    (void)arg;
    make_waves();
    (void)sceAudioOutInit();
    pthread_mutex_lock(&g_mu);
    for (;;) {
        int busy = 0;
        for (int v = 0; v < VOICES; ++v) busy |= g_voice[v].vol > 0;
        if (!busy && (g_stop || g_tail <= 0)) {
            if (g_stop) {
                if (g_port >= 0) {
                    (void)sceAudioOutOutput(g_port, NULL); /* waits for the last block */
                    (void)sceAudioOutClose(g_port);
                    g_port = -1;
                }
                g_stop = 0;
                g_tail = 0;
                pthread_cond_broadcast(&g_cv);
            }
            pthread_cond_wait(&g_cv, &g_mu);
            continue;
        }
        if (g_port < 0) {
            g_port = g_open_rc = sceAudioOutOpen(0xFF, 0, 0, GRAIN, RATE, 1);
            if (g_port < 0) { /* no sound this time, the menu goes on */
                memset(g_voice, 0, sizeof(g_voice));
                g_tail = 0;
                continue;
            }
        }
        if (mix(block)) g_tail = TAIL_BLOCKS;
        else g_tail--;
        int port = g_port;
        pthread_mutex_unlock(&g_mu);
        if (sceAudioOutOutput(port, block) < 0) usleep(5000);
        pthread_mutex_lock(&g_mu);
    }
    return NULL;
}

/* vol 0..100. Returns at once. */
void nuvio_sfx_play(int kind, int vol) {
    if (kind < 0 || kind >= KINDS || vol <= 0) return;
    pthread_mutex_lock(&g_mu);
    if (!g_started) {
        pthread_attr_t attr;
        pthread_t t;
        pthread_attr_init(&attr);
        pthread_attr_setstacksize(&attr, 128 * 1024);
        pthread_attr_setdetachstate(&attr, PTHREAD_CREATE_DETACHED);
        g_started = pthread_create(&t, &attr, sfx_main, NULL) == 0;
        pthread_attr_destroy(&attr);
    }
    if (g_started && !g_stop) {
        int pick = 0;
        for (int v = 0; v < VOICES; ++v) {
            if (g_voice[v].vol <= 0) { pick = v; break; }
            if (g_voice[v].at > g_voice[pick].at) pick = v;
        }
        g_voice[pick] = (Voice){ kind, 0, vol > 100 ? 100 : vol };
        pthread_cond_broadcast(&g_cv);
    }
    pthread_mutex_unlock(&g_mu);
}

/* Lets a sound that is playing end and closes the port. Returns 1 when it is
 * closed, 0 when the system did not let go of it within half a second. */
int nuvio_sfx_stop(void) {
    int closed = 0;
    for (int i = 0; i < 100 && !closed; ++i) {
        pthread_mutex_lock(&g_mu);
        closed = !g_started || (g_port < 0 && !g_stop);
        for (int v = 0; v < VOICES; ++v) closed &= g_voice[v].vol <= 0;
        if (!closed) {
            g_stop = 1;
            pthread_cond_broadcast(&g_cv);
        }
        pthread_mutex_unlock(&g_mu);
        if (!closed) usleep(5000);
    }
    return closed;
}

/* The port, or what the system answered when it did not open. 0 = not used yet. */
int nuvio_sfx_state(void) { return g_open_rc; }
