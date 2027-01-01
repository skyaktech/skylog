# What scripts/confirm-gates-in-docker.sh runs the gates in: Ubuntu 24.04 with
# what a build of skylog takes, git, gh and rustup, which gets the Rust of
# rust-toolchain.toml at the first build. The user is not root, as the tests
# ask.
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
    build-essential ca-certificates \
    fontconfig fonts-dejavu-core \
    gh git \
    libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
    perl pkg-config \
    rustup \
  && rm -rf /var/lib/apt/lists/*
RUN useradd --create-home --uid 1500 --shell /bin/bash gates
USER gates
ENV HOME=/home/gates USER=gates LOGNAME=gates LANG=C.UTF-8
WORKDIR /home/gates
