#!/usr/bin/env bash
set -euo pipefail

version() {
  awk -F '"' -v tool="$1" '$1 == tool " = " {print $2}' mise.toml
}

rust=$(awk -F '"' '/^rust = / {print $2}' mise.toml)
nextest=$(version cargo-nextest)
cov=$(awk -F '"' '/^"github:taiki-e\/cargo-llvm-cov"/ {print $4}' mise.toml)
arch=$(uname -m)
triple="$arch-unknown-linux-gnu"
rustup toolchain install "$rust" --profile minimal --component llvm-tools
rustup default "$rust"
curl -fsSL --retry 3 "https://github.com/bufbuild/buf/releases/download/v$(version buf)/buf-Linux-$arch" -o /usr/local/bin/buf
chmod +x /usr/local/bin/buf
curl -fsSL --retry 3 "https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-$nextest/cargo-nextest-$nextest-$triple.tar.gz" |
  tar -xz -C /usr/local/bin cargo-nextest
curl -fsSL --retry 3 "https://github.com/taiki-e/cargo-llvm-cov/releases/download/$cov/cargo-llvm-cov-$triple.tar.gz" |
  tar -xz -C /usr/local/bin cargo-llvm-cov
cargo nextest --version
cargo llvm-cov --version

# Rust defaults to LLD on x86_64. Use the bundled linker on ARM64 too.
if [[ $arch == aarch64 ]]; then
  ln -s "$(rustc --print sysroot)/lib/rustlib/$triple/bin/gcc-ld/ld.lld" /usr/local/bin/ld
  cc -Wl,--version | grep LLD
fi
