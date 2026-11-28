# F1 menu and the launcher

The player launcher is `Play-Scarlett.cmd` at the repository's root. It runs
`scripts/play-scarlett.ps1` with no console, ray tracing or DLSS flag, so the
F1 menu's saved settings take effect. Defaults with no settings file: Series S,
ray tracing off, DLSS off (and the 768 MB render-target reserve).

Optional older shortcuts that *force* those flags live in `scripts/dev/`. They
still work, but the forced flags win over the file, so those F1 rows do not
apply when you start from there.

## Rows the launcher itself applies

These are the launcher's own switches, not the game's. The game cannot apply
them by itself: `-Console` is a command-line argument, `-RayTracing` changes
several settings at once, and a DLSS mode is turned into `VICTORY_DLSS_MODE`
plus the NVIDIA folder. `scripts/play-scarlett.ps1` reads the keys from
`%LOCALAPPDATA%\victory\victory-settings.txt` (or `VICTORY_SETTINGS_FILE`)
after it clears leftover `VICTORY_*` variables, and *before* the Series S 768
reserve and the ray-tracing block.

| Row | Key | Values | What it is |
| --- | --- | --- | --- |
| CONSOLE [R] | `VICTORY_CONSOLE` | `series-s` (default), `series-x` | the launcher's `-Console` |
| RAY TRACING [R] | `VICTORY_RAY_TRACING` | `0`, `1` | the launcher's `-RayTracing` (`VICTORY_BVH_BUILDER=1`, the 1536 MB card cap, and the ambient/probe-ray stand-ins dropped) |
| DLSS MODE [R] | `VICTORY_DLSS_MODE` | `off`, `dlaa`, `quality`, `balanced`, `performance`, `ultraperformance` | the launcher's `-DLSS` (NVIDIA files from `Get-NVIDIA-DLSS.cmd`) |
| SERIES S RENDER SIZE [R] | `VICTORY_DLSS_SIZE` | `game` (default, 720p), `dlss` | passed through as an environment variable; the app applies the opt-in size (`apps/victory/src/series_s_size.rs`) |

An explicit flag on the command line still wins over the file: `-Console`,
`-RayTracing`, `-NoRayTracing` (or `-RayTracing:$false`), and `-DLSS`. Junk or
empty values in the file are ignored. At start the game sets `VICTORY_CONSOLE`
and `VICTORY_RAY_TRACING` in its own environment to what this run really is
(`apps/victory/src/run.rs`), so the menu shows the running value and the
restart banner is right.

## RESET ALL TO DEFAULT

The last line of the list. `Enter` (or Left/Right) asks, a second `Enter` in a
row sets every row to the empty value (a live row goes back to its default now,
a restart row to the launcher's value at the next start, and the restart banner
comes up). Moving away, or any other key, drops the ask.