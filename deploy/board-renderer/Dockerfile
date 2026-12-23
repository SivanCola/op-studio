# syntax=docker/dockerfile:1.26.0@sha256:ecfaec9ed6d810b56388c508f4121597bfbba70d41a6dfeee4d8cad5f295fc32
#
# The headless board renderer, with the software Vulkan driver and the fonts
# it needs. Submodules must be checked out.
#
#   docker build -f deploy/board-renderer/Dockerfile -t op-board-renderer .
#   docker run --rm --network none --read-only --tmpfs /tmp -v "$PWD:/work" \
#     op-board-renderer --input /work/deck.op --output-dir /work/out
#
# The community render worker of op-hub is built on top of this image.
FROM rust:1.94-bookworm@sha256:6ae102bdbf528294bc79ad6e1fae682f6f7c2a6e6621506ba959f9685b308a55 AS builder

RUN sed -ri \
      -e 's|^URIs: http://deb.debian.org/debian$|URIs: http://snapshot.debian.org/archive/debian/20260406T000000Z|' \
      -e 's|^URIs: http://deb.debian.org/debian-security$|URIs: http://snapshot.debian.org/archive/debian-security/20260406T000000Z|' \
      -e '/^Signed-By:/a Check-Valid-Until: no' \
      /etc/apt/sources.list.d/debian.sources \
    && apt-get update && apt-get install -y --no-install-recommends \
      pkg-config libfontconfig1-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /src
COPY . .
RUN cargo build -p op-board-renderer --release --locked \
    && mkdir -p /out/fonts \
    && cp target/release/op-board-renderer /out/ \
    && cp crates/op-host-desktop/assets/fonts/*.ttf packaging/shared/fonts/*.ttf \
      packaging/shared/fonts/*.txt /out/fonts/

FROM debian:bookworm-slim@sha256:abd67ffcfa541b485a3dff59865ab629aa048a6c613e639d36e7456b0b229241 AS runtime
LABEL org.opencontainers.image.title="OP Studio board renderer" \
      org.opencontainers.image.source="https://github.com/ZSeven-W/op-studio"

RUN sed -ri \
      -e 's|^URIs: http://deb.debian.org/debian$|URIs: http://snapshot.debian.org/archive/debian/20260803T000000Z|' \
      -e 's|^URIs: http://deb.debian.org/debian-security$|URIs: http://snapshot.debian.org/archive/debian-security/20260803T000000Z|' \
      -e '/^Signed-By:/a Check-Valid-Until: no' \
      /etc/apt/sources.list.d/debian.sources \
    && apt-get update && apt-get install -y --no-install-recommends \
      ca-certificates libfontconfig1 fonts-noto-cjk fonts-noto-color-emoji \
      mesa-vulkan-drivers \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 openpencil \
    && useradd -r -u 10001 -g openpencil -M -d /app openpencil

COPY --from=builder /out /app
# A missing font becomes Inter, which is what the report says, not DejaVu.
COPY <<'EOF' /etc/fonts/local.conf
<?xml version="1.0"?>
<!DOCTYPE fontconfig SYSTEM "fonts.dtd">
<fontconfig>
  <dir>/app/fonts</dir>
  <alias><family>sans-serif</family><prefer><family>Inter</family></prefer></alias>
</fontconfig>
EOF
# Fontconfig caches the font list, and /tmp is the only writable place.
ENV XDG_CACHE_HOME=/tmp
WORKDIR /tmp
USER 10001:10001
ENTRYPOINT ["/app/op-board-renderer"]
