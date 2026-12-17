#!/usr/bin/env bash
set -euo pipefail

# Install mise, then the pilot's tools at the versions mise.toml pins, the
# same command the baseline arm runs on the runner.
version=2026.12.7
case $(uname -m) in
  x86_64) platform=linux-x64 sha=76af7c63ab8c198f9a3e071839b6b3d1b68697d39e99b9af7d3b3c103abefc1d ;;
  aarch64) platform=linux-arm64 sha=c62afb6a98df20fb9c874c69df6deea0e22390a47e3f5360c1a8977741307740 ;;
  *) echo "unsupported architecture $(uname -m)" >&2 && exit 1 ;;
esac
curl -fsSL --retry 3 -o /usr/local/bin/mise \
  "https://github.com/jdx/mise/releases/download/v$version/mise-v$version-$platform"
echo "$sha  /usr/local/bin/mise" | sha256sum -c -
chmod +x /usr/local/bin/mise
mise install rust buf cargo-nextest github:taiki-e/cargo-llvm-cov
cargo nextest --version
cargo llvm-cov --version

# Rust defaults to LLD on x86_64. Use the bundled linker on ARM64 too.
if [[ $platform == linux-arm64 ]]; then
  ln -s "$(rustc --print sysroot)/lib/rustlib/aarch64-unknown-linux-gnu/bin/gcc-ld/ld.lld" /usr/local/bin/ld
  cc -Wl,--version | grep LLD
fi
