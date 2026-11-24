#!/bin/sh
# Installs pi into an arbitrary base image without touching the repo's own toolchain:
# Node 24 LTS under /opt/jd-node, pi under /opt/jd-pi, wrapper at /usr/local/bin/pi.
set -eu

PI_VERSION="${1:?usage: install-pi.sh <pi version>}"
PI_PACKAGE="@earendil-works/pi-coding-agent"
NODE_DIST="https://nodejs.org/dist/latest-v24.x"

log() { echo "[jd-pi] $*"; }
have() { command -v "$1" >/dev/null 2>&1; }

is_musl() {
  [ -f /etc/alpine-release ] && return 0
  ls /lib/ld-musl-* >/dev/null 2>&1
}

APT_UPDATED=0
pkg_install() {
  [ "$#" -gt 0 ] || return 0
  if have apt-get; then
    export DEBIAN_FRONTEND=noninteractive
    if [ "$APT_UPDATED" = 0 ]; then apt-get update -qq; APT_UPDATED=1; fi
    apt-get install -y -qq --no-install-recommends "$@"
  elif have apk; then
    apk add --no-cache "$@"
  elif have dnf; then
    dnf install -y "$@"
  elif have microdnf; then
    microdnf install -y "$@"
  elif have yum; then
    yum install -y "$@"
  elif have zypper; then
    zypper --non-interactive install "$@"
  else
    log "no supported package manager to install: $*" >&2
    return 1
  fi
}

# Package name for a tool, per package manager.
pkg_name() {
  case "$1" in
    fd) if have apk; then echo fd; else echo fd-find; fi ;;
    rg) echo ripgrep ;;
    *) echo "$1" ;;
  esac
}

# --- required tools ---------------------------------------------------------------------------
required=""
have git || required="$required git"
have tar || required="$required tar"
have gzip || required="$required gzip"
if ! is_musl; then
  if ! have curl && ! have wget; then required="$required curl"; fi
fi
if [ -n "$required" ]; then
  log "installing:$required ca-certificates"
  # shellcheck disable=SC2086
  pkg_install $required ca-certificates
fi

# --- optional tools pi uses (bash tool, grep/find tools); best effort --------------------------
for tool in bash rg fd; do
  if [ "$tool" = fd ] && have fdfind; then continue; fi
  have "$tool" && continue
  log "installing optional $(pkg_name "$tool")"
  pkg_install "$(pkg_name "$tool")" || log "could not install $(pkg_name "$tool") (continuing)"
done

# --- Node runtime ----------------------------------------------------------------------------
mkdir -p /opt/jd-node/bin
if is_musl; then
  log "musl libc detected: using the distribution's nodejs/npm"
  pkg_install nodejs npm
  ln -sf "$(command -v node)" /opt/jd-node/bin/node
  ln -sf "$(command -v npm)" /opt/jd-node/bin/npm
else
  case "$(uname -m)" in
    aarch64 | arm64) NODE_ARCH=arm64 ;;
    x86_64 | amd64) NODE_ARCH=x64 ;;
    *) log "unsupported architecture: $(uname -m)" >&2; exit 1 ;;
  esac
  fetch() { if have curl; then curl -fsSL "$1" -o "$2"; else wget -q "$1" -O "$2"; fi; }
  fetch "$NODE_DIST/SHASUMS256.txt" /tmp/jd-node-sums.txt
  line="$(grep -E " node-v[0-9.]+-linux-${NODE_ARCH}\.tar\.gz\$" /tmp/jd-node-sums.txt | head -n 1)"
  [ -n "$line" ] || { log "no Node 24 tarball for linux-$NODE_ARCH" >&2; exit 1; }
  sum="${line%% *}"
  file="${line##* }"
  log "downloading $file"
  fetch "$NODE_DIST/$file" /tmp/jd-node.tar.gz
  echo "$sum  /tmp/jd-node.tar.gz" | sha256sum -c - >/dev/null
  tar -xzf /tmp/jd-node.tar.gz -C /opt/jd-node --strip-components=1
  rm -f /tmp/jd-node.tar.gz /tmp/jd-node-sums.txt
fi
log "node $(/opt/jd-node/bin/node --version)"

# --- pi --------------------------------------------------------------------------------------
PATH="/opt/jd-node/bin:$PATH" npm install -g --prefix /opt/jd-pi --no-audit --no-fund --no-update-notifier \
  --ignore-scripts "$PI_PACKAGE@$PI_VERSION"
PI_JS="$(readlink -f /opt/jd-pi/bin/pi)"
[ -f "$PI_JS" ] || { log "pi entry point not found" >&2; exit 1; }
cat >/usr/local/bin/pi <<EOF
#!/bin/sh
exec /opt/jd-node/bin/node "$PI_JS" "\$@"
EOF
chmod 0755 /usr/local/bin/pi
rm -rf /root/.npm

git config --system safe.directory '*'

# Clean package manager caches.
if have apt-get; then rm -rf /var/lib/apt/lists/*; fi

log "pi $(pi --version 2>&1 | head -n 1)"
