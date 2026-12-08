#!/usr/bin/env bash
# Puts DXVK's dxgi.dll and dxvk-nvapi into a Wine made by build-wine.sh, for DLSS under that Wine:
#
#   linux/wine/fetch-dxgi-nvapi.sh <the folder build-wine.sh installed Wine into>
#
# larp needs neither DXVK's Direct3D 9/10/11 nor its dxgi to draw: VKD3D-Proton does Direct3D 12 and Wine's own dxgi
# presents. DLSS is the exception. NVIDIA's NGX reaches the card through dxvk-nvapi (MIT), which asks DXVK's dxgi
# (zlib) for the adapter's Vulkan handles and does not start under Wine's dxgi (dxvk-nvapi's README, "Wine /
# Wine-Staging"). So only dxgi.dll is taken from DXVK, and only the 64-bit nvapi64.dll and nvofapi64.dll from
# dxvk-nvapi. Both come from the pinned releases below, and each archive is checked against its SHA-256 before
# anything is written. They go where a Proton keeps them (files/lib/wine/{dxvk,nvapi}/x86_64-windows), with each
# project's license and a SOURCE.txt; linux/run.sh copies them from there into its prefix.
set -euo pipefail

[[ $# -eq 1 && "$1" != -h && "$1" != --help ]] || {
  printf 'usage: %s <the folder build-wine.sh installed Wine into>\n' "$0" >&2
  exit 2
}
OUT="$(realpath -e -- "$1")"
WINE_LIB="$OUT/files/lib/wine"
[[ -d "$WINE_LIB" ]] || { printf 'error: %s has no files/lib/wine\n' "$OUT" >&2; exit 1; }
for tool in curl tar sha256sum; do
  command -v "$tool" >/dev/null || { printf 'error: %s is required\n' "$tool" >&2; exit 1; }
done

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

fetch() {  # fetch <url> <sha256> <file>: downloaded and checked, or the run stops
  curl -fsSL "$1" -o "$3"
  printf '%s  %s\n' "$2" "$3" | sha256sum -c --quiet - || { printf 'error: %s: wrong SHA-256; not used\n' "$1" >&2; exit 1; }
}

# install_package <name> <version> <archive url> <sha256> <license url> <sha256> <license name> <folder>
#                 <member=file>...
install_package() {
  local name="$1" version="$2" url="$3" sum="$4" license_url="$5" license_sum="$6" license_name="$7" folder="$8"
  shift 8
  local dir="$WINE_LIB/$folder" member file files=""
  fetch "$url" "$sum" "$TMP/$folder.tar.gz"
  fetch "$license_url" "$license_sum" "$TMP/$folder.LICENSE"
  mkdir -p "$TMP/$folder" "$dir/x86_64-windows"
  for pair in "$@"; do
    member="${pair%%=*}"
    file="${pair#*=}"
    tar -xzf "$TMP/$folder.tar.gz" -C "$TMP/$folder" "$member"
    # Written beside and renamed, so a stopped run never leaves half a DLL where run.sh copies from.
    cp "$TMP/$folder/$member" "$dir/x86_64-windows/$file.part"
    mv "$dir/x86_64-windows/$file.part" "$dir/x86_64-windows/$file"
    printf '%s\n' "$dir/x86_64-windows/$file"
    files="$files${files:+, }$file"
  done
  cp "$TMP/$folder.LICENSE" "$dir/LICENSE"
  printf '%s %s: %s, unmodified, from\n%s\n(SHA-256 %s).\nLicensed under %s (LICENSE).\n' \
    "$name" "$version" "$files" "$url" "$sum" "$license_name" > "$dir/SOURCE.txt"
}

install_package DXVK 3.2 \
  https://github.com/doitsujin/dxvk/releases/download/v3.2/dxvk-3.2.tar.gz \
  17449ed21602377971289eb2984750699825ac1bac3bbfa2426b2bba0f355692 \
  https://raw.githubusercontent.com/doitsujin/dxvk/v3.2/LICENSE \
  a5cb1a6ded7d2d7e92d550ba28edd21be2d1d4044662b399887351023e30ce64 \
  'the zlib/libpng license' dxvk \
  dxvk-3.2/x64/dxgi.dll=dxgi.dll
install_package dxvk-nvapi 0.9.3 \
  https://github.com/jp7677/dxvk-nvapi/releases/download/v0.9.3/dxvk-nvapi-v0.9.3.tar.gz \
  284033c38e463ba31d40466d650d0c411df6f64bbf8ed3d19c9ca0cadf31dfd3 \
  https://raw.githubusercontent.com/jp7677/dxvk-nvapi/v0.9.3/LICENSE \
  0f2092e013b5d234835ad2ac04e382fe67eca8810424ba157d527280e062f02c \
  'the MIT license' nvapi \
  ./x64/nvapi64.dll=nvapi64.dll ./x64/nvofapi64.dll=nvofapi64.dll
