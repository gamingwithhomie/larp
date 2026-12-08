# Running larp on Linux (Proton / Wine)

`larp.exe` compiles on Linux as a Windows `x86_64-pc-windows-msvc` binary via `cargo-xwin`, then runs through `umu-launcher` and Steam Proton (`vkd3d-proton`).

## Proprietary and Copyrighted Files

This repository contains **zero** game files, Windows system DLLs, MSVC/Windows SDK redistributables, or GPU vendor binaries. You must supply your own:

- **Game files**: your own Xbox Series title directory (for example, `game_scarlett_master.exe` and its archives).
- **Proton**: installed locally through Steam (`Proton - Experimental` recommended).
- **Windows cross-compilation SDK**: downloaded locally at build time by `cargo-xwin` into your user cache (never committed to the repo).
- **Native `d3dcompiler_47.dll`**: fetched locally into your Proton prefix at setup time via `winetricks` (`linux/setup.sh`). If winetricks installs the known 2013 version, setup upgrades its 64-bit DLL from Microsoft's Windows SDK because it cannot compile shader model 5.1.
- **Optional NVIDIA DLSS / AMD FSR DLLs**: `nvngx_dlssg.dll` / `nvngx_dlssd.dll` come from your installed NVIDIA driver's Wine directory, while `nvngx_dlss.dll` (or AMD FidelityFX DLLs) must be supplied from your own game or SDK copy.

Runtime caches, saves, logs, and the Proton prefix are always kept outside the repository because of `.larp-root` (`~/.local/share/larp` and `~/.cache/larp` by default, or `LARP_HOME` if configured).

---

## Requirements

### Nix / NixOS (`devenv`, `direnv`, or `nix develop`)

The included [devenv.nix](../devenv.nix), [devenv.yaml](../devenv.yaml), [.envrc](../.envrc), and [flake.nix](../flake.nix) provide every non-Rust build and runtime dependency (`cargo-xwin`, unwrapped `clang-cl`, `lld-link`, `dxc`, `umu-run`, `winetricks`, `cabextract`, `shellcheck`). You only need `rustup` with the toolchain from [rust-toolchain.toml](../rust-toolchain.toml) and `x86_64-pc-windows-msvc`:

```bash
rustup toolchain install 1.98.1 --profile minimal --target x86_64-pc-windows-msvc
```

Choose whichever workflow you prefer:

- **`devenv`**: run `devenv shell` in the repository root, or invoke the bundled commands (`larp-build`, `larp-setup`, `larp-run`, `larp-check`).
- **`direnv`**: run `direnv allow` once so entering the repository directory loads `devenv` automatically (falling back to `use flake` when `devenv` is not installed).
- **`nix develop` / scripts directly**: the scripts under `linux/` automatically enter `nix develop` when `nix` is installed, the checkout has a `flake.nix` and any tool is missing (set `LARP_NO_NIX_AUTO=1` to disable). They keep a copy of `flake.nix` and `flake.lock` in `nix-flake/<hash>/` under the cache directory (`LARP_LINUX_CACHE`; by default `~/.cache/larp`, or `$LARP_HOME/cache` when `LARP_HOME` is set) and start the shell from that copy.

### Arch / Fedora / Debian & Ubuntu

Install the cross-compile and Proton runtime dependencies with your package manager:

- **Arch Linux**: `pacman -S clang lld llvm cargo-xwin directx-shader-compiler umu-launcher winetricks cabextract`
- **Fedora**: `dnf install clang lld llvm cargo-xwin directx-shader-compiler umu-launcher winetricks cabextract`
- **Debian / Ubuntu**: install `clang`, `lld`, `llvm`, `winetricks`, `cabextract`, `umu-launcher` (or Steam runtime), `cargo install cargo-xwin`, and `dxc` from the DirectXShaderCompiler releases.
- **All distros**: install the pinned Rust target via `rustup toolchain install 1.98.1 --profile minimal --target x86_64-pc-windows-msvc`.

Install **Proton - Experimental** through Steam (or set `PROTONPATH=/path/to/proton`). On X11/Wayland multi-GPU systems (e.g., Intel/AMD iGPU + discrete NVIDIA), ensure Vulkan ICDs are installed for your discrete GPU.

---

## Quickstart

1. **Cross-compile `larp.exe` and replacement DXIL shaders:**

   ```bash
   ./linux/build.sh --install-toolchain
   ```

   Pass `--diag` for diagnostics builds or `--tracy` for Tracy builds.

2. **Prepare runtime directories, Proton prefix, native `d3dcompiler_47.dll`, and NVIDIA DLSS links:**

   ```bash
   ./linux/setup.sh
   ```

   If using NVIDIA DLSS upscaling, pass `--dlss-dir /path/to/folder/with/nvngx_dlss.dll` (or copy `nvngx_dlss.dll` into `~/.local/share/larp/dlss/`). Run `./linux/setup.sh --check` at any time for a read-only status summary.

3. **Launch the title:**

   ```bash
   ./linux/run.sh /path/to/game/game_scarlett_master.exe
   ```

   Full output is written to `play.log` inside your data directory and streamed to the terminal (`--no-tail` disables streaming; `--dry-run` skips `--execute`).

---

## Persistent Configuration (`~/.config/larp/linux.env`)

Copy [linux/config.example.env](../linux/config.example.env) to `~/.config/larp/linux.env` to store your local game path, custom data directory (`LARP_HOME`), Proton path, or preferred `LARP_*` defaults without modifying tracked files:

```bash
mkdir -p ~/.config/larp
cp linux/config.example.env ~/.config/larp/linux.env
```

Once configured, you can start the game simply with:

```bash
./linux/run.sh
```

`linux/run.sh` automatically exposes non-standard directories (and any resolved symlink targets, such as external DLSS DLLs) to Proton's `steamrt4` container via `PRESSURE_VESSEL_FILESYSTEMS_RW`.

---

## GPU & Driver Notes

### NVIDIA

- Enables `PROTON_FORCE_NVAPI=1`, `VKD3D_FILTER_DEVICE_NAME=NVIDIA`, `DXVK_FILTER_DEVICE_NAME=NVIDIA`, and persistent NVIDIA GL/Vulkan shader caches outside the repo.
- Enables `LARP_UPSCALER=dlss`, `LARP_UPSCALER_SCALE=balanced`, and `LARP_REFLEX=boost` when `nvngx_dlss.dll` is present, plus `LARP_FRAME_GENERATION=2x` (`LARP_FRAME_GENERATOR=dlss`) when `nvngx_dlssg.dll` is linked.
- `VKD3D_CONFIG=pipeline_library_app_cache` keeps compiled pipelines in `larp`'s own disk cache instead of duplicating them in `vkd3d-proton.cache`.

### AMD

- Defaults `AMD_VULKAN_ICD=RADV`.
- If you supply `amd_fidelityfx_loader_dx12.dll` and point `LARP_FSR_PATH` at its folder (as a `Z:\...` Windows path), `linux/run.sh` enables FSR upscaling automatically.

---

## A patched Wine instead of Proton (`LARP_WINE`)

`linux/wine/` builds a Wine of larp's own: WineHQ's `wine-11.23` release, 64-bit only, with the patches in `linux/wine/wine-11.23/series` (plus, on request, the optional ones in `series.optional`), VKD3D-Proton built from source, and DXVK's `dxgi` with dxvk-nvapi for DLSS. Set `LARP_WINE` to that folder (in the environment or in `linux.env`), and `linux/setup.sh` and `linux/run.sh` then run larp with that Wine directly, without umu or Proton:

```bash
linux/wine/build-wine.sh                 # wine-11.23 + the patches -> ~/.local/share/larp/wine-builds/wine-11.23-larp
linux/wine/build-vkd3d-proton.sh ~/.local/share/larp/wine-builds/wine-11.23-larp
linux/wine/fetch-dxgi-nvapi.sh ~/.local/share/larp/wine-builds/wine-11.23-larp
export LARP_WINE=~/.local/share/larp/wine-builds/wine-11.23-larp
linux/setup.sh && linux/run.sh /path/to/game_scarlett_master.exe
```

Why a Wine of its own rather than Proton: larp needs only Wine, VKD3D-Proton and, for DLSS, DXVK's `dxgi.dll` plus dxvk-nvapi. Proton also brings DXVK's Direct3D 8/9/10/11, wined3d, Steam and VR shims, media stacks, and under umu the Steam Runtime container, whose filesystem access `run.sh` has to open folder by folder. This build carries only what larp uses, each piece pinned and recorded. It also follows WineHQ's development releases, which receive upstream improvements before Proton's stable branch does. One example: 11.23's wineserver keeps a process's memory views in a tree. Older Wines searched a list of them on every map and unmap, which cost 37-43% of a core with this title's 90,000 to 136,000 live views.

`linux/wine/build-wine.sh vanilla` builds the same release without the patches, from the same source and build trees. That build is the control for any measurement: the two installations differ only in the patches.

### What the patches change and why

Each patch's header gives the details and the measurements. All are LGPL-2.1-or-later, like the Wine source they change.

**Optional patches** (`series.optional`) are not applied by default. `LARP_WINE_OPTIONAL_PATCHES` names the ones to apply (file names, separated by spaces or commas, or `all`), in the environment or in `linux.env`. They are applied after the series, and `BUILD.txt` lists every patch a build carries. `linux/wine/build-wine.sh --print-patches` shows the list without building anything. `ntdll-virtual-locks.patch` is optional because it changes ntdll's address-space locking and fault paths: it is measured and passes Wine's tests, but it is waiting for review by someone who knows ntdll. Turn it on with `LARP_WINE_OPTIONAL_PATCHES=ntdll-virtual-locks.patch`.

- **`ntdll-virtual-locks.patch`** (optional): In 11.23, every address-space call (`VirtualProtect`, `VirtualQuery`, `GetWriteWatch`/`ResetWriteWatch`, `QueryWorkingSetEx`) and every page fault Wine handles takes one recursive mutex. A runtime that guards title memory from several threads, as larp does, therefore spends most of those calls waiting for the others. The patch turns that mutex into a reader-writer lock and adds 64 striped locks for protection changes within a 64 KiB block. Queries and the kernel-backed write-watch calls take it shared. An access violation on a committed page that is neither guarded nor watched is answered without the lock. Measured with 7 other threads changing protections (i7-10700KF):
  - `VirtualQuery`: 3.5 / 598 / 27.6 µs without the patch, 1.1 / 7.8 / 1.8 µs with it (median / p99 / mean);
  - a 64 KiB `VirtualProtect`: the p99 drops from 1,400 to 96 µs.

  Wine's own `virtual` tests (33,533) pass unchanged. The patch follows victory-linux-perf's `03-ntdll-virtual-fast.patch`, rewritten for WineHQ's `virtual.c`.
- **`ntdll-cheaper-yield.patch`**: `Sleep(0)`, a non-alertable `NtDelayExecution` with a zero timeout, calls `sched_yield()` directly instead of going through `NtYieldExecution`. `NtYieldExecution` surrounds the yield with two `getrusage(RUSAGE_THREAD)` calls whose result `Sleep` discards. The title spins on `Sleep(0)`: this took 4.6% of its threads' samples. One call now costs 210 ns instead of 500, and 373 ns instead of 1,150 with 16 threads yielding at once. `SwitchToThread` is unchanged. A caller of `NtDelayExecution(FALSE, 0)` that reads the status sees one change: always `STATUS_SUCCESS`, where WineHQ's Wine answers `STATUS_NO_YIELD_PERFORMED` when no other thread ran (what Wine answered before 2024, and one of the two answers Wine's own test accepts). `linux/tests/wine-delay-execution.sh <wine folder>...` checks that answer, alone on a CPU and with a runnable peer thread, and that alertable zero-timeout delays, non-zero timeouts and queued APCs answer the same with and without the patch.
- **`wineboot-winedbg-quiet.patch`**: No window while a prefix is created, and no "Program Error" dialog when a program crashes: the crash backtrace is printed and the process exits. Neither window shows anything the log does not have, and both block unattended runs. `HKCU\Software\Wine\WineDbg\ShowCrashDialog=1` restores the dialog for one prefix.

### What `LARP_WINE` changes in the scripts

- The prefix is `$LARP_LINUX_DATA/prefix-<Wine folder name>`, so a Proton prefix is never run by another Wine. Set `WINEPREFIX` to use another one.
- At every start, `run.sh` does what Proton does for itself: it copies `d3d12`/`d3d12core` (VKD3D-Proton), `dxgi` (DXVK) and, on NVIDIA, `nvapi64`/`nvofapi64` and the driver's `nvngx` into the prefix when they differ, and sets the matching `WINEDLLOVERRIDES`. It also sets `DXVK_ENABLE_NVAPI=1` (what `PROTON_FORCE_NVAPI` does), and writes the `NGXCore` key DLSS looks up.
- Pads: Wine's winebus reads pads only through hidraw by default, and udev often makes those nodes root-only (a Bluetooth Xbox controller through uhid shows up as `0000:0000`). The prefix turns on winebus's evdev path (`DisableInput=0`), which reads `/dev/input/event*`, so XInput sees the pad. Proton reads pads through SDL and Steam instead.

### What the build needs

Everything Fedora's wine package is built with, plus Meson, Ninja, glslang and MinGW's C++. To keep these off the system, build in a toolbox and run the result on the system:

```bash
toolbox create --container larp-wine-build --release 45
podman start larp-wine-build
podman exec -u root larp-wine-build sh -c 'dnf -y builddep wine &&
    dnf -y install meson ninja-build glslang mingw64-gcc-c++ mingw64-winpthreads-static'
toolbox run --container larp-wine-build linux/wine/build-wine.sh
```

Plan for about 8 GB under `$LARP_LINUX_CACHE/wine-build` (source and build trees) and the installation. The build trees can be removed once Wine is installed.

## First-Run Shader Pre-Warming & Controls

- **Two-stage pipeline pre-warming**: on a cold first launch, `larp` pre-warms roughly `~60,000` startup pipelines while holding title input on the landing screen (`Compiling pipelines` bar at the top). Press **Cross (`X`) / `A` / `Enter`** after input unlocks to start loading, which triggers a second render-phase batch (`~23,500` pipelines). Both batches cache to disk for fast subsequent launches.
- **Overlays & windowing**:
  - `F9`: Toggle performance overlay.
  - `F10`: Toggle live `larp` settings menu (writes to `settings.ini`).
  - `Alt+Enter`: Toggle borderless fullscreen (`LARP_DISPLAY_MODE=borderless` can also be used safely at startup).
- **Controllers & KB+M**: DualSense/DualShock 4 controllers work natively over Bluetooth/USB HID; once a controller button is pressed, keyboard-to-pad fallback steps aside automatically.

---

## Troubleshooting

- **Host ray tracing disabled / shader compile errors**: run `./linux/setup.sh` to install the native Microsoft `d3dcompiler_47.dll`. Wine's builtin may fail on `RWByteAddressBuffer::Load4`; the old 2013 Microsoft DLL can instead fail with `X3506: unrecognized compiler target 'cs_5_1'` or `vs_5_1`. Setup recognizes that exact old version and upgrades it to Windows SDK 10.0.28000.2705, saving the original as `d3dcompiler_47.dll.old-2013`. Other native DLL versions are left untouched. Check `play.log` for `host ray tracing: on` after starting the game; DLL presence alone does not confirm shader compilation.
- **`int3` / `0x80000003` crash at startup with custom resolution**: leave `LARP_RESOLUTION` unset on Series X builds. The title allocates a fixed 64 MiB 4K backbuffer arena and asserts if lower resolutions leave too much of that arena unused; `larp` scales the window automatically.
- **Blank/frozen window under X11 compositors (`picom`, etc.) or tiling WMs**: toggle fullscreen with your window manager or `Alt+Enter` so the compositor unredirects the swap chain window.
- **Debugging stalls or black frames**: launch with `LARP_STALL_S=5` (dumps all thread stacks on stalls) or `LARP_CAPTURE=/tmp/larp-capture` (saves presented PNGs), e.g. `LARP_STALL_S=5 ./linux/run.sh`.
