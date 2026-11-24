# jobless-developer fallback base image: used when the repo has no devcontainer or Dockerfile.
# A full polyglot build image, so agents can build, lint and test without installing anything:
# Rust (+ clippy, rustfmt), Node (+ pnpm, yarn), Python (+ uv), Go, Java (+ Maven), and the native
# libraries common builds link against (OpenSSL, SQLite, Postgres, GTK/WebKit for Tauri, ...).
FROM node:24-trixie-slim AS node
FROM golang:trixie AS go
FROM ghcr.io/astral-sh/uv:latest AS uv

FROM debian:trixie-slim

ENV DEBIAN_FRONTEND=noninteractive \
    LANG=C.UTF-8 \
    LC_ALL=C.UTF-8

# Build tooling, language runtimes from Debian, and native -dev libraries.
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      bash ca-certificates curl wget git git-lfs openssh-client gnupg \
      build-essential pkg-config cmake ninja-build autoconf automake libtool \
      clang lld llvm-dev libclang-dev protobuf-compiler \
      xz-utils zip unzip bzip2 zstd file less procps jq ripgrep fd-find sqlite3 \
      python3 python3-dev python3-pip python3-venv python-is-python3 \
      default-jdk-headless maven \
      libssl-dev zlib1g-dev libbz2-dev liblzma-dev libzstd-dev libffi-dev libreadline-dev libncurses-dev \
      libsqlite3-dev libpq-dev libxml2-dev libxslt1-dev libyaml-dev libcurl4-openssl-dev \
      libdbus-1-dev libudev-dev libusb-1.0-0-dev libasound2-dev libfontconfig-dev libfreetype-dev \
      libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev \
      libayatana-appindicator3-dev librsvg2-dev libxdo-dev \
      xvfb xauth \
 && ln -sf /usr/bin/fdfind /usr/local/bin/fd \
 && rm -rf /var/lib/apt/lists/*

ENV RUSTUP_HOME=/usr/local/rustup \
    CARGO_HOME=/usr/local/cargo \
    GOROOT=/usr/local/go \
    GOPATH=/go \
    PATH=/usr/local/cargo/bin:/usr/local/go/bin:/go/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

# Login shells (`sh -lc`, used for exec'd commands) reset PATH in /etc/profile; restore the toolchains.
RUN printf 'export PATH="/usr/local/cargo/bin:/usr/local/go/bin:/go/bin:$PATH"\n' > /etc/profile.d/jd-toolchains.sh

# Rust
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable \
      --component clippy,rustfmt \
 && chmod -R a+rwX "$RUSTUP_HOME" "$CARGO_HOME" \
 && rustc --version && cargo --version && cargo clippy --version && cargo fmt --version

# Node + package managers (installed now: the run proxy may not allow corepack downloads)
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
COPY --from=node /usr/local/include/node /usr/local/include/node
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
 && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
 && npm install -g --no-audit --no-fund --no-update-notifier pnpm@10 yarn@1 \
 && rm -rf /root/.npm \
 && node --version && npm --version && pnpm --version && yarn --version

# Go
COPY --from=go /usr/local/go /usr/local/go
RUN mkdir -p "$GOPATH" && chmod -R a+rwX "$GOPATH" && go version

# Python: uv / uvx (pip and venv come from Debian)
COPY --from=uv /uv /uvx /usr/local/bin/
RUN python --version && uv --version

WORKDIR /workspace
