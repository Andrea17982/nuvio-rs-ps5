/* Minimal C shims for EVO-PLAYER-PS5 media modules (logs -> /data/nuvio-rs/nuvio-rs.log). */
#include <fcntl.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static void write_log_line(const char *prefix, const char *msg) {
    int fd = open("/data/nuvio-rs/nuvio-rs.log", O_WRONLY | O_CREAT | O_APPEND, 0666);
    if (fd >= 0) {
        if (prefix && prefix[0]) {
            (void)write(fd, prefix, strlen(prefix));
        }
        (void)write(fd, msg, strlen(msg));
        (void)write(fd, "\n", 1);
        close(fd);
    }
}

void evo_boot_log(const char *fmt, ...) {
    char buf[512];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    write_log_line("[evo] ", buf);
}

void evo_log_level(int level, const char *fmt, ...) {
    char buf[512];
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(buf, sizeof(buf), fmt, ap);
    va_end(ap);
    const char *pfx = (level == 2) ? "[evo ERR] " : (level == 1) ? "[evo WARN] " : "[evo] ";
    write_log_line(pfx, buf);
}

void evo_boot_log_flush(void) {}
void evo_boot_log_kick(void) {}
void evo_boot_log_crash_drain(int fd) { (void)fd; }
int  evo_log_file_path(char *out, size_t cap) {
    if (!out || cap == 0) return 0;
    snprintf(out, cap, "/data/nuvio-rs/nuvio-rs.log");
    return 1;
}
void evo_log_redact(char *line, size_t cap) { (void)line; (void)cap; }

/* Watchdog callbacks referenced by evo_vdec_native.c (nwd_thread_main). */
int g_pb_decode_fatal = 0;
int video_decode_done = 0;

void toast(const char *title, const char *msg) {
    char buf[512];
    snprintf(buf, sizeof(buf), "%s: %s",
             title ? title : "INFO",
             msg ? msg : "");
    write_log_line("[toast] ", buf);
}
