# LarpCity Launcher (`larp-launcher`)

A desktop launcher for the LarpCity package. It does three things:

- **Play.** It starts `bin\larp.exe` the same way `series-s.cmd` / `series-x.cmd` and the
  [`docs/launchers`](../../docs/launchers) `.bat` files do: same folders (`cache`, `data`,
  `logs`, `bin\dlss`, `bin\fsr`, `bin\shader-replace`, `controls.ini`), no inherited
  `LARP_*` variables, then `user.env`. The game's output appears live in the window and is
  also written to `logs\larp-launcher-<time>.log`. After a crash it offers `zip-logs`.
- **Settings.** It shows every option of the in-game **F10** menu, in the same tabs and
  sections as the menu's new look (Display, Controls, HUD and stats, Memory, Upscaling,
  Frames, and the four Untested tabs), plus a **Key bindings** tab for all the rebindable
  keys of `F10 -> Controls`. You can search across all of them.
- **Tools.** It sets the NVIDIA shader heap (`nv-profile`, as Administrator), bundles logs,
  prints the start-up report, opens folders, and clears the shader cache.

## Same files as F10

The launcher writes the files the F10 menu writes, the same way, so the two never disagree:

| File | What it holds |
|---|---|
| `data\7952987A\settings.ini` | The title's graphics settings and the layer's own options (`[picture]`, `[untested]`). Lines are edited in place and every comment is kept. A missing file is created with the same commented template the game writes. |
| `data\7952987A\menu_style.ini` | The start options (console, window mode, controller, DualSense, panels, memory budgets, MFG Unlocker, ...) and the menu's look. |
| `controls.ini` | Mouse options, keyboard driving and the key bindings (`profile = classic / modern / custom`). |

The options are not copied by hand. The launcher links `larp-game`, so its `settings.ini`
options come from the same `SETTINGS` table F10 is built from. It also links `larp-core`, so
the labels, descriptions and translations are F10's own (all 11 languages, following the
**Language** option). The start options, tab layout and key bindings live in `larp-hle`
(Windows-only), so the launcher keeps copies of them. Its tests read `larp-hle`'s source and
fail when those copies fall behind:

```bash
cargo test -p larp-launcher
```

The launcher also watches the three files. If F10 changes them while the game runs, the
launcher reloads them. A change made in the launcher while the game is running takes effect
at the game's next start (the game keeps its own copy while it runs).

## Build and install

```bash
cargo build --release -p larp-launcher
```

Copy `target\release\larp-launcher.exe` into your `Larp\` folder, next to `configure.cmd`
(or into `Larp\bin\`). It finds the folder on its own. Started anywhere else, it asks for
the folder once and remembers it.
