# Achievements

larp can show the title's achievements while you play. larp has no Xbox Live, so without this
the title's awards go nowhere.

- **Popup:** when an achievement unlocks, a notice with its icon slides in at the top right,
  with a short sound.
- **F5:** shows or hides a page with every achievement: what is unlocked (and when), progress
  bars for the progressive ones, and hidden ones masked until unlocked.
- **Force on-foot mode** (keyboard driving) moves from F5 to **F4**, only while an
  achievements list is built. Without one, F5 keeps doing what it did.

## Setting it up

larp ships no achievement names or icons. Build the list once from your own copy of the
title's trophy set (a folder with `tropconf.json`, `tropmeta_<language>.json` and
`tropNNNN.png`):

```pwsh
powershell -ExecutionPolicy Bypass -File tools\achievements-pack\make-pack.ps1 -Source <trophy folder> -Out <larp folder>\achievements
```

`-Language` picks the names' language (default `en-US`). The `achievements` folder goes
next to larp's `bin` folder (not inside it):

```
<larp folder>\
  bin\larp.exe
  achievements\achievements.tsv
  achievements\icons\tropNNNN.rgba
  achievements\sound.wav
```

Without it, nothing is hooked and nothing changes.

**The script is Windows-only.** It converts the icons with `System.Drawing`, which current
.NET has only on Windows, so `pwsh` on Linux cannot run it. On Linux / Proton, build the folder
once on any Windows machine (or a Windows VM) and copy it next to `bin` in the Linux larp
folder, as above. larp reads the same files under Proton.

The script also copies the popup sound (`tools/achievements-pack/sound.wav`) into the
folder as `sound.wav`. Replace that file with any `.wav` to use your own sound, or delete
it to hear the built-in chime.

## How it works

- larp watches the entry of the title's award routine. Only the exact 1.0.2.1 executable is
  hooked (its whole BLAKE3 is checked, then the routine's first bytes); other builds get no
  hook. Its arguments give the achievement's number and
  percent.
- Progress is kept in `achievements\progress.txt`. **Save files are never opened.** Loading a
  save credits what it has earned, because the title awards those again on load. Several at
  once show as one "credited" notice.
- The platinum is given when every other achievement is unlocked.
