# DLSS Super Resolution (Series S, opt-in)

NVIDIA DLSS Super Resolution can take the place of the game's own FSR upscaling. It is **off by default** and
works on the **Series S** profile, with the game's ray tracing off or on (`-RayTracing`). Ported from
trustno1-coder/VIctory-NVIDIA (GPL-3.0-or-later): Super Resolution only, with no frame generation, no swap
chain proxy and no image patch.

## Enabling it

1. Once: run `Get-NVIDIA-DLSS.cmd`. It downloads `sl.interposer.dll`, `sl.common.dll`, `sl.dlss.dll` and
   `nvngx_dlss.dll`, plus their licences, from NVIDIA's own Streamline release (v2.14.16) into `nvidia-sdk\`.
   That folder is git-ignored, and NVIDIA's files are never committed.
2. Start the game with one of these:
   - `Play-Scarlett-SeriesS-DLSS.cmd` (ray tracing off) or `Play-Scarlett-SeriesS-RT-DLSS.cmd` (ray tracing
     on). Both use DLSS quality.
   - `scripts\play-scarlett.ps1 -Console series-s -DLSS quality` (add `-RayTracing` for ray tracing on). The
     modes are `dlaa`, `quality`, `balanced`, `performance` and `ultraperformance`.

The overlay (Insert) shows `DLSS ON <mode used>  <render> > <output>`. When DLSS is off it shows why.

## How it works

- The game's imports of `amd_fidelityfx_loader_xbox.dll` go through `victory-hle`'s `modules::fidelityfx`.
  Every call goes to the game's own DLL except an upscale `ffxDispatch` (type `0x10001`), which
  `victory-gpu`'s `streamline` records as `slEvaluateFeature` at the same place in the game's command list.
  It uses the same colour, depth, motion vectors, exposure and reactive mask, and writes the same output.
  The game's own FidelityFX context stays alive, and it upscales any frame DLSS does not take.
- All inputs come from that dispatch: jitter, motion-vector scale (the game's motion vectors are in render
  pixels), near and far planes, vertical field of view, reset, and the context's flags (HDR, inverted depth,
  auto exposure, jittered or display-sized motion vectors). The ray-tracing switch changes none of this. The
  game passes no camera matrices, so a projection is built from the field of view (Super Resolution reads none).
- The game picks its own render size; there is no image patch in this build. The DLSS mode used is the one
  whose optimal render size holds the game's (Series S 1280x720 into 1920x1080 is quality). The asked mode is
  logged, and the overlay says what runs and what was asked ("DLSS QUALITY (GAME RENDERS 720P, ASKED PERF)"). So on
  Series S without the image patch every mode but off runs as quality; the F1 row says so under it.
- The host device is handed to Streamline (`slSetD3DDevice`). The device, its queue and our swap chain stay
  ours: nothing of D3D12 or DXGI is hooked or proxied, and the present, the overlay and F11 are unchanged.
- `sl.interposer.dll` is loaded only after an offline Authenticode check that its signer is NVIDIA
  Corporation. Streamline itself then checks its plugins' signatures.

## Fallback (the game's own FSR, with the reason in the log and the overlay)

DLSS falls back to the game's own FSR in any of these cases:

- the files are missing;
- the signature is not NVIDIA's;
- the GPU or driver does not support DLSS;
- the device hand-over fails;
- `VICTORY_THIN=1` is on;
- an upscale has a texture DLSS cannot take;
- the driver refuses nearly every evaluation. This happens with the NVIDIA App's DLSS override; turn that off
  for `victory.exe`.

On Series X the game does not use its FSR path, so DLSS stays off there.

## Switches (runtime only; none is read by the shader translator, so the shader cache is unaffected)

| Variable | Default | What |
|---|---|---|
| `VICTORY_DLSS_MODE` | unset (off) | `dlaa`, `quality`, `balanced`, `performance`, `ultraperformance`; `off` or `0` is off |
| `VICTORY_DLSS_PRESET` | `default` | `e`, `f`, `j`, `k`, `l`, `m`: the DLSS model |
| `VICTORY_STREAMLINE_DIR` | `nvidia-sdk\Streamline\bin\x64` | where `sl.interposer.dll` is |
| `VICTORY_DLSS_JITTER`, `VICTORY_DLSS_MV` | `1,1` | sign or scale fixes, `x,y` |
| `VICTORY_DLSS_REACTIVE` | on | `0`: the game's reactive mask is not given to DLSS |
| `VICTORY_STREAMLINE_LOG` | none | a folder for Streamline's own verbose log |

## What to look for

- Log: `Streamline: NVIDIA's signature checked`, `DLSS Super Resolution is supported`, `the host device is
  handed over`, `FidelityFX: the title's import goes through ours`, then `DLSS: upscaling recorded in place
  of the title's FidelityFX` with the render and output sizes and the mode.
- Motion: turn the camera past poles and door frames. Edges should stay single, with no trails. If they double
  or smear, try `VICTORY_DLSS_MV=-1,1` or `1,-1`.
- Standing still on fine detail (wires, signs): the picture should settle sharp within a second. If it crawls,
  try `VICTORY_DLSS_JITTER=-1,1`.
- Ray tracing on: noisy ray-traced reflections and shadows go through DLSS's temporal accumulation (Ray
  Reconstruction is not used), so expect some shimmer or slow ghosting on reflective surfaces. That is a
  known limit, not a fault of the hook.

## The F1 menu (diagnostics builds)

`F1` shows and hides the settings menu (`crates/victory-gpu/src/host/menu.rs`, the rows from
`settings::items()`), drawn in the middle of the picture. Up/Down pick a row, Left/Right/Enter change it,
Delete (or Backspace) resets the row to the launcher's value, Esc or F1 closes. `F11` and `Insert` are not
taken. While it is open the title gets no keyboard (`gameinput.rs`, through `settings::MENU_OPEN`) and no
stand-in pad from it; a real gamepad still works. The DLSS rows are under PICTURE:

| Row | Variable | When it applies |
|---|---|---|
| DLSS MODE | `VICTORY_DLSS_MODE` (off, dlaa, quality, balanced, performance, ultraperformance) | next start `[R]` |
| DLSS MODEL | `VICTORY_DLSS_PRESET` (default, k, j, m, l, e, f) | next start `[R]` |
| DLSS TAKES THE UPSCALE | `VICTORY_DLSS_ACTIVE` (1, 0) | at once: 0 gives the upscale back to the game's FSR; 1 takes it with a fresh history |
| STATISTICS OVERLAY | `VICTORY_OVERLAY` (1, 0) | at once (what `Insert` does) |

Changes are saved to `%LOCALAPPDATA%\victory\victory-settings.txt`, which `scripts\play-scarlett.ps1` applies
over its defaults at every start. The DLSS mode needs a restart because Streamline is loaded before the device
exists. A saved DLSS mode works without `-DLSS`: the NVIDIA files are looked for in `nvidia-sdk\` of the
current folder, then of the repository `victory.exe` sits in (`target\diag\victory.exe`). There is no render
size row: without the image patch the title keeps its own render size on Series S.