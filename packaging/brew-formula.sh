#!/bin/sh
# Usage: packaging/brew-formula.sh 0.1.0 > ../homebrew-tap/Formula/zonectl.rb
set -eu
v="$1"
sums=$(curl -fsSL "https://github.com/notrab/zonectl/releases/download/v$v/SHA256SUMS")
sha() { echo "$sums" | grep "$1.tar.gz" | cut -d' ' -f1; }
sed -e "s/VERSION/$v/g" \
    -e "s/SHA256_AARCH64_APPLE_DARWIN/$(sha aarch64-apple-darwin)/" \
    -e "s/SHA256_X86_64_APPLE_DARWIN/$(sha x86_64-apple-darwin)/" \
    -e "s/SHA256_AARCH64_UNKNOWN_LINUX_GNU/$(sha aarch64-unknown-linux-gnu)/" \
    -e "s/SHA256_X86_64_UNKNOWN_LINUX_GNU/$(sha x86_64-unknown-linux-gnu)/" \
    "$(dirname "$0")/zonectl.rb"
