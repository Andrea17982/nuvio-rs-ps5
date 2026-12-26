#!/usr/bin/env bash
set -euo pipefail
exec > /work/build.log 2>&1

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends python3-jsonschema python3-jinja2 >/dev/null

rm -rf /tmp/mbedtls
export PS5_PAYLOAD_SDK=/opt/ps5sdk

git clone --depth 1 --branch mbedtls-3.6 https://github.com/Mbed-TLS/mbedtls.git /tmp/mbedtls
git -C /tmp/mbedtls submodule update --init --depth 1 framework >/dev/null 2>&1 || true

python3 - <<'PY'
p = '/tmp/mbedtls/include/mbedtls/mbedtls_config.h'
s = open(p).read()
for sym in ('MBEDTLS_NET_C', 'MBEDTLS_TIMING_C', 'MBEDTLS_HAVE_TIME_DATE', 'MBEDTLS_ENTROPY_PLATFORM'):
    s = s.replace(f'#define {sym}', f'// #define {sym}')
s = s.replace('// #define MBEDTLS_ENTROPY_HARDWARE_ALT', '#define MBEDTLS_ENTROPY_HARDWARE_ALT')
if '#define MBEDTLS_ENTROPY_HARDWARE_ALT' not in s:
    s += '\n#define MBEDTLS_ENTROPY_HARDWARE_ALT\n'
# Both helpers run many secure connections at once; without this they fail or crash.
s += '\n#define MBEDTLS_THREADING_C\n#define MBEDTLS_THREADING_PTHREAD\n'
open(p, 'w').write(s)
PY

CC="$PS5_PAYLOAD_SDK/bin/prospero-clang"
AR="$PS5_PAYLOAD_SDK/bin/prospero-ar"
make -C /tmp/mbedtls/library -j"$(nproc)" \
  CC="$CC" AR="$AR" \
  CFLAGS="-O2 -fPIC -DMBEDTLS_NO_PLATFORM_ENTROPY -DMBEDTLS_ENTROPY_HARDWARE_ALT -I../include -I../framework/psutil -I." \
  static >/dev/null
echo "=== MBEDTLS READY ==="

"$CC" -std=c11 -O2 -Wall -Wextra -Werror \
  -DMBEDTLS_NO_PLATFORM_ENTROPY -DMBEDTLS_ENTROPY_HARDWARE_ALT \
  -I/tmp/mbedtls/include -I/work \
  /work/ps5_usenet.c /work/nntp.c /work/nzb.c /work/rar.c /work/yenc.c \
  /tmp/mbedtls/library/libmbedtls.a \
  /tmp/mbedtls/library/libmbedx509.a \
  /tmp/mbedtls/library/libmbedcrypto.a \
  -lpthread \
  -o /work/ps5-usenet.elf

ls -la /work/ps5-usenet.elf
sha256sum /work/ps5-usenet.elf
echo "=== BUILD DONE ==="
