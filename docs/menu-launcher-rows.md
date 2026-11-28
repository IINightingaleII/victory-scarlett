# F1 menu: CONSOLE, RAY TRACING and RESET ALL

The F1 menu has two rows that are the launcher's own switches, not the game's:

| Row | Key in ictory-settings.txt | Values | What it is |
| --- | --- | --- | --- |
| CONSOLE [R] | `VICTORY_CONSOLE` | `series-s` (the menu's default), `series-x` | the launcher's `-Console` (the game gets it as `--console`, not as a variable) |
| RAY TRACING [R] | `VICTORY_RAY_TRACING` | `0`, `1` | the launcher's `-RayTracing` (which makes `VICTORY_BVH_BUILDER=1`, the 1536 MB card cap, and drops the ambient and probe-ray stand-ins) |

The game cannot apply either by itself: `-Console` is a command-line argument and `-RayTracing` changes
several settings at once. Until `scripts\play-scarlett.ps1` reads the two keys, the rows save but change nothing.
At start the game sets `VICTORY_CONSOLE` and `VICTORY_RAY_TRACING` in its own environment to what this run
really is (`apps/victory/src/run.rs`), so the menu shows the running value and the restart banner is right
whatever the launcher or the file said.

## The launcher change (for Perf Dev; tested on a copy with `-DryRun`)

Insert after the line that removes the old `VICTORY_*` variables (before `$set = [ordered]@{`). A `-Console` or
`-RayTracing` on the command line still wins over the file:

```powershell
# The menu's CONSOLE and RAY TRACING rows (F1) are this script's own switches: what it saved there is -Console and
# -RayTracing for this start. A -Console / -RayTracing given on the command line wins over the file.
$menuFile = if ($settingsOverride) { $settingsOverride } else { Join-Path $env:LOCALAPPDATA 'victory\victory-settings.txt' }
if (Test-Path -LiteralPath $menuFile -PathType Leaf) {
    foreach ($line in Get-Content -LiteralPath $menuFile) {
        if ($line -match '^\s*VICTORY_CONSOLE\s*=\s*(series-s|series-x)\s*$' -and -not $PSBoundParameters.ContainsKey('Console')) { $Console = $Matches[1] }
        if ($line -match '^\s*VICTORY_RAY_TRACING\s*=\s*([01])\s*$' -and -not $PSBoundParameters.ContainsKey('RayTracing')) { $RayTracing = [switch]($Matches[1] -eq '1') }
    }
}
```

Optional: `-Console` defaults to `series-x` in the script; the menu shows `series-s` as the default for the
row. Change the script's default if Series S should be the standard.

## RESET ALL TO DEFAULT

The last line of the list. `Enter` (or Left/Right) asks, a second `Enter` in a row sets every row to the empty
value (a live row goes back to its default now, a restart row to the launcher's value at the next start, and the
restart banner comes up). Moving away, or any other key, drops the ask.
