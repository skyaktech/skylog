# What scripts/bench-linux.sh runs the benches in: Rust, what a build of skylog
# takes, the Vulkan drivers of Mesa, and a font with a fixed width.
ARG RUST
FROM rust:${RUST}-trixie
RUN apt-get update && apt-get install -y --no-install-recommends \
    fonts-dejavu-core \
    libfontconfig-dev libvulkan1 libxcb1-dev \
    libxkbcommon-dev libxkbcommon-x11-dev \
    mesa-vulkan-drivers \
    vulkan-tools \
  && rm -rf /var/lib/apt/lists/*
