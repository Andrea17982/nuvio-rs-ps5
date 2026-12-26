FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update -qq && \
    apt-get install -y -qq --no-install-recommends \
        ca-certificates curl git gcc libc6-dev clang-18 lld-18 llvm-18 make python3 && \
    rm -rf /var/lib/apt/lists/*

RUN git clone --depth 1 https://github.com/ps5-payload-dev/sdk.git /tmp/sdk && \
    DESTDIR=/opt/ps5sdk PS5_PAYLOAD_SDK=/opt/ps5sdk make -C /tmp/sdk install && \
    rm -rf /tmp/sdk

ENV RUSTUP_HOME=/opt/rustup \
    CARGO_HOME=/opt/cargo \
    PATH=/opt/cargo/bin:/opt/ps5sdk/bin:$PATH \
    PS5_PAYLOAD_SDK=/opt/ps5sdk

RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain nightly --profile minimal --component rust-src && \
    rustc --version

WORKDIR /work
