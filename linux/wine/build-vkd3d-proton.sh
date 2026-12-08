#!/usr/bin/env bash
# Builds VKD3D-Proton (Direct3D 12 on Vulkan, LGPL-2.1-or-later) at a pinned commit and installs its 64-bit
# d3d12.dll and d3d12core.dll into a Wine made by build-wine.sh, where a Proton keeps them
# (files/lib/wine/vkd3d-proton/x86_64-windows). linux/run.sh copies them from there into its prefix:
#
#   linux/wine/build-vkd3d-proton.sh <the folder build-wine.sh installed Wine into>
#
# The pinned commit, 55efc53 (2026-12-02, contained in the 3.2 release), is the first that saves the compiled pipeline
# in the application's pipeline library (docs/linux.md, "Pipelines kept between launches"), and the one run and
# measured on an RTX 3060 Ti. The 3.1 release also ships a dxil-spirv whose old structurizer emits SPIR-V that NVIDIA's
# driver crashes on for some of the title's compute shaders. VKD3D_PROTON_COMMIT selects another commit. The source is
# unmodified.
#
# Needs MinGW-w64 with C++ and POSIX threads, Meson, Ninja, glslang, and a widl: the one build-wine.sh compiled,
# else MinGW's x86_64-w64-mingw32-widl.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=/dev/null
source "$SCRIPT_DIR/../common.sh"
larp_load_dirs

COMMIT="${VKD3D_PROTON_COMMIT:-55efc5324aec1c94387540d77df352a4f0435be3}"
URL="https://github.com/HansKristian-Work/vkd3d-proton.git"
TAG="${TAG:-wine-11.23}"
WINE_WORK="${LARP_WINE_WORK:-$LARP_LINUX_CACHE/wine-build}"
WORK="$WINE_WORK/vkd3d-proton"
SRC="$WORK/src"
BUILD="$WORK/build-${COMMIT:0:12}"
STAGE="$WORK/install-${COMMIT:0:12}"

[[ $# -eq 1 && "$1" != -h && "$1" != --help ]] || {
  printf 'usage: %s <the folder build-wine.sh installed Wine into>\n' "$0" >&2
  exit 2
}
OUT="$(realpath -e -- "$1")"
DEST="$OUT/files/lib/wine/vkd3d-proton"
[[ -d "$OUT/files/lib/wine" ]] || {
  printf 'error: %s has no files/lib/wine: give the folder build-wine.sh installed Wine into\n' "$OUT" >&2
  exit 1
}

for tool in git x86_64-w64-mingw32-gcc x86_64-w64-mingw32-g++ meson ninja; do
  command -v "$tool" >/dev/null || { printf 'error: no %s (meson, ninja, glslang, mingw64-gcc-c++)\n' "$tool" >&2; exit 1; }
done
command -v glslangValidator >/dev/null || command -v glslang >/dev/null || {
  printf 'error: no glslang\n' >&2
  exit 1
}
# VKD3D-Proton runs its threads through winpthreads: a MinGW built for Win32 threads cannot build it.
x86_64-w64-mingw32-gcc -v 2>&1 | grep -q 'Thread model: posix' || {
  printf 'error: x86_64-w64-mingw32-gcc does not use POSIX threads, which VKD3D-Proton needs\n' >&2
  exit 1
}
if [[ -x "$WINE_WORK/$TAG/build/tools/widl/widl" ]]; then
  export PATH="$WINE_WORK/$TAG/build/tools/widl:$PATH"
elif ! command -v x86_64-w64-mingw32-widl >/dev/null; then
  printf 'error: no widl: run build-wine.sh first (its build has tools/widl), or install mingw64-tools\n' >&2
  exit 1
fi

# The source at the commit, with its submodules (dxil-spirv, the Khronos headers) at the commits it names.
mkdir -p "$WORK"
[[ -d "$SRC/.git" ]] || git clone --quiet "$URL" "$SRC"
if [[ "$(git -C "$SRC" rev-parse HEAD)" != "$COMMIT" ]]; then
  git -C "$SRC" fetch --quiet origin
  git -C "$SRC" checkout --quiet --detach "$COMMIT"
fi
git -C "$SRC" submodule update --quiet --init --recursive
[[ "$(git -C "$SRC" rev-parse HEAD)" == "$COMMIT" ]] || { printf 'error: %s is not at %s\n' "$SRC" "$COMMIT" >&2; exit 1; }

if [[ ! -f "$BUILD/build.ninja" ]]; then
  meson setup --cross-file "$SRC/build-win64.txt" --buildtype release --strip -Denable_tests=false \
    -Denable_extras=false --prefix "$STAGE" "$BUILD" "$SRC" > "$WORK/meson.log" 2>&1 || {
    tail -n 20 "$WORK/meson.log"
    exit 1
  }
fi
ninja -C "$BUILD" install > "$WORK/ninja.log" 2>&1 || { tail -n 30 "$WORK/ninja.log"; exit 1; }

mkdir -p "$DEST/x86_64-windows"
for dll in d3d12.dll d3d12core.dll; do
  built="$(find "$STAGE" -name "$dll" -print -quit)"
  [[ -n "$built" && "$(head -c 2 "$built")" == MZ ]] || { printf 'error: no Windows %s under %s\n' "$dll" "$STAGE" >&2; exit 1; }
  install -m 644 "$built" "$DEST/x86_64-windows/$dll.part"
  mv "$DEST/x86_64-windows/$dll.part" "$DEST/x86_64-windows/$dll"
done
cp "$SRC/LICENSE" "$SRC/COPYING" "$DEST/"
printf 'VKD3D-Proton %s, d3d12.dll and d3d12core.dll built unmodified from\n%s at commit %s\nby linux/wine/build-vkd3d-proton.sh (meson --cross-file build-win64.txt --buildtype release).\nLicensed under the GNU Lesser General Public License 2.1 or later (LICENSE, COPYING).\n' \
  "$(git -C "$SRC" describe --tags --always)" "$URL" "$COMMIT" > "$DEST/SOURCE.txt"
printf 'done: %s/x86_64-windows (VKD3D-Proton %s, version %s)\n' "$DEST" "${COMMIT:0:12}" \
  "$(larp_vkd3d_proton_version "$OUT")"
