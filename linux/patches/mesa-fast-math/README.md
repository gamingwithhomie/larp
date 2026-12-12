# Reproduce the RADV fast-math stage-isolation experiment

This is an opt-in Mesa patch for investigating stage-specific floating-point behavior. It is not a LARP runtime default and adds no launcher switch. The patch reads three environment variables only when an application shader is imported:

| `NEO_RADV_RELAX_FP` | `NEO_RADV_RELAX_FP_NO_FRAGMENT` | `NEO_RADV_RELAX_FP_NO_COMPUTE` | Effect |
|---:|---:|---:|---|
| 0 | any | any | Preserve incoming floating-point controls in every stage. This is the patch's default behavior. |
| 1 | 0 | 0 | Set fast-math controls on ALU instructions in all non-internal stages. |
| 1 | 1 | 0 | Preserve fragment controls; set fast math in other non-internal stages. |
| 1 | 0 | 1 | Preserve compute controls; set fast math in other non-internal stages. |

The exclusion variables take effect only when their value is exactly `1`. Internal shaders are not changed. This is an experimental diagnostic patch, not a general recommendation to enable fast math.

## Mesa base and patch identity

- Mesa upstream base commit: `d5dd8dc0f2a15bb775ad7da4ac99b0422d91470c`
- Patch SHA-256: `068a206d45d8413c1b7c31a8bd68bf21152d8504a0493147f6c23d0923aeca9c`
- Patch changes only `src/amd/vulkan/radv_shader.c`.

The full SHA above is the upstream commit used for both the earlier applicability check and the clean build below. Do not substitute the local Mesa snapshot commit `c61d1a1`; it identifies a local snapshot commit, not Mesa upstream.

## Clean, isolated build

The following commands build only this patch on the exact Mesa base. They do not include the opacity micromap (OMM) changes from #5335. Use Mesa's documented Linux build dependencies, including a C/C++ toolchain, Meson, Ninja, libdrm, glslang, and Python modules Mako, packaging, and PyYAML. The Python virtual environment below keeps those Python modules separate from the host installation.

```sh
set -eu
base="$HOME/mesa-fast-math-repro"
mesa="$base/mesa"
patchfile="/absolute/path/to/radv-stage-fast-math.patch"
sha=d5dd8dc0f2a15bb775ad7da4ac99b0422d91470c

mkdir -p "$base"
git clone --filter=blob:none --no-checkout https://gitlab.freedesktop.org/mesa/mesa.git "$mesa"
git -C "$mesa" fetch --depth=1 origin "$sha"
git -C "$mesa" checkout --detach FETCH_HEAD
test "$(git -C "$mesa" rev-parse HEAD)" = "$sha"
test -z "$(git -C "$mesa" status --porcelain)"

sha256sum "$patchfile"
git -C "$mesa" apply --check "$patchfile"
git -C "$mesa" apply "$patchfile"
test "$(git -C "$mesa" diff --name-only)" = src/amd/vulkan/radv_shader.c

a="$base/python"
python3 -m venv "$a"
"$a/bin/pip" install Mako packaging PyYAML
export PATH="$a/bin:$PATH"
prefix="$base/install"
meson setup "$mesa/build-fast-math" --prefix="$prefix" --libdir=lib \
  -Dbuildtype=release -Dvulkan-drivers=amd -Dgallium-drivers=[]
meson compile -C "$mesa/build-fast-math"
meson install -C "$mesa/build-fast-math"
sha256sum "$prefix/lib/libvulkan_radeon.so"
```

The #5545 clean rebuild on the Z13 completed all 819 Ninja targets, installed into a private prefix, and left the system Mesa/Gamescope driver untouched. Plain-text evidence is committed under `evidence/2026-12-11/`: the commit/environment manifest, Meson setup log, complete Ninja compile log, Meson install log, and SHA-256 list. A compressed copy of those logs is also retained locally as `mesa-fast-math-clean-build-2026-12-11.tar.gz` (SHA-256 `0b870f51dc7dfaa7c5c591f32d676f3ff1c70931179a92c33d62288f097067e9`). The built `libvulkan_radeon.so` SHA-256 was `22fce450837057836b8d15c602f7cd018b5d0010bd82fdf8ef48a2723f81d4eb`.

## What the visual observation does and does not show

The earlier Z13 observation used a different driver composition:

```text
Mesa d5dd8dc0f2a15bb775ad7da4ac99b0422d91470c
  + OMM port from the separate #5335 experiment
  + this fast-math stage-control patch
  -> one Neo Test 4 AMD scene, using GE-Proton11-17
```

In that combined build, forced fast math with fragment excluded still flickered; excluding compute produced no visible flicker in the tested scene. The clean build in this README contains **only this fast-math patch**. A successful clean compile proves that the patch applies and builds independently; it does not establish that this patch alone reproduces or removes the visual flicker. The affected shader is unidentified, performance was not measured, and the observation does not generalize beyond that one scene. No regular-LARP in-game comparison has been completed.

## Cache ownership and isolation

`LARP_LINUX_CACHE` is consumed by the Z13 custom Linux launcher, not by this Mesa patch. In the launcher, `LarpNeo/linux/common.sh` resolves and exports it; `LarpNeo/linux/run.sh` derives the Wine-side `LARP_CACHE_DIR` and uses the directory for LARP's own data, pipeline/shader caches, and Linux shader cache. The Neo-specific `C++Neo/radv-27/select.sh` then appends the fast-math policy tuple to `LARP_LINUX_CACHE` and exports:

- `MESA_SHADER_CACHE_DIR="$LARP_LINUX_CACHE/mesa"` — Mesa's shader cache.
- `VKD3D_SHADER_CACHE_PATH="$LARP_LINUX_CACHE/vkd3d"` — vkd3d-proton's cache.
- `LARP_CACHE_DIR` — LARP's Wine-visible cache path, derived from the Linux cache root.

Thus the policy tuple separates LARP's cache root, while the explicit subdirectories separate Mesa and vkd3d-proton caches. The Linux launcher creates and reports its resolved cache path; `select.sh` logs the selected ICD and all three policy values. For an independent run, capture that launcher output and inspect the game's `/proc/<pid>/maps` and `/proc/<pid>/environ` to confirm the loaded private `libvulkan_radeon.so`, ICD path, three policy variables, and cache variables. A successful `git apply` or Vulkan enumeration alone does not prove the game inherited them.

This consumption path is specific to the Z13 custom Linux/Neo launcher. Do not assume a regular LARP Windows launcher or another Linux LARP version reads `LARP_LINUX_CACHE`, or sets `MESA_SHADER_CACHE_DIR` and `VKD3D_SHADER_CACHE_PATH`. The regular-LARP comparison remains untested. When running it, set all three policy variables and distinct cache paths explicitly in the actual game launch environment, verify them in the process environment, and record it separately from Neo.

## Suggested visual comparison

Keep the same game build, Proton version, scene, camera, resolution, upscaling, frame generation, and display mode. Restart the game for each row, warm that row's isolated caches, and record the environment and loaded ICD before judging flicker:

| Group | Fast math | Exclude fragment | Exclude compute |
|---|---:|---:|---:|
| Baseline | 0 | 0 | 0 |
| All stages | 1 | 0 | 0 |
| Exclude fragment | 1 | 1 | 0 |
| Exclude compute | 1 | 0 | 1 |

Record Neo and regular LARP as separate experiments. Do not infer performance impact without measuring frame time on the same workload.
