# Builds the packages on Ubuntu 22.04, the oldest system that BondSmith's releases support, so that
# they start on everything newer (glibc 2.35).
FROM rust:1.97-bookworm AS rust
FROM ubuntu:22.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl g++ git make perl pkg-config libssl-dev file desktop-file-utils \
    python3 xz-utils \
    libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1 libxcursor1 libxi6 libxrandr2 libxrender1 libxfixes3
COPY --from=rust /usr/local/rustup /usr/local/rustup
COPY --from=rust /usr/local/cargo/bin /usr/local/cargo/bin
ENV RUSTUP_HOME=/usr/local/rustup PATH=/usr/local/cargo/bin:/usr/sbin:/usr/bin:/sbin:/bin
