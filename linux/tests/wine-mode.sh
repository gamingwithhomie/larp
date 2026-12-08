#!/usr/bin/env bash
# Tests linux/run.sh's LARP_WINE mode (docs/linux.md, "A patched Wine instead of
# Proton") on a fake Wine tree: no Steam, Wine or GPU needed.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd -P)"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
FAILS=0

check() {  # check <name> <expected> <actual>
  if [[ "$2" == "$3" ]]; then
    printf 'ok   %s\n' "$1"
  else
    printf 'FAIL %s: expected "%s", got "%s"\n' "$1" "$2" "$3"
    FAILS=$((FAILS + 1))
  fi
}

# run.sh --print-env on a fake game, larp.exe and Wine of build-wine.sh.
mkdir -p "$WORK/game" "$WORK/repo/linux" "$WORK/repo/target/x86_64-pc-windows-msvc/release"
: > "$WORK/game/game_scarlett_master.exe"
: > "$WORK/repo/target/x86_64-pc-windows-msvc/release/larp.exe"
cp "$REPO_ROOT"/linux/*.sh "$WORK/repo/linux/"

wine_dir="$WORK/wine-11.23-larp"
mkdir -p "$wine_dir/files/bin" "$wine_dir/files/lib/wine/vkd3d-proton/x86_64-windows"
printf '#!/bin/sh\nexit 0\n' > "$wine_dir/files/bin/wine"
chmod +x "$wine_dir/files/bin/wine"
: > "$wine_dir/files/lib/wine/vkd3d-proton/x86_64-windows/d3d12.dll"
: > "$wine_dir/files/lib/wine/vkd3d-proton/x86_64-windows/d3d12core.dll"

print_env() {  # print_env <gpu> [NAME=value...]: the --print-env lines
  local gpu="$1"
  shift
  env -u PROTONPATH -u WINEPREFIX LARP_LINUX_CONFIG=/dev/null LARP_HOME="$WORK/home" LARP_PRELOAD_THREADS=8 \
    LARP_NO_NIX_AUTO=1 "$@" "$WORK/repo/linux/run.sh" --print-env --gpu "$gpu" "$WORK/game" 2>/dev/null
}
field() {  # field <name>: the value of one --print-env line, read from stdin
  sed -n "s/^$1: *//p"
}

out="$(print_env nvidia LARP_WINE="$wine_dir")"
check 'LARP_WINE: Wine' "$wine_dir" "$(field LARP_WINE <<< "$out")"
check 'LARP_WINE: a prefix of its own' "$WORK/home/prefix-wine-11.23-larp" "$(field WINEPREFIX <<< "$out")"
check 'LARP_WINE: no Proton needed' '' "$(field PROTONPATH <<< "$out")"
rm "$wine_dir/files/lib/wine/vkd3d-proton/x86_64-windows/d3d12.dll"
check 'LARP_WINE without VKD3D-Proton refused' refused \
  "$(print_env nvidia LARP_WINE="$wine_dir" >/dev/null && echo ran || echo refused)"
rm "$wine_dir/files/bin/wine"
check 'LARP_WINE without files/bin/wine refused' refused \
  "$(print_env nvidia LARP_WINE="$wine_dir" >/dev/null && echo ran || echo refused)"

if [[ "$FAILS" -ne 0 ]]; then
  printf '%d failed\n' "$FAILS"
  exit 1
fi
printf 'all passed\n'
