#!/usr/bin/env bash
# Installs pinned developer binaries into ./.tools/bin (repo-local, gitignored).
# Nothing is installed machine-wide. Re-running is a no-op once versions match.
set -euo pipefail

CARGO_BINSTALL_VERSION="1.30.0"
GITLEAKS_VERSION="8.30.1"
BLOOD_VERSION="0.0.23" # The same as in blood/workspace.blood.
CARGO_TOOLS=(
  "cargo-nextest@0.9.154"
  "cargo-deny@0.22.3"
  "cargo-audit@0.23.0"
  "cargo-machete@0.10.1"
  "cargo-llvm-cov@0.9.4"
  "cargo-insta@1.49.0"
  "just@1.58.0"
)

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tools_root="$repo_root/.tools"
tools_bin="$tools_root/bin"
stamp_dir="$tools_root/stamps"
mkdir -p "$tools_bin" "$stamp_dir"
export PATH="$tools_bin:$PATH"

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    binstall_target="aarch64-apple-darwin.zip"
    binstall_sha="8314c340c0fa8c14e86cc3f7201dbb06b6be9a6a734a40b1dbf0e2f8260594c4"
    gitleaks_platform="darwin_arm64"
    gitleaks_sha="b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5"
    blood_platform="macos-arm64"
    blood_sha="f211878a859e2c230a952092a10b07979783afc18d68ab321f4ea927c3e34355"
    ;;
  Darwin-x86_64)
    binstall_target="x86_64-apple-darwin.zip"
    binstall_sha="c3308a126b28d782b7ce40f395615d6091a56e94b982286939764bcf2737d709"
    gitleaks_platform="darwin_x64"
    gitleaks_sha="dfe101a4db2255fc85120ac7f3d25e4342c3c20cf749f2c20a18081af1952709"
    blood_platform="" # Blood has no release for Intel Macs.
    ;;
  Linux-x86_64)
    binstall_target="x86_64-unknown-linux-musl.tgz"
    binstall_sha="228d7123924318c2c1d86dbdac773660d8234e2c3de72f3f364de470b1f79467"
    gitleaks_platform="linux_x64"
    gitleaks_sha="551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb"
    blood_platform="linux-x86_64"
    blood_sha="22bc7b4896607dfc0d69dab91db54416b94367b81646e77d12054f682866ec9a"
    ;;
  Linux-aarch64 | Linux-arm64)
    binstall_target="aarch64-unknown-linux-musl.tgz"
    binstall_sha="a6ecf6ba095275c13bf859566a541e820c699346250c57ea8d17b222050aaef7"
    gitleaks_platform="linux_arm64"
    gitleaks_sha="e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080"
    blood_platform="linux-arm64"
    blood_sha="d91624e00ac7560d213b17b6e0e44bd147710971a15a4fbd6985bf6efb506d7e"
    ;;
  *)
    echo "bootstrap-tools: unsupported platform $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

verify_sha256() {
  local file="$1" expected="$2" actual
  if command -v sha256sum >/dev/null; then
    actual="$(sha256sum "$file" | cut -d' ' -f1)"
  else
    actual="$(shasum -a 256 "$file" | cut -d' ' -f1)"
  fi
  if [[ "$actual" != "$expected" ]]; then
    echo "bootstrap-tools: checksum mismatch for $file" >&2
    exit 1
  fi
}

download_dir="$tools_root/downloads"
mkdir -p "$download_dir"

install_once() {
  local name="$1" version="$2"
  [[ -f "$stamp_dir/$name-$version" ]]
}

if ! install_once cargo-binstall "$CARGO_BINSTALL_VERSION"; then
  echo "bootstrap-tools: installing cargo-binstall $CARGO_BINSTALL_VERSION"
  archive="$download_dir/cargo-binstall-$binstall_target"
  curl -fsSL --proto '=https' -o "$archive" \
    "https://github.com/cargo-bins/cargo-binstall/releases/download/v$CARGO_BINSTALL_VERSION/cargo-binstall-$binstall_target"
  verify_sha256 "$archive" "$binstall_sha"
  case "$archive" in
    *.zip) unzip -oq "$archive" -d "$tools_bin" ;;
    *.tgz) tar -xzf "$archive" -C "$tools_bin" ;;
  esac
  touch "$stamp_dir/cargo-binstall-$CARGO_BINSTALL_VERSION"
fi

if ! install_once gitleaks "$GITLEAKS_VERSION"; then
  echo "bootstrap-tools: installing gitleaks $GITLEAKS_VERSION"
  archive="$download_dir/gitleaks.tar.gz"
  curl -fsSL --proto '=https' -o "$archive" \
    "https://github.com/gitleaks/gitleaks/releases/download/v$GITLEAKS_VERSION/gitleaks_${GITLEAKS_VERSION}_${gitleaks_platform}.tar.gz"
  verify_sha256 "$archive" "$gitleaks_sha"
  tar -xzf "$archive" -C "$tools_bin" gitleaks
  touch "$stamp_dir/gitleaks-$GITLEAKS_VERSION"
fi

if [[ -z "$blood_platform" ]]; then
  echo "bootstrap-tools: Blood has no release for this computer, so blood/ can't be built here" >&2
elif ! install_once blood "$BLOOD_VERSION"; then
  echo "bootstrap-tools: installing blood $BLOOD_VERSION"
  archive="$download_dir/blood-$BLOOD_VERSION-$blood_platform.tar.gz"
  curl -fsSL --proto '=https' -o "$archive" \
    "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/blood-$BLOOD_VERSION-$blood_platform.tar.gz"
  verify_sha256 "$archive" "$blood_sha"
  mkdir -p "$tools_root/blood-$BLOOD_VERSION"
  tar -xzf "$archive" -C "$tools_root/blood-$BLOOD_VERSION"
  ln -sfn "../blood-$BLOOD_VERSION/blood" "$tools_bin/blood"
  touch "$stamp_dir/blood-$BLOOD_VERSION"
fi

missing_cargo_tools=()
for tool in "${CARGO_TOOLS[@]}"; do
  install_once "${tool%@*}" "${tool#*@}" || missing_cargo_tools+=("$tool")
done
if ((${#missing_cargo_tools[@]} > 0)); then
  echo "bootstrap-tools: installing ${missing_cargo_tools[*]}"
  "$tools_bin/cargo-binstall" --root "$tools_root" --no-confirm --locked --disable-telemetry \
    "${missing_cargo_tools[@]}"
  for tool in "${missing_cargo_tools[@]}"; do
    touch "$stamp_dir/${tool%@*}-${tool#*@}"
  done
fi

echo "bootstrap-tools: tools ready in $tools_bin"
