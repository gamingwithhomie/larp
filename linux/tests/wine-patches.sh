#!/usr/bin/env bash
# Tests which Wine patches linux/wine/build-wine.sh applies (--print-patches): the
# series by default, series.optional's only when LARP_WINE_OPTIONAL_PATCHES names
# them. Nothing is cloned or built.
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
patches() {  # patches [NAME=value...] -- [variant]: the list, one line, or "refused"
  local -a vars=()
  while [[ $# -gt 0 && "$1" != -- ]]; do vars+=("$1"); shift; done
  shift
  local out
  out="$(env -i HOME="$WORK" PATH="$PATH" LARP_LINUX_CONFIG=/dev/null LARP_HOME="$WORK/home" "${vars[@]}" \
    "$REPO_ROOT/linux/wine/build-wine.sh" --print-patches "$@" 2>/dev/null)" || { echo refused; return; }
  [[ -z "$out" ]] || paste -sd ' ' <<< "$out"
}

check 'default: the series only' 'wineboot-winedbg-quiet.patch ntdll-cheaper-yield.patch' "$(patches --)"
check 'vanilla: none' '' "$(patches -- vanilla)"
check 'the optional patch named' 'wineboot-winedbg-quiet.patch ntdll-cheaper-yield.patch ntdll-virtual-locks.patch' \
  "$(patches LARP_WINE_OPTIONAL_PATCHES=ntdll-virtual-locks.patch --)"
check 'all' 'wineboot-winedbg-quiet.patch ntdll-cheaper-yield.patch ntdll-virtual-locks.patch' \
  "$(patches LARP_WINE_OPTIONAL_PATCHES=all --)"
check 'vanilla ignores optional patches' '' "$(patches LARP_WINE_OPTIONAL_PATCHES=all -- vanilla)"
check 'a patch series.optional does not list is refused' refused \
  "$(patches LARP_WINE_OPTIONAL_PATCHES=no-such.patch --)"

if [[ "$FAILS" -ne 0 ]]; then
  printf '%d failed\n' "$FAILS"
  exit 1
fi
printf 'all passed\n'
