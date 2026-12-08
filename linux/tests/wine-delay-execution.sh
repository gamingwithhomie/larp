#!/usr/bin/env bash
# Tests what NtDelayExecution returns under a Wine built by linux/wine/build-wine.sh, with and without
# ntdll-cheaper-yield.patch (BUILD.txt says which), pinned to one CPU:
#
#   linux/tests/wine-delay-execution.sh <wine folder>...
#
# The patch changes one case: a non-alertable zero-timeout delay (Sleep(0)) answers STATUS_SUCCESS, where WineHQ's
# Wine answers STATUS_NO_YIELD_PERFORMED when no other thread ran. Every other case (alertable zero-timeout, non-zero
# timeouts, queued APCs, a runnable peer thread) must answer the same with or without it.
# Needs a MinGW-w64 compiler: MINGW_CC (default x86_64-w64-mingw32-gcc; words, so e.g.
# MINGW_CC="toolbox run --container larp-wine-build x86_64-w64-mingw32-gcc"), and taskset. Builds a throwaway prefix.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd -P)"
[[ $# -gt 0 ]] || { sed -n '2,12p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//' >&2; exit 2; }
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
count() {  # count <case> <status hex> <<< output: how many calls of that case answered that status
  local n
  n="$(sed -n "s/^$1 .*\\b$2=\\([0-9]*\\).*/\\1/p")"
  printf '%s' "${n:-0}"
}

read -r -a cc <<< "${MINGW_CC:-x86_64-w64-mingw32-gcc}"
command -v taskset >/dev/null || { printf 'error: taskset is needed\n' >&2; exit 1; }
"${cc[@]}" -O1 -Wall -o "$WORK/delay-execution.exe" "$REPO_ROOT/linux/wine/tests/delay-execution.c" || {
  printf 'error: could not build the test program with %s (set MINGW_CC)\n' "${cc[*]}" >&2
  exit 1
}
CPU="$(( $(nproc) - 1 ))"

for folder in "$@"; do
  wine="$folder/files/bin/wine"
  [[ -x "$wine" && -f "$folder/BUILD.txt" ]] || { printf 'error: %s is no build-wine.sh folder\n' "$folder" >&2; exit 1; }
  if grep -q '^patch: ntdll-cheaper-yield.patch ' "$folder/BUILD.txt"; then patched=1; else patched=0; fi
  name="$(head -n 1 "$folder/BUILD.txt")"
  printf -- '--- %s, ntdll-cheaper-yield %s\n' "$name" "$([[ $patched -eq 1 ]] && echo applied || echo not applied)"
  prefix="$WORK/prefix-$(basename "$folder")"
  out="$(WINEPREFIX="$prefix" WINEDEBUG=-all WINEDLLOVERRIDES='mscoree,mshtml=' \
    taskset -c "$CPU" "$wine" "$WORK/delay-execution.exe" 2>/dev/null | tr -d '\r')" || true
  WINEPREFIX="$prefix" "$folder/files/bin/wineserver" -k 2>/dev/null || true
  printf '%s\n' "$out" | sed 's/^/     /'

  # The case the patch changes.
  if [[ $patched -eq 1 ]]; then
    check 'zero, non-alertable, alone: always STATUS_SUCCESS' 2000 "$(count zero_nonalertable_alone 0 <<< "$out")"
    check 'zero, non-alertable, runnable peer: always STATUS_SUCCESS' 2000 \
      "$(count zero_nonalertable_peer 0 <<< "$out")"
    check 'zero, non-alertable, APC queued: STATUS_SUCCESS' 200 "$(count zero_nonalertable_apc 0 <<< "$out")"
  else
    # NtYieldExecution's answer: whether another thread ran, so most calls, not all (anything else on that CPU).
    no_yield="$(count zero_nonalertable_alone 40000024 <<< "$out")"
    check 'zero, non-alertable, alone: mostly STATUS_NO_YIELD_PERFORMED' yes "$([[ $no_yield -gt 1000 ]] && echo yes || echo "no ($no_yield of 2000)")"
    yielded="$(count zero_nonalertable_peer 0 <<< "$out")"
    check 'zero, non-alertable, runnable peer: mostly STATUS_SUCCESS' yes "$([[ $yielded -gt 1000 ]] && echo yes || echo "no ($yielded of 2000)")"
  fi
  check 'zero, non-alertable, APC queued: the APC not run' apcs_run=0 \
    "$(grep -o 'apcs_run=[0-9]*' <<< "$(grep '^zero_nonalertable_apc ' <<< "$out")")"

  # The cases it must leave alone: alertable zero-timeout, and non-zero timeouts.
  check 'zero, alertable, alone' 'zero_alertable_alone 0=200' "$(grep '^zero_alertable_alone ' <<< "$out")"
  check 'zero, alertable, runnable peer' 'zero_alertable_peer 0=200' "$(grep '^zero_alertable_peer ' <<< "$out")"
  check 'zero, alertable, APC queued: STATUS_USER_APC' 'zero_alertable_apc c0=200 apcs_run=200' \
    "$(grep '^zero_alertable_apc ' <<< "$out")"
  check '1 ms, non-alertable' 'timeout_nonalertable 0=20' "$(grep '^timeout_nonalertable ' <<< "$out")"
  check '1 ms, alertable' 'timeout_alertable 0=20' "$(grep '^timeout_alertable ' <<< "$out")"
  check '1 ms, alertable, APC queued: STATUS_USER_APC' 'timeout_alertable_apc c0=20 apcs_run=20' \
    "$(grep '^timeout_alertable_apc ' <<< "$out")"
done

if [[ "$FAILS" -ne 0 ]]; then
  printf '%d failed\n' "$FAILS"
  exit 1
fi
printf 'all passed\n'
