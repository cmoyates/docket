#!/usr/bin/env bash
# Copies the C sources of tree-sitter, its grammars and SQLite from the Cargo registry into the Blood
# packages that link them, at the versions that Cargo.lock pins. They are over 30 MB, so they aren't
# committed.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"
cargo fetch --locked --quiet
metadata="$(cargo metadata --locked --offline --format-version 1)"

copy() {
  local package="$1" crate="$2" manifest
  manifest="$(bun -e 'const { packages } = await Bun.stdin.json(); console.log(packages.find((entry) => entry.name === process.argv[1]).manifest_path)' "$crate" <<<"$metadata")"
  mkdir -p "$root/blood/$package/vendor/$crate"
  cp -R "$(dirname "$manifest")/." "$root/blood/$package/vendor/$crate/"
}

copy semantic tree-sitter
copy semantic tree-sitter-rust
copy semantic tree-sitter-typescript
copy store libsqlite3-sys
echo "Copied the C sources into blood/semantic/vendor and blood/store/vendor"
