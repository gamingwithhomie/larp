#!/usr/bin/env bash
# Tests of the Windows 11 setting for larp.exe in linux/common.sh
# (larp_prefix_has_win11, larp_prefix_set_win11) on fake prefixes in a
# temporary folder, with a stand-in umu-run: no Wine, Proton or GPU needed.
#
# Run: linux/tests/win11-appdefaults.sh   (exit status 0 when every case passes)
set -euo pipefail

TESTS_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
COMMON="$TESTS_DIR/../common.sh"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

failures=0
passes=0

check() {
  local name="$1" got="$2" want="$3"
  if [[ "$got" == "$want" ]]; then
    passes=$((passes + 1))
    printf 'ok   %s\n' "$name"
  else
    failures=$((failures + 1))
    printf 'FAIL %s\n     got:  %s\n     want: %s\n' "$name" "$got" "$want"
  fi
}

# shellcheck source=../common.sh
source "$COMMON"

# Sections as Wine's user.reg writes them: two backslashes between key names.
# (Single quotes keep each pair of backslashes as two characters.)
SECTION_WIN11='[Software\\Wine\\AppDefaults\\larp.exe] 1796681697
#time=1dd8698648f84c0
"Version"="win11"'
SECTION_WIN10='[Software\\Wine\\AppDefaults\\larp.exe] 1796681697
#time=1dd8698648f84c0
"Version"="win10"'
SECTION_OTHER_EXE='[Software\\Wine\\AppDefaults\\other.exe] 1796681697
#time=1dd8698648f84c0
"Version"="win11"'
SECTION_UPPER='[Software\\Wine\\AppDefaults\\LARP.EXE] 1796681697
#time=1dd8698648f84c0
"Version"="win11"'
SECTION_EMPTY_THEN_WIN11='[Software\\Wine\\AppDefaults\\larp.exe] 1796681697
#time=1dd8698648f84c0
"DllOverrides"="native"

[Software\\Wine\\AppDefaults\\other.exe] 1796681698
#time=1dd8698648f84c1
"Version"="win11"'

# A fake prefix at $1: pfx/user.reg holds Wine's header, an unrelated section
# and the lines of $2 (none when $2 is empty).
fake_prefix() {
  local dir="$1" body="${2:-}"
  mkdir -p "$dir/pfx"
  {
    printf 'WINE REGISTRY Version 2\n'
    printf ';; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n#arch=win64\n\n'
    printf '[Software\\\\Wine\\\\Drivers] 1796500000\n#time=1dd85f5c1a2b3c4\n"Audio"="pulse"\n\n'
    if [[ -n "$body" ]]; then printf '%s\n\n' "$body"; fi
  } >"$dir/pfx/user.reg"
}

has() {
  if larp_prefix_has_win11 "$1" "$2"; then echo yes; else echo no; fi
}

# --- larp_prefix_has_win11 ---------------------------------------------------

fake_prefix "$TMP/win11" "$SECTION_WIN11"
check "fixture: the key is spelled with two backslashes, as in Wine's user.reg" \
  "$(grep -c '^\[Software\\\\Wine\\\\AppDefaults\\\\larp\.exe\] ' "$TMP/win11/pfx/user.reg")" "1"
check "larp.exe set to win11: found" "$(has "$TMP/win11" larp.exe)" yes
fake_prefix "$TMP/none"
check "no AppDefaults section: not found" "$(has "$TMP/none" larp.exe)" no
fake_prefix "$TMP/win10" "$SECTION_WIN10"
check "larp.exe set to win10: not found" "$(has "$TMP/win10" larp.exe)" no
fake_prefix "$TMP/other" "$SECTION_OTHER_EXE"
check "only another program set to win11: not found" "$(has "$TMP/other" larp.exe)" no
fake_prefix "$TMP/upper" "$SECTION_UPPER"
check "key written in capitals (LARP.EXE): found" "$(has "$TMP/upper" larp.exe)" yes
fake_prefix "$TMP/next" "$SECTION_EMPTY_THEN_WIN11"
check "win11 only in the next section: not found" "$(has "$TMP/next" larp.exe)" no
check "no prefix at all: not found" "$(has "$TMP/missing" larp.exe)" no

# --- larp_prefix_set_win11: umu-run once per prefix --------------------------

# A stand-in umu-run: it records its arguments and, for `reg add`, appends the
# section to the prefix's user.reg the way Wine writes it.
mkdir -p "$TMP/bin"
cat >"$TMP/bin/umu-run" <<'EOF'
#!/usr/bin/env bash
printf '%s\n' "$*" >>"$UMU_CALLS"
if [[ "${1:-} ${2:-}" == "reg add" ]]; then
  key="$(printf '%s' "${3#HKCU\\}" | sed 's/\\/\\\\/g')"
  printf '[%s] 1796690000\n#time=1dd86b000000000\n"Version"="win11"\n\n' "$key" >>"$WINEPREFIX/pfx/user.reg"
fi
EOF
chmod +x "$TMP/bin/umu-run"
PATH="$TMP/bin:$PATH"
export UMU_CALLS="$TMP/umu-calls"

calls() {
  if [[ -f "$UMU_CALLS" ]]; then wc -l <"$UMU_CALLS" | tr -d ' '; else echo 0; fi
}

fake_prefix "$TMP/fresh"
larp_prefix_set_win11 "$TMP/fresh" larp.exe 2>/dev/null
check "fresh prefix: umu-run called once" "$(calls)" 1
check "fresh prefix: the reg add asked for" "$(head -n 1 "$UMU_CALLS")" \
  'reg add HKCU\Software\Wine\AppDefaults\larp.exe /v Version /t REG_SZ /d win11 /f'
check "fresh prefix: then found" "$(has "$TMP/fresh" larp.exe)" yes
larp_prefix_set_win11 "$TMP/fresh" larp.exe 2>/dev/null
check "next launch on the same prefix: umu-run not called again" "$(calls)" 1

rm -f "$UMU_CALLS"
larp_prefix_set_win11 "$TMP/win11" larp.exe 2>/dev/null
check "prefix already set to win11: umu-run never called" "$(calls)" 0

printf '\n%d passed, %d failed\n' "$passes" "$failures"
[[ "$failures" -eq 0 ]]
