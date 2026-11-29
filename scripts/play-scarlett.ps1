# Starts the title in Series S mode with this branch's current settings.
#
#   .\scripts\play-scarlett.ps1 -Game 'D:\Games\MyDump'
#
# -Game        your own dump: the folder with game_scarlett_master.exe (or that file itself).
#              Remembered in game-folder.txt next to the repository's README, so later starts need no -Game.
# -Console     series-s (default) or series-x: the console model the title sees (device type, memory).
# -Build       diag (default: the build all measurements are of) or release
# -Victory     another victory.exe than target\<Build>\victory.exe
# -Cache       shader and pipeline caches (default: %LOCALAPPDATA%\victory-scarlett\cache). A first run fills them
#              and is slow; faces can be missing in that first run and are right from the second.
# -Data        saves (default: %LOCALAPPDATA%\victory-scarlett\data)
# -RayTracing  the title's own ray tracing (VICTORY_BVH_BUILDER=1): better light, much slower. Off by default.
# -NoRayTracing  force ray tracing off, even if the F1 menu saved it on (also: -RayTracing:`$false).
# -DLSS        dlaa | quality | balanced | performance | ultraperformance | off: NVIDIA DLSS Super Resolution in place of
#              the game's own FSR upscaling (Series S only for now; works with and without -RayTracing). Off by
#              default. A mode saved in the F1 menu is applied without this flag; this flag wins over the file.
#              Needs NVIDIA's files once: run Get-NVIDIA-DLSS.cmd in this folder. Without the files, or on a card
#              or driver without DLSS, the game's own FSR upscales and the log says why.
# -AutoStart   presses through the start screens by itself, for a fresh start with no save
# -TextureQuality full | high | medium | low: skips 0..3 top mips on large placed 2D world textures to save VRAM/RAM
# -NoProbeRays the base's picture with ray tracing off: bushes, trees and palms glow violet. By default the
#              title's light probes are activated and every ray misses, as with an empty ray-tracing
#              structure (no cost measured); the first start after a change of this re-translates shaders.
# -Hooks       with the memory hooks (GPU_ONLY + KNOWN_WRITES): faster on textures too, but can show a few
#              small textures with old contents for a moment.
# -KnownWrites enable VICTORY_KNOWN_WRITES=1 for buffer copies only (cuts guards lock contention without
#              touching texture refreshes). On by default.
# -NoHooks     disable all memory hooks (both VICTORY_KNOWN_WRITES and VICTORY_GPU_ONLY).
# -NoPrecompile  skip the step below
# -OnlyPrecompile  do the step below and stop, without starting the game
# -More        other settings, last word: -More @{ VICTORY_LOG = 'warn' }
# -DryRun      print which settings come from the settings file and what wins, then stop (no game, no shaders)
#
# Settings saved by the in-game menu (F1) live in %LOCALAPPDATA%\victory\victory-settings.txt (or the file named by
# $env:VICTORY_SETTINGS_FILE when this script starts), as KEY=value lines. At every start: this script's defaults,
# then that file, then -More (last word). A line with an empty value removes that key. VICTORY_GAME_DIR,
# VICTORY_CACHE_DIR and VICTORY_DATA_DIR are never taken from the file. The F1 menu's CONSOLE, RAY TRACING,
# DLSS MODE and SERIES S RENDER SIZE rows (`VICTORY_CONSOLE`, `VICTORY_RAY_TRACING`, `VICTORY_DLSS_MODE`,
# `VICTORY_DLSS_SIZE`) are applied here (CONSOLE and RAY TRACING before the Series S 768 reserve and the
# ray-tracing block). Command-line flags win over the file (`-Console`, `-RayTracing` / `-NoRayTracing` /
# `-RayTracing:`$false, `-DLSS`). Junk or empty values are ignored. Delete the file to go back to the defaults.
#
# Before the game starts, the game's shaders are translated ahead (victory.exe shaders <shaders.rpf>) whenever
# that is needed: on the first start, after a new build of victory.exe, and after a change of a setting that
# changes the translation (-RayTracing, -NoProbeRays). It takes a few minutes and is remembered in the cache
# folder, so later starts go straight to the game. Without it the first session translates while playing:
# slow, and faces can be drawn wrong for that session.
#
# Run it from a normal window, not as administrator.
param(
    [string]$Game = '',
    [ValidateSet('diag', 'release')][string]$Build = 'diag',
    [ValidateSet('series-x', 'series-s')][string]$Console = 'series-s',
    [string]$Victory = '',
    [string]$Cache = '',
    [string]$Data = '',
    [switch]$RayTracing,
    [switch]$NoRayTracing,
    [ValidateSet('', 'off', 'dlaa', 'quality', 'balanced', 'performance', 'ultraperformance')][string]$DLSS = '',
    [switch]$FrameGen,
    [switch]$NoFrameGen,
    [ValidateSet('', '0', '2', '3', '4', '5', '6')][string]$FrameGenX = '',
    [ValidateSet('', 'full', 'high', 'medium', 'low')][string]$TextureQuality = '',
    [switch]$AutoStart,
    [switch]$NoProbeRays,
    [switch]$ProbeRays,
    [switch]$Hooks,
    [switch]$KnownWrites,
    [switch]$NoHooks,
    [switch]$NoPrecompile,
    [switch]$OnlyPrecompile,
    [switch]$DryRun,
    [hashtable]$More = @{}
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$remembered = Join-Path $root 'game-folder.txt'

if (-not $Game -and (Test-Path -LiteralPath $remembered)) { $Game = (Get-Content -LiteralPath $remembered -TotalCount 1) }
if (-not $Game) { throw "Say where your dump is: .\scripts\play-scarlett.ps1 -Game 'D:\Games\MyDump'" }
$Game = $Game.Trim().Trim('"')
if ((Test-Path -LiteralPath $Game -PathType Leaf) -and $Game.EndsWith('.exe')) { $Game = Split-Path -Parent $Game }
$exe = Join-Path $Game 'game_scarlett_master.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw "No game_scarlett_master.exe in $Game. -Game is the folder of your dump." }
Set-Content -LiteralPath $remembered -Value $Game -Encoding utf8

if (-not $Victory) { $Victory = Join-Path $root "target\$Build\victory.exe" }
Remove-Item -LiteralPath "$Victory.old" -Force -ErrorAction SilentlyContinue
if (-not (Test-Path -LiteralPath $Victory -PathType Leaf)) {
    throw "No $Victory. Build it first: cargo build --profile diag -p victory --features diagnostics --locked"
}
if (-not $Cache) { $Cache = Join-Path $env:LOCALAPPDATA 'victory-scarlett\cache' }
if (-not $Data) { $Data = Join-Path $env:LOCALAPPDATA 'victory-scarlett\data' }
New-Item -ItemType Directory -Force -Path $Cache, $Data | Out-Null

# (The one exception: the file the menu saves to, if the caller named it.)
$settingsOverride = $env:VICTORY_SETTINGS_FILE
# Settings left in this window by an earlier start go: only what is below counts.
Get-ChildItem Env: | Where-Object { $_.Name -like 'VICTORY_*' } | ForEach-Object { Remove-Item "Env:$($_.Name)" }

# The F1 menu's CONSOLE, RAY TRACING and DLSS MODE rows are this script's own switches, so they are read here
# (CONSOLE and RAY TRACING before the Series S 768 reserve and the ray-tracing block). A flag on the command
# line wins over the file. Junk or empty values are ignored.
$settingsFile = if ($settingsOverride) { $settingsOverride } else { Join-Path $env:LOCALAPPDATA 'victory\victory-settings.txt' }
$fromFile = [ordered]@{}
if (Test-Path -LiteralPath $settingsFile -PathType Leaf) {
    foreach ($line in Get-Content -LiteralPath $settingsFile) {
        if ($line -match '^\s*(VICTORY_[A-Z0-9_]+)\s*=(.*)$') { $fromFile[$Matches[1]] = $Matches[2].Trim() }
    }
}
$consoleFrom = if ($PSBoundParameters.ContainsKey('Console')) { 'command line' } else { 'default' }
if ($fromFile.Contains('VICTORY_CONSOLE') -and -not $PSBoundParameters.ContainsKey('Console')) {
    $v = $fromFile['VICTORY_CONSOLE']
    if ($v -in 'series-s', 'series-x') { $Console = $v; $consoleFrom = 'file' }
}
$rayFrom = 'default'
if ($NoRayTracing) {
    if ($PSBoundParameters.ContainsKey('RayTracing') -and $RayTracing) {
        Write-Warning 'Both -RayTracing and -NoRayTracing were given: -NoRayTracing wins.'
    }
    $RayTracing = [switch]$false
    $rayFrom = 'command line'
} elseif ($PSBoundParameters.ContainsKey('RayTracing')) {
    $rayFrom = 'command line'
} elseif ($fromFile.Contains('VICTORY_RAY_TRACING')) {
    $v = $fromFile['VICTORY_RAY_TRACING']
    if ($v -in '0', '1') { $RayTracing = [switch]($v -eq '1'); $rayFrom = 'file' }
}
$dlssModes = @('off', 'dlaa', 'quality', 'balanced', 'performance', 'ultraperformance')
$dlssFrom = if ($PSBoundParameters.ContainsKey('DLSS')) { 'command line' } else { 'default' }
if ($fromFile.Contains('VICTORY_DLSS_MODE') -and -not $PSBoundParameters.ContainsKey('DLSS')) {
    $v = $fromFile['VICTORY_DLSS_MODE']
    if ($v -in $dlssModes) { $DLSS = $v; $dlssFrom = 'file' }
}
$dlssSizeFrom = 'default'
$dlssSize = 'game'
if ($fromFile.Contains('VICTORY_DLSS_SIZE') -and $fromFile['VICTORY_DLSS_SIZE'] -in 'game', 'dlss') {
    $dlssSize = $fromFile['VICTORY_DLSS_SIZE']
    $dlssSizeFrom = 'file'
}
$fgFrom = 'default'
if ($NoFrameGen) {
    if ($PSBoundParameters.ContainsKey('FrameGen') -and $FrameGen) {
        Write-Warning 'Both -FrameGen and -NoFrameGen were given: -NoFrameGen wins.'
    }
    $FrameGen = [switch]$false
    $fgFrom = 'command line'
} elseif ($PSBoundParameters.ContainsKey('FrameGen')) {
    $fgFrom = 'command line'
} elseif ($fromFile.Contains('VICTORY_FRAMEGEN')) {
    $v = $fromFile['VICTORY_FRAMEGEN']
    if ($v -in '0', '1') { $FrameGen = [switch]($v -eq '1'); $fgFrom = 'file' }
}
$fgXFrom = 'default'
if ($fromFile.Contains('VICTORY_FRAMEGEN_X') -and -not $PSBoundParameters.ContainsKey('FrameGenX')) {
    $v = $fromFile['VICTORY_FRAMEGEN_X']
    if ($v -in '0', '2', '3', '4', '5', '6') { $FrameGenX = $v; $fgXFrom = 'file' }
} elseif ($PSBoundParameters.ContainsKey('FrameGenX')) {
    $fgXFrom = 'command line'
}
$texQualities = @('full', 'high', 'medium', 'low')
$texFrom = if ($PSBoundParameters.ContainsKey('TextureQuality')) { 'command line' } else { 'default' }
if ($fromFile.Contains('VICTORY_TEXTURE_QUALITY') -and -not $PSBoundParameters.ContainsKey('TextureQuality')) {
    $v = $fromFile['VICTORY_TEXTURE_QUALITY'].ToLowerInvariant()
    if ($v -in $texQualities) { $TextureQuality = $v; $texFrom = 'file' }
}
if (-not $TextureQuality) { $TextureQuality = 'full' }

$set = [ordered]@{
    VICTORY_GAME_DIR  = $Game
    VICTORY_CACHE_DIR = $Cache
    VICTORY_DATA_DIR  = $Data

    # The standing set of this fork's runs (dead no-op switches removed)
    VICTORY_JOIN_COPIES = '1'; VICTORY_REFRESH_ONCE = '1'; VICTORY_CARD_REHASH_RUNS = '1'
    VICTORY_WIDE_MERGE = '1'; VICTORY_FRAME_LOG = '1'; VICTORY_CARD_METER = '0'
    VICTORY_PIPELINE_WAIT_MS = '500'; VICTORY_ASYNC_SUBMIT = '1'; VICTORY_INDIRECT_WINDOW = '1'
    VICTORY_TEXTURE_NO_WAIT = '1'; VICTORY_WIDE_TEXTURES = '1'; VICTORY_LATE_WAIT_LISTS = '1024'

    # cool_fox's launcher set (without forcing Series S, VICTORY_THIN, or the keep-busy loop)
    VICTORY_RELAY = '2'; VICTORY_WIDE_BACK = '1'; VICTORY_RELAY_COPY = '1'; VICTORY_CARD_STEPS = '2'
    VICTORY_INDIRECT_BATCH = '2'; VICTORY_MAP_THREADS = '1'; VICTORY_CARD_AWAKE = '0'; VICTORY_SHOW_AFTER = '1'
    VICTORY_JOIN_PARTS = '8'; VICTORY_UPLOAD_AHEAD = '1'; VICTORY_CARD_BUFFERS_MIN_KB = '64'

    # Textures keep only the levels their views show (the base's default; cool_fox's launcher turned it off)
    VICTORY_LEVELS_ON_DEMAND = '0'

    # This fork's memory and upload switches
    VICTORY_POOL_DISCARD = '1'; VICTORY_FILL_TITLE = '1'; VICTORY_PARTIAL_DELTA = '1'; VICTORY_BAKE_DELTA = '1'
    VICTORY_MAP_LOCK_FINE = '1'; VICTORY_POOL_CAP = '1'

    # Draw set-up: table entries done earlier in a list are not done again; an aliased texture's copy follows its
    # source's writes within a list (a stale read in the base); R9G9B9E5 stand-in targets read alpha = 1
    VICTORY_TABLE_MEMO = '1'; VICTORY_LIST_ALIAS_EXACT = '1'; VICTORY_LIST_HOLD = '1'
    VICTORY_E5_ALPHA_ONE = '1'

    # Picture: the title's character bake waits up to 10 s for its textures (1.5 s by default), and a draw
    # waits up to 500 ms for a pipeline still being made (above) instead of being dropped after 20 ms
    VICTORY_BAKE_TEXTURES_MS = '10000'

    # Picture: the material-class depth plane is current before the title's tiling pass reads it (the base
    # gave it last frame's)
    VICTORY_PLANE_NOW = '1'

    # Picture: NaN/infinity on typed image and buffer stores become 0 / +-65504 (integer and loaded
    # bits are left as they are); colour exports are already guarded. Off with =0 (re-translates).
    VICTORY_NAN_GUARD_STORES = '1'

    # Freezes: the views of the title's batch page-mapping copies are mapped only when touched
    VICTORY_SOFT_VIEWS = 'copies'

    # Picture: pipelines with static samplers are made each run, not loaded from the saved library
    VICTORY_SAMPLERS_MADE = '1'

    # Draw set-up: only the table slots a program can read; texture-queue notes that change nothing skip its lock;
    # start descriptor heap sync at title submit so the round overlaps queue waiting
    VICTORY_TABLE_NAMED_ONLY = '1'; VICTORY_QUEUE_MARKS = '1'; VICTORY_HEAP_SYNC_AT_SUBMIT = '1'

    # Submit-thread flight waits, refresh spreading, card-copy tracking, and shared 64 KiB texture pages
    # (VICTORY_PAGE_MIGRATE stays off)
    VICTORY_FILL_FROM_PLACED = '1'; VICTORY_FILL_FROM_PLACED_OWN = '1'; VICTORY_PLACED_ORDER = '1'
    VICTORY_CARD_LISTS = '1'; VICTORY_CHUNK_FINAL = '1'
    VICTORY_PREPARE_WIDE = '1'; VICTORY_UNDER_FUSED = '1'
    VICTORY_PAGE_POOL = '1'
    VICTORY_METER_THREAD = '1'; VICTORY_MEMORY_MAP = '0'

    # System RAM trims & zero-copy heaps: faster staging reuse/packing, idle host lists let go, windows let go on unmap,
    # zero-copy private heaps (VICTORY_INPLACE=1).
    # VICTORY_POOL_INPLACE=0 keeps physical page-pool sections on SEC_RESERVE so WDDM does not pin the streaming pool
    # and VICTORY_POOL_DISCARD=1 continues returning freed pages to Windows physical RAM.
    # VICTORY_PORT_CONSTANTS=0 keeps the hot 174 MB 32-bit arena in local card VRAM (L0 port reads over PCIe cost ~60-120 ms/frame GPU time).
    # (VICTORY_WINDOW_KB=1024 / VICTORY_WINDOW_TAILS=1 / VICTORY_SEND_SPARE_MB=128 cost frame rate: left out)
    VICTORY_LIST_POOL_IDLE_S = '10'; VICTORY_STAGING_REST_MS = '250'; VICTORY_STAGING_PACK = '1'
    VICTORY_WINDOW_UNMAP = '1'
    VICTORY_INPLACE = '1'; VICTORY_POOL_INPLACE = '0'; VICTORY_PORT_CONSTANTS = '0'

    # Refresh contention: exact sub-range page refreshes, narrow write flushes, unchanged root arguments left out.
    # (VICTORY_GUARD_REST=15000 / VICTORY_BIND_SAME / VICTORY_LIST_BATCH cost frame rate: left out)
    VICTORY_REFRESH_PAGES = '1'; VICTORY_NARROW_WRITES = '1'
    VICTORY_BIND_FILTER = '1'

    # Wave64-on-Wave32 exact shader translation (NVIDIA 32-lane waves): fuse split whole-wave sections
    # (fixes split v_permlanex16_b32 sections), prefer exact paired 64-lane
    # lowering ahead of approximate 32-lane half-tile forms, and test loop limits at covered exits so
    # lanes reconverge before post-loop wave ops (fixes dark rectangular tiles on water)
    VICTORY_WHOLE_SECTIONS = '1'; VICTORY_WAVE_PAIRS_FIRST = '1'; VICTORY_LOOP_EXITS = '1'

    # Long-session RAM relief, submit-thread trims & PSO book (zero shader re-translation)
    VICTORY_ALLOCATOR_RENEW = '65536'; VICTORY_HEAP_PACK = '1'
    VICTORY_SEND_BY_RANGE = '1'; VICTORY_COPY_NO_READBACK = '1'; VICTORY_LOCK_SPLIT = '1'
    VICTORY_SPANS_QUICK = '1'; VICTORY_SWEEP_ASIDE = '1'
    VICTORY_PIPELINE_BOOK = '1'

    # Remap & worker trims (F11 / Alt+Enter toggles borderless fullscreen for Independent Flip).
    # Pre-allocating 4096 64 KiB card+shared buffers consumed 256 MB RAM + 256 MB VRAM with 0 taken at boot,
    # triggering 8 GB VRAM texture evictions; leave VICTORY_BUFFERS_AHEAD off by default.
    # Tier-2 physical RT aliasing only saved ~167 MB on Series S while causing tile corruption and heavy GPU aliasing-barrier flushes; keep off.
    # Keep default worker thread counts (8/6/4) rather than 12/8/6 to avoid guards-lock oversubscription on 16-CPU hosts.
    VICTORY_MAP_DEFER = '1'; VICTORY_REMAP_SAME = '1'
    VICTORY_DSTORAGE_WORKERS = 'physical'; VICTORY_KEEP_FREED = '0'
    VICTORY_BUFFERS_AHEAD = '0'; VICTORY_ALIAS_TARGETS = '0'
}
if (-not $NoHooks) {
    if ($Hooks) {
        # The memory hooks (buffers + GPU-only textures)
        $set.VICTORY_GPU_ONLY = '1'; $set.VICTORY_KNOWN_WRITES = '1'
    } else {
        # Default: buffer-copy write-filter hook only (leaves texture refreshes unchanged)
        $set.VICTORY_KNOWN_WRITES = '1'
    }
}
if (-not $RayTracing) {
    # Indirect bounce stand-in for dark interiors and nighttime when RT is off (keep capped leftover up to 2x; magenta/violet garbage is still filtered)
    $set.VICTORY_AMBIENT = '0.8'
    $set.VICTORY_AMBIENT_AIR = '1.5'
    $set.VICTORY_AMBIENT_LEFTOVER = '2'
    if (-not $NoProbeRays) { $set.VICTORY_PROBE_RAYS = '1' }
} else {
    $set.VICTORY_BVH_BUILDER = '1'
    # Cap BVH address arenas on card VRAM so 8 GB GPUs stay under DXGI budget (excess spills cleanly)
    $set.VICTORY_MEMORY_CARD_MB = '1536'
}
if (($DLSS -and $DLSS -ne 'off') -or $FrameGen) {
    # DLSS Super Resolution & Frame Generation through NVIDIA Streamline (loaded at run time from nvidia-sdk\, never
    # part of the repository). Runtime only: no shader is translated again for it.
    $set.VICTORY_STREAMLINE_DIR = Join-Path $root 'nvidia-sdk\Streamline\bin\x64'
    if ($DLSS -and $DLSS -ne 'off') {
        $set.VICTORY_DLSS_MODE = $DLSS
        if (-not (Test-Path -LiteralPath (Join-Path $set.VICTORY_STREAMLINE_DIR 'sl.interposer.dll') -PathType Leaf)) {
            Write-Warning "No NVIDIA DLSS files in $($set.VICTORY_STREAMLINE_DIR): run Get-NVIDIA-DLSS.cmd once. The game's own FSR upscales meanwhile."
        }
    }
    if ($FrameGen) {
        if (-not (Test-Path -LiteralPath (Join-Path $set.VICTORY_STREAMLINE_DIR 'sl.dlss_g.dll') -PathType Leaf) -or -not (Test-Path -LiteralPath (Join-Path $set.VICTORY_STREAMLINE_DIR 'nvngx_dlssg.dll') -PathType Leaf)) {
            Write-Warning "No NVIDIA Frame Generation files in $($set.VICTORY_STREAMLINE_DIR): run Get-NVIDIA-DLSS.cmd once."
        }
    }
    if ($Console -ne 'series-s') {
        Write-Warning 'DLSS is Series S only for now (-Console series-s): on Series X the game does not use its FSR path, so DLSS stays off.'
    }
}
if ($AutoStart) {
    $set.VICTORY_AUTO_INPUT = 'd>=15,rep(A,1,d<10),w3,d>=20,w1,rep(A,1,d>=35),w1.5,Down,w7,Down,w0.6,A,w1.5,A,w0.7,Down,w0.5,A,w0.7,Down,w0.5,A'
}
if ($Console -eq 'series-s') {
    # Series S + DLSS measured render-target/DLSS footprint is 1,516-1,818 MB; 768 MB under-reserved
    # on 8 GB cards and triggered HEAP_TEXTURES_FULL stalls. Reserve 1536 MB by default.
    # Override with -More @{ VICTORY_CARD_ROOM_FOR_TARGETS_MB = '768' }.
    $set.VICTORY_CARD_ROOM_FOR_TARGETS_MB = '1536'
}
# What the in-game menu saved (crates\victory-gpu\src\settings.rs): over the defaults above, under -More.
# (CONSOLE, RAY TRACING, DLSS MODE and SERIES S RENDER SIZE were already applied, above, so a flag can still win.)
foreach ($k in $fromFile.Keys) {
    if ($k -in 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR', 'VICTORY_SETTINGS_FILE', 'VICTORY_CONSOLE', 'VICTORY_RAY_TRACING', 'VICTORY_DLSS_MODE', 'VICTORY_DLSS_SIZE', 'VICTORY_FRAMEGEN', 'VICTORY_FRAMEGEN_X', 'VICTORY_TEXTURE_QUALITY') { continue }
    if ($fromFile[$k] -eq '') { $set.Remove($k) } else { $set[$k] = $fromFile[$k] }
}
$set.VICTORY_SETTINGS_FILE = $settingsFile
if ($dlssSizeFrom -eq 'file') { $set.VICTORY_DLSS_SIZE = $dlssSize }
foreach ($k in $More.Keys) { $set[$k] = [string]$More[$k] }
# The resolved console, ray tracing, DLSS mode, frame generation and texture quality, not the file's raw values.
$set.VICTORY_CONSOLE = $Console
$set.VICTORY_RAY_TRACING = if ($RayTracing) { '1' } else { '0' }
if ($DLSS) { $set.VICTORY_DLSS_MODE = $DLSS } else { $set.Remove('VICTORY_DLSS_MODE') }
$set.VICTORY_FRAMEGEN = if ($FrameGen) { '1' } else { '0' }
if ($FrameGenX) { $set.VICTORY_FRAMEGEN_X = $FrameGenX }
if ($TextureQuality -and $TextureQuality -ne 'full') { $set.VICTORY_TEXTURE_QUALITY = $TextureQuality } else { $set.Remove('VICTORY_TEXTURE_QUALITY') }
foreach ($k in $set.Keys) { Set-Item -Path "Env:$k" -Value $set[$k] }
if ($DryRun) {
    Write-Host "Settings file: $settingsFile ($(if (Test-Path -LiteralPath $settingsFile -PathType Leaf) { "$($fromFile.Count) keys" } else { 'not there' }))"
    Write-Host ("  console = {0}   [from {1}]" -f $Console, $consoleFrom)
    Write-Host ("  ray tracing = {0}   [from {1}]" -f $(if ($RayTracing) { 'on' } else { 'off' }), $rayFrom)
    Write-Host ("  DLSS mode = {0}   [from {1}]" -f $(if ($DLSS) { $DLSS } else { 'off' }), $dlssFrom)
    Write-Host ("  frame gen = {0} ({1}x)   [from {2}/{3}]" -f $(if ($FrameGen) { 'on' } else { 'off' }), $(if ($FrameGenX) { $FrameGenX } else { '2' }), $fgFrom, $fgXFrom)
    Write-Host ("  texture quality = {0}   [from {1}]" -f $TextureQuality, $texFrom)
    $sizeShown = if ($set.Contains('VICTORY_DLSS_SIZE')) { $set['VICTORY_DLSS_SIZE'] } else { 'game' }
    $sizeFromShown = if ($More.Contains('VICTORY_DLSS_SIZE')) { '-More' } else { $dlssSizeFrom }
    Write-Host ("  Series S render size = {0}   [from {1}]" -f $sizeShown, $sizeFromShown)
    $hooksMode = if ($set['VICTORY_GPU_ONLY'] -eq '1' -and $set['VICTORY_KNOWN_WRITES'] -eq '1') {
        'full (GPU_ONLY + KNOWN_WRITES)'
    } elseif ($set['VICTORY_KNOWN_WRITES'] -eq '1') {
        'known-writes (KNOWN_WRITES only)'
    } else {
        'off'
    }
    Write-Host ("  memory hooks = {0}" -f $hooksMode)
    foreach ($k in $fromFile.Keys) {
        $wins = switch ($k) {
            'VICTORY_CONSOLE' { $consoleFrom }
            'VICTORY_RAY_TRACING' { $rayFrom }
            'VICTORY_DLSS_MODE' { $dlssFrom }
            'VICTORY_DLSS_SIZE' { $sizeFromShown }
            'VICTORY_FRAMEGEN' { $fgFrom }
            'VICTORY_FRAMEGEN_X' { $fgXFrom }
            'VICTORY_TEXTURE_QUALITY' { $texFrom }
            default {
                if ($More.Contains($k)) { '-More' } elseif ($k -in 'VICTORY_GAME_DIR', 'VICTORY_CACHE_DIR', 'VICTORY_DATA_DIR') { 'ignored (launcher key)' } elseif ($fromFile[$k] -eq '') { 'file (unset)' } else { 'file' }
            }
        }
        Write-Host ("  {0} = {1}   [from file: '{2}'; wins: {3}]" -f $k, $(if ($set.Contains($k)) { $set[$k] } else { '(unset)' }), $fromFile[$k], $wins)
    }
    foreach ($k in 'VICTORY_TEXTURE_QUALITY', 'VICTORY_TEXTURE_BUDGET_MB', 'VICTORY_CARD_ROOM_FOR_TARGETS_MB', 'VICTORY_TEXTURE_ROOM_PERCENT', 'VICTORY_STAGING_REST_MS', 'VICTORY_STAGING_SPARE_BLOCKS', 'VICTORY_SEND_SPARE_MB', 'VICTORY_DSTORAGE_STAGING_MB', 'VICTORY_LIST_POOL_IDLE_S', 'VICTORY_MEMORY_CARD_MB', 'VICTORY_HEAP_PACK', 'VICTORY_COPY_NO_READBACK', 'VICTORY_BVH_BUILDER', 'VICTORY_AMBIENT', 'VICTORY_AMBIENT_LEFTOVER', 'VICTORY_DLSS_MODE', 'VICTORY_DLSS_SIZE', 'VICTORY_FRAMEGEN', 'VICTORY_FRAMEGEN_X', 'VICTORY_INPLACE', 'VICTORY_INPLACE_MB', 'VICTORY_POOL_INPLACE', 'VICTORY_PORT_CONSTANTS', 'VICTORY_BUFFERS_AHEAD', 'VICTORY_ALIAS_TARGETS', 'VICTORY_HEAP_SYNC_AT_SUBMIT', 'VICTORY_KNOWN_WRITES', 'VICTORY_GPU_ONLY') {
        Write-Host ("  effective {0} = {1}" -f $k, $(if ($set.Contains($k)) { $set[$k] } else { '(unset: the game default)' }))
    }
    exit 0
}

# Shaders translated ahead, when needed: the mark holds what the translations depend on that this script knows of
# (the build and the settings that change the translation). Separate marks for RT-off and RT-on let all launchers
# switch without re-scanning shaders.
$rpf = Join-Path $Game 'shaders.rpf'
$mark = Join-Path $Cache $(if ($RayTracing) { 'scarlett-shaders-ahead-rt.txt' } else { 'scarlett-shaders-ahead.txt' })
$built = Get-Item -LiteralPath $Victory
$stamp = '{0}|{1}|{2}|probe={3}|rays={4}|whole={5}|pairs={6}|loopexits={7}|nanguards={8}|nvfix={9}' -f $built.Length, $built.LastWriteTimeUtc.Ticks, $Build, $set['VICTORY_PROBE_RAYS'], $set['VICTORY_BVH_BUILDER'], $set['VICTORY_WHOLE_SECTIONS'], $set['VICTORY_WAVE_PAIRS_FIRST'], $set['VICTORY_LOOP_EXITS'], $set['VICTORY_NAN_GUARD_STORES'], '1'
$have = if (Test-Path -LiteralPath $mark) { Get-Content -LiteralPath $mark -TotalCount 1 } else { '' }
if (-not $NoPrecompile -and $have -ne $stamp) {
    if (Test-Path -LiteralPath $rpf -PathType Leaf) {
        Write-Host 'Translating the game''s shaders ahead (needed once per build and setting; a few minutes)...'
        & $Victory shaders $rpf
        if ($LASTEXITCODE -eq 0) {
            Set-Content -LiteralPath $mark -Value $stamp -Encoding utf8
        } else {
            Write-Warning 'Translating ahead failed; the shaders will be translated while playing instead.'
        }
    } else {
        Write-Warning "No shaders.rpf in ${Game}: the shaders will be translated while playing."
    }
}
if ($OnlyPrecompile) { exit 0 }

if (-not $env:VICTORY_LOG_FILE) {
    $logDir = Join-Path $root 'logs'
    New-Item -ItemType Directory -Force -Path $logDir | Out-Null
    $modeTag = if ($RayTracing) { "$Console-rt" } else { $Console }
    if ($set.Contains('VICTORY_DLSS_MODE')) { $modeTag = "$modeTag-dlss-$($set['VICTORY_DLSS_MODE'])" }
    $logFile = Join-Path $logDir ("run-{0}-{1}.log" -f $modeTag, (Get-Date -Format 'yyyyMMdd-HHmmss'))
    $env:VICTORY_LOG_FILE = $logFile
}
$consoleLabel = if ($Console -eq 'series-s') { 'Series S' } else { 'Series X' }
Write-Host ("{0} mode, {1} build, ray tracing {2}, textures {3}, memory hooks {4}, DLSS {5}, frame gen {6}" -f $consoleLabel, $Build, $(if ($RayTracing) { 'on' } else { 'off' }), $TextureQuality, $(if ($Hooks -and -not $NoHooks) { 'on' } else { 'off' }), $(if ($set.Contains('VICTORY_DLSS_MODE')) { $set['VICTORY_DLSS_MODE'] } else { 'off' }), $(if ($FrameGen) { "{0}x" -f $(if ($FrameGenX) { $FrameGenX } else { '2' }) } else { 'off' }))
Write-Host "Cache: $Cache"
Write-Host "Saves: $Data"
Write-Host "Log:   $($env:VICTORY_LOG_FILE)"
& $Victory run $exe --console $Console --execute
exit $LASTEXITCODE
