#!/usr/bin/env bash
# Builds WineHQ's wine-11.23 release, 64-bit only, with the patches of
# linux/wine/<tag>/series, and installs it in a Proton-like layout (files/bin/wine,
# files/lib/wine/...). linux/run.sh and linux/setup.sh run it with LARP_WINE=<that folder>
# (docs/linux.md, "A patched Wine instead of Proton"):
#
#   linux/wine/build-wine.sh [--print-patches] [larp | vanilla]
#   linux/wine/build-vkd3d-proton.sh <folder>
#   linux/wine/fetch-dxgi-nvapi.sh <folder>
#
# larp:    the release with the patches of $TAG/series, in that order (the default), then those of
#          $TAG/series.optional that LARP_WINE_OPTIONAL_PATCHES names (patch file names, or "all").
# vanilla: the release as WineHQ tagged it: the control for any measurement.
# Both come from one source tree and one build tree under $LARP_LINUX_CACHE/wine-build/$TAG. Each run first resets
# the source to the tag and then applies the selected variant's patches. Switching variants therefore rebuilds only
# the files the patches touch: the two installations differ only in the patches.
# The installation goes in $LARP_WINE_BUILDS/$TAG-<variant> (default: $LARP_LINUX_DATA/wine-builds). When Wine is
# installed again, the VKD3D-Proton, DXVK dxgi and dxvk-nvapi DLLs placed there by the two scripts above are kept.
#
# Needs what Fedora's wine package is built with (dnf builddep wine): MinGW-w64 for the Windows side, and X11, Vulkan,
# PulseAudio, SDL2 and udev, which configure is told to require. docs/linux.md shows how to build in a toolbox.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=/dev/null
source "$SCRIPT_DIR/../common.sh"
larp_load_dirs

PRINT_PATCHES=0
if [[ "${1:-}" == --print-patches ]]; then
  # The patches a build would apply, in order, and nothing built: linux/tests/wine-patches.sh.
  PRINT_PATCHES=1
  shift
fi
VARIANT="${1:-larp}"
case "$VARIANT" in
  larp|vanilla) ;;
  -h|--help) sed -n '2,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
  *) printf 'usage: %s [larp | vanilla]\n' "$0" >&2; exit 2 ;;
esac
TAG="${TAG:-wine-11.23}"
URL="https://gitlab.winehq.org/wine/wine.git"
WORK="${LARP_WINE_WORK:-$LARP_LINUX_CACHE/wine-build}/$TAG"
SRC="$WORK/src"
BUILD="$WORK/build"
BUILDS="${LARP_WINE_BUILDS:-$LARP_LINUX_DATA/wine-builds}"
OUT="${OUT:-$BUILDS/$TAG-$VARIANT}"
SERIES="$SCRIPT_DIR/$TAG/series"
OPTIONAL_SERIES="$SCRIPT_DIR/$TAG/series.optional"

[[ "$PRINT_PATCHES" -eq 1 ]] || command -v x86_64-w64-mingw32-gcc >/dev/null || {
  printf 'error: no MinGW-w64 compiler (x86_64-w64-mingw32-gcc): dnf builddep wine, or see docs/linux.md\n' >&2
  exit 1
}

# The installation goes in a folder of its own: never into the work tree or the repository, and never over a folder
# this script did not make (that one holds BUILD.txt).
OUT="$(realpath -m -- "$OUT")"
for inside in "$(realpath -m -- "$WORK")" "$(larp_repo_root)"; do
  case "${OUT%/}/" in
    "${inside%/}/"*) printf 'error: OUT (%s) is inside %s; choose another folder\n' "$OUT" "$inside" >&2; exit 1 ;;
  esac
done
if [[ -e "$OUT" && ! -f "$OUT/BUILD.txt" ]]; then
  printf 'error: %s exists and was not made by this script (no BUILD.txt)\n' "$OUT" >&2
  exit 1
fi

# The variant's patches, all checked before any is applied.
patches=()
if [[ "$VARIANT" == larp ]]; then
  [[ -f "$SERIES" ]] || { printf 'error: no %s: no patches for %s\n' "$SERIES" "$TAG" >&2; exit 1; }
  while read -r name; do
    case "$name" in ''|'#'*) continue ;; esac
    [[ -f "$SCRIPT_DIR/$TAG/$name" ]] || { printf 'error: %s names %s, which is missing\n' "$SERIES" "$name" >&2; exit 1; }
    patches+=("$SCRIPT_DIR/$TAG/$name")
  done < "$SERIES"
  [[ "${#patches[@]}" -gt 0 ]] || { printf 'error: %s names no patch\n' "$SERIES" >&2; exit 1; }
  # The optional patches asked for, each one of series.optional's, in that file's order.
  optional_names="${LARP_WINE_OPTIONAL_PATCHES:-}"
  read -r -a wanted <<< "${optional_names//,/ }"
  if [[ "${#wanted[@]}" -gt 0 ]]; then
    [[ -f "$OPTIONAL_SERIES" ]] || { printf 'error: no %s: no optional patches for %s\n' "$OPTIONAL_SERIES" "$TAG" >&2; exit 1; }
    optional=()
    while read -r name; do
      case "$name" in ''|'#'*) continue ;; esac
      optional+=("$name")
    done < "$OPTIONAL_SERIES"
    for name in "${wanted[@]}"; do
      [[ "$name" == all ]] && continue
      case " ${optional[*]} " in
        *" $name "*) ;;
        *) printf 'error: LARP_WINE_OPTIONAL_PATCHES names %s, which %s does not list\n' "$name" "$OPTIONAL_SERIES" >&2; exit 1 ;;
      esac
    done
    for name in "${optional[@]}"; do
      case " ${wanted[*]} " in
        *" all "*|*" $name "*)
          [[ -f "$SCRIPT_DIR/$TAG/$name" ]] || { printf 'error: %s names %s, which is missing\n' "$OPTIONAL_SERIES" "$name" >&2; exit 1; }
          patches+=("$SCRIPT_DIR/$TAG/$name")
          ;;
      esac
    done
  fi
fi

if [[ "$PRINT_PATCHES" -eq 1 ]]; then
  for p in "${patches[@]}"; do printf '%s\n' "$(basename "$p")"; done
  exit 0
fi

# The source: the tag, shallow, kept between runs.
mkdir -p "$WORK"
if [[ ! -d "$SRC/.git" ]]; then
  git clone --quiet --depth 1 --branch "$TAG" "$URL" "$SRC"
fi
[[ "$(git -C "$SRC" describe --tags --exact-match 2>/dev/null)" == "$TAG" ]] || {
  printf 'error: %s is not at %s; remove it to clone again\n' "$SRC" "$TAG" >&2
  exit 1
}
# Reset to the exact tag. git rewrites only the files that differ, so make rebuilds only the files the previous
# variant's patches touched.
git -C "$SRC" reset --quiet --hard
git -C "$SRC" clean --quiet -fd
for p in "${patches[@]}"; do
  git -C "$SRC" apply --check "$p" || { printf 'error: %s does not apply to %s\n' "$(basename "$p")" "$TAG" >&2; exit 1; }
  git -C "$SRC" apply "$p"
  printf 'applied %s\n' "$(basename "$p")"
done

# Configure runs again only when its options change. The prefix is /files, installed under DESTDIR=$OUT. Wine finds
# its libraries relative to its loader, so <OUT>/files/bin/wine runs from any location, as a Proton's does. --libdir
# keeps lib (Fedora's config.site would make it lib64). WINE_TESTS=1 also builds Wine's own tests.
config=(--enable-archs=x86_64 --prefix=/files --libdir=/files/lib --with-x --with-vulkan --with-pulse --with-sdl
        --with-udev)
[[ "${WINE_TESTS:-0}" == 1 ]] || config+=(--disable-tests)
mkdir -p "$BUILD"
if [[ ! -f "$BUILD/Makefile" || "$(cat "$BUILD/larp-configure" 2>/dev/null)" != "${config[*]}" ]]; then
  (cd "$BUILD" && "$SRC/configure" "${config[@]}" > "$WORK/configure.log" 2>&1) || {
    tail -n 20 "$WORK/configure.log"
    printf 'error: configure failed: %s\n' "$WORK/configure.log" >&2
    rm -f "$BUILD/Makefile"
    exit 1
  }
  printf '%s\n' "${config[*]}" > "$BUILD/larp-configure"
fi
printf 'building %s (%s) in %s...\n' "$TAG" "$VARIANT" "$BUILD"
make -C "$BUILD" -j"$(nproc)" > "$WORK/make-$VARIANT.log" 2>&1 || {
  tail -n 30 "$WORK/make-$VARIANT.log"
  printf 'error: make failed: %s\n' "$WORK/make-$VARIANT.log" >&2
  exit 1
}
make -C "$BUILD" install DESTDIR="$OUT" > "$WORK/install-$VARIANT.log" 2>&1 || {
  tail -n 20 "$WORK/install-$VARIANT.log"
  printf 'error: make install failed: %s\n' "$WORK/install-$VARIANT.log" >&2
  exit 1
}

{
  printf '%s (%s), WineHQ commit %s\n' "$TAG" "$VARIANT" "$(git -C "$SRC" rev-parse HEAD)"
  printf 'built %s on %s by linux/wine/build-wine.sh\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$(uname -r)"
  printf 'gcc: %s, mingw: %s\n' "$(gcc -dumpfullversion)" "$(x86_64-w64-mingw32-gcc -dumpfullversion)"
  for p in "${patches[@]}"; do printf 'patch: %s %s\n' "$(basename "$p")" "$(sha256sum "$p" | cut -d' ' -f1)"; done
} > "$OUT/BUILD.txt"
printf 'done: %s (%s)\n' "$OUT" "$("$OUT/files/bin/wine" --version)"
printf 'next: %s/build-vkd3d-proton.sh %s && %s/fetch-dxgi-nvapi.sh %s\n' "$SCRIPT_DIR" "$OUT" "$SCRIPT_DIR" "$OUT"
