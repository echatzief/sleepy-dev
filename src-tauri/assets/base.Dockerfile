# jobless-developer fallback base image: used when the repo has no devcontainer or Dockerfile.
FROM debian:bookworm-slim

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      bash ca-certificates curl git build-essential pkg-config \
      python3 python3-pip python3-venv \
      xz-utils unzip less procps ripgrep fd-find \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    PATH=/usr/local/cargo/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
 && chmod -R a+rwX "$RUSTUP_HOME" "$CARGO_HOME" \
 && rustc --version && cargo --version

WORKDIR /workspace
