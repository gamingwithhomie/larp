# Reproduce the Radeon 8060S fast-math flicker experiment

On a CachyOS Z13 running the Linux launcher, Neo Test 4 AMD and GE-Proton11-17, forcing fast math across application shader stages produced flashing colored spots. The tester tried three policies on the experimental RADV build. Each row gives `RELAX_FP`, `NO_FRAGMENT`, and `NO_COMPUTE` respectively (all prefixed with `NEO_RADV_`, with the last two named `NEO_RADV_RELAX_FP_NO_*`).

| Force fast math | Exclude fragment | Exclude compute | Visual result |
| --- | --- | --- | --- |
| 1 | 0 | 0 | Colored flicker |
| 1 | 1 | 0 | Flicker persisted |
| 1 | 0 | 1 | No flicker observed in the tested scene |

The third row preserves the incoming compute shader FP controls. The specific shader and the performance impact remain unknown.

## Build a private RADV installation

In a clean Mesa checkout at `d5dd8dc0`, with Mesa's Linux build dependencies installed, point `patchfile` to this directory's patch. The hardware observation used the additional OMM port discussed in larpcity/larp#5335. The fast-math diff applies independently to the base snapshot.

```sh
patchfile=/absolute/path/to/radv-stage-fast-math.patch
git apply --check "$patchfile" && git apply "$patchfile"
prefix="$HOME/.local/opt/radv-stage-fast-math"
meson setup build-fast-math --prefix="$prefix" --libdir=lib -Dbuildtype=release -Dvulkan-drivers=amd -Dgallium-drivers=[]
meson compile -C build-fast-math && meson install -C build-fast-math
```

## Run the comparison

In the game's launch environment select the private ICD, set all three flags explicitly and use separate caches for each combination. The example selects the third row. Use `0 0 0` as an additional baseline. Restart the game between runs, keep upscaling and frame generation fixed, and reproduce the same camera position and scene after cache warm-up.

```sh
export VK_DRIVER_FILES="$HOME/.local/opt/radv-stage-fast-math/share/vulkan/icd.d/radeon_icd.x86_64.json"
export NEO_RADV_RELAX_FP=1 NEO_RADV_RELAX_FP_NO_FRAGMENT=0 NEO_RADV_RELAX_FP_NO_COMPUTE=1
fp_cache="$HOME/.cache/larp-fp-test/${NEO_RADV_RELAX_FP}-${NEO_RADV_RELAX_FP_NO_FRAGMENT}-${NEO_RADV_RELAX_FP_NO_COMPUTE}"
export LARP_LINUX_CACHE="$fp_cache" MESA_SHADER_CACHE_DIR="$fp_cache/mesa" VKD3D_SHADER_CACHE_PATH="$fp_cache/vkd3d"
mkdir -p "$MESA_SHADER_CACHE_DIR" "$VKD3D_SHADER_CACHE_PATH"
```

For Steam containers, make the private driver directory visible inside the runtime. Check the game process's `/proc/<pid>/maps` for the selected `libvulkan_radeon.so` and `/proc/<pid>/environ` for the three policy flags. These flags are implemented by the accompanying patch.
