# What scripts/look-linux.sh runs skylog in: Rust, a compositor and an X server
# that no screen shows, a Vulkan that draws in software, and two families of
# fonts. No xdg-desktop-portal, so that no file dialog can be shown.
ARG RUST
FROM rust:${RUST}-trixie
RUN apt-get update && apt-get install -y --no-install-recommends \
    fonts-cantarell fonts-liberation \
    imagemagick \
    libfontconfig-dev libvulkan1 libwayland-client0 libxcb1-dev \
    libxkbcommon-dev libxkbcommon-x11-dev \
    mesa-vulkan-drivers \
    weston \
    xvfb \
  && rm -rf /var/lib/apt/lists/*
