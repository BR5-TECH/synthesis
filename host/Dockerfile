# The build of `synthesis-host` for Linux (RNB-FR-TASK). Ubuntu 22.04 gives
# glibc 2.35, so the program also works on each later distribution.
FROM ubuntu:22.04 AS toolchain
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential ca-certificates cmake curl git perl pkg-config clang unzip \
  && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.101.0
