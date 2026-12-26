/* test_phase2a.c — Unit test driver for NZB parser + NNTP client + yEnc decoder. */
#include "nntp.h"
#include "nzb.h"
#include "yenc.h"

#include <arpa/inet.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static int sock_send(void *ctx, const void *buf, size_t len) {
    int fd = *(int *)ctx;
    const uint8_t *p = (const uint8_t *)buf;
    while (len > 0) {
        ssize_t n = send(fd, p, len, 0);
        if (n <= 0) return -1;
        p += n;
        len -= (size_t)n;
    }
    return 0;
}

static ssize_t sock_recv(void *ctx, void *buf, size_t len) {
    int fd = *(int *)ctx;
    return recv(fd, buf, len, 0);
}

int main(int argc, char **argv) {
    if (argc < 4) {
        fprintf(stderr, "usage: %s <nzb_path> <nntp_port> <out_path>\n", argv[0]);
        return 2;
    }
    FILE *nf = fopen(argv[1], "rb");
    if (!nf) { perror("open nzb"); return 1; }
    fseek(nf, 0, SEEK_END);
    long nlen = ftell(nf);
    fseek(nf, 0, SEEK_SET);
    char *xml = (char *)malloc((size_t)nlen + 1);
    if (fread(xml, 1, (size_t)nlen, nf) != (size_t)nlen) return 1;
    xml[nlen] = '\0';
    fclose(nf);

    NzbDoc doc;
    if (nzb_parse(xml, (size_t)nlen, &doc) != 0) {
        fprintf(stderr, "nzb_parse failed\n");
        return 1;
    }
    free(xml);

    const NzbFile *vf = nzb_pick_video_file(&doc);
    if (!vf) { fprintf(stderr, "no video file in nzb\n"); return 1; }
    printf("NZB picked: %s (%zu segments, ~%llu encoded bytes)\n",
           vf->filename, vf->segment_count, (unsigned long long)vf->approx_total_bytes);

    int fd = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr;
    memset(&addr, 0, sizeof(addr));
    addr.sin_family = AF_INET;
    addr.sin_port = htons((uint16_t)atoi(argv[2]));
    addr.sin_addr.s_addr = inet_addr("127.0.0.1");
    if (connect(fd, (struct sockaddr *)&addr, sizeof(addr)) != 0) {
        perror("connect mock nntp");
        return 1;
    }

    NntpIo io = { &fd, sock_send, sock_recv };
    NntpClient c;
    nntp_init(&c, io);

    int code = 0;
    if (nntp_read_banner(&c, &code) != 0) { fprintf(stderr, "banner fail %d\n", code); return 1; }
    if (nntp_auth(&c, "testuser", "testpass", &code) != 0) { fprintf(stderr, "auth fail %d\n", code); return 1; }

    FILE *of = fopen(argv[3], "wb");
    if (!of) { perror("open out"); return 1; }
    uint8_t *buf = (uint8_t *)malloc(2 * 1024 * 1024);
    size_t total_out = 0;
    for (size_t i = 0; i < vf->segment_count; i++) {
        size_t got = 0;
        YencState st;
        int rc = nntp_fetch_body_yenc(&c, vf->segments[i].msgid, buf, 2 * 1024 * 1024, &got, &st);
        if (rc != 0) {
            fprintf(stderr, "segment %d (%s) failed rc=%d\n",
                    vf->segments[i].number, vf->segments[i].msgid, rc);
            return 1;
        }
        fwrite(buf, 1, got, of);
        total_out += got;
        printf("  seg %d ok: %zu bytes (crc=%08x verified)\n",
               vf->segments[i].number, got, st.running_crc);
    }
    fclose(of);
    nntp_quit(&c);
    close(fd);
    free(buf);
    nzb_free(&doc);
    printf("DONE: reassembled %zu bytes\n", total_out);
    return 0;
}
