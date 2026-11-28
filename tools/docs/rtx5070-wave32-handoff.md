# Session Handoff & Live Telemetry Ledger: 8 GB VRAM + Wave32 (RTX 5070 Laptop, 32 GB RAM)

Updated: 2026-11-28 | Branch: `scarlett-fox` (building on `f3469af` + `9b14041`)

A/B in progress (Series S launcher only, local, not pushed): `VICTORY_CARD_ROOM_FOR_TARGETS_MB=768` (code default is a flat 3,072 MB) to test whether a smaller render-target VRAM reserve reduces interior texture pop-in.

## 1. Target Hardware & Environment
- **GPU:** NVIDIA GeForce RTX 5070 Laptop GPU (`8 GB` VRAM, DXGI local budget `7,123 MB`, shared budget `15,253 MB`, Wave32 `min=32 max=32`, driver `621.24`)
- **System RAM:** `32,042 MB` (~32 GB)
- **Launchers:** One player launcher, `Play-Scarlett.cmd` (`scripts/play-scarlett.ps1`), default `-Console series-s` with the 768 MB render-target reserve. Console, ray tracing, DLSS mode and Series S render size come from the F1 menu (`%LOCALAPPDATA%\victory\victory-settings.txt`); an explicit flag still wins. Older `Play-Scarlett-*.cmd` shortcuts live in `scripts/dev/`. Diagnostics build with precompiled warm shader cache (`25,689` shaders translated, `200` unsupported containers, zero validation errors) and `F11` / `Alt+Enter` borderless fullscreen toggle.

---

## 2. Work Completed & Pushed (`f3469af`)
1. **NVIDIA Wave32 Dark Water Tile Fix (`crates/victory-shader/src/emit/lower.rs`):**
   - Ported `VICTORY_LOOP_EXITS` (`LimitExits`, adapted from `darkworldhm/victory-fork-darkworldhm@08fdf0b47` and `demoz53/victory-fork@ec51e9045`, default ON unless `VICTORY_LOOP_EXITS=0`).
   - Moves Wave64 compute iteration-limit tests (`LOOP_LIMIT`) out of plain-jump latches (`abort_block`) onto natural `LaneExit::Branch` exits so Wave32 lanes reconverge before post-loop wave operations (ballots / slot numbering), removing dark rectangular tile artifacts on water.
   - Unit tests added: `only_latches_reached_through_a_loop_exit_lose_their_abort`, `an_endless_loop_keeps_its_iteration_limit_in_the_latch`. (`victory-shader --lib`: `311 passed; 0 failed`.)
2. **Low-VRAM Card Buffer Scaling (`crates/victory-gpu/src/shadow.rs`):**
   - `default_card_limits_mb` on `<= 12 GiB` DXGI local budgets scales to `1 MiB` min and `18%` of budget clamped to `[512, 2048]` MiB (`1,282 MiB` on a `7,123 MiB` budget).
   - Clamps `VICTORY_CARD_BUFFERS_MIN_KB < 1024` back to `1 MiB` when `max_bytes < 1536 MiB` (unless `VICTORY_CARD_BUFFERS_MB` is explicitly set) so small boot buffers do not exhaust the card buffer budget.
3. **Suffix Refresh Coalescing (`crates/victory-gpu/src/host.rs`):**
   - Added `Deferred::refreshed_tails` to coalesce overlapping same-end suffix `Step::Refresh` ranges in place within a list segment; cleared on `title_written` and per-shadow on `defer_gpu_write`. (`victory-gpu --lib host::`: `84 passed; 0 failed`.)
4. **Launcher & Precompile Config (`scripts/play-scarlett.ps1`, `Play-Scarlett.cmd`):**
   - Added `-Console series-x|series-s`, stale `.old` binary cleanup, and precompile stamp tracking `whole`, `pairs`, `loopexits`.
   - **Active switches:** `VICTORY_FILL_FROM_PLACED=1`, `VICTORY_PLACED_ORDER=1`, `VICTORY_CARD_LISTS=1`, `VICTORY_CHUNK_FINAL=1`, `VICTORY_PREPARE_WIDE=1`, `VICTORY_UNDER_FUSED=1`, `VICTORY_PAGE_POOL=1`, `VICTORY_METER_THREAD=1`, `VICTORY_MEMORY_MAP=0`, `VICTORY_LIST_POOL_IDLE_S=10`, `VICTORY_STAGING_REST_MS=250`, `VICTORY_STAGING_PACK=1`, `VICTORY_WINDOW_UNMAP=1`, `VICTORY_REFRESH_PAGES=1`, `VICTORY_NARROW_WRITES=1`, `VICTORY_BIND_FILTER=1`, `VICTORY_WHOLE_SECTIONS=1`, `VICTORY_WAVE_PAIRS_FIRST=1`, `VICTORY_LOOP_EXITS=1`.
   - **Tested & intentionally left OFF (regressed FPS or caused visual artifacts):** `VICTORY_GUARD_REST=15000`, `VICTORY_WINDOW_KB=1024`, `VICTORY_WINDOW_TAILS=1`, `VICTORY_SEND_SPARE_MB=128`, `VICTORY_BIND_SAME=1`, `VICTORY_LIST_BATCH=1`, `VICTORY_RT_RESOLVE=1` (with BVH off), and `VICTORY_PAGE_MIGRATE` (never enable).

---

## 3. Live Telemetry Progression (`--console series-s`, Open World)

| Phase / Runtime | Draws / Frame | Frame Time (FPS) | GPU Title Lists | Card Idle Behind Submit | Submit `preparing` | `waiting for the card` | Local VRAM Used / Budget | Shared GPU Used | Free System RAM |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| ~5 min (coastal opening) | ~3,533 | `57.3–61.0 ms` (`16.4–17.4 FPS`) | — | — | — | `1.6–12.0 ms` (guards) | — | — | `3,540 MB` |
| ~15 min (`905 s`, dense scene) | `4,369–7,231` | usual `109–113 ms`, median `112 ms` (~`9.0 FPS`) | `50.9–60.2 ms` | `44.7–50.4 ms` | `79.8–87.8 ms` | `0.0 ms` | `6,184–6,211 / 7,123 MB` | `5,004–5,315 MB` | `1,219–1,855 MB` |
| ~28 min (`1,676 s`, frame `17,972`, pre-`9b14041`) | `5,699–7,215` | 5s median `117 ms` (`105–160 ms`), usual `123 ms` (~`8.1–9.5 FPS`) | `60.3 ms` (`54.0–98.5 ms`) | `60.7 ms` | `98.5 ms` | `0.1 ms` | `6,448–6,460 / 7,123 MB` | `5,856–6,026 MB` | `800–1,301 MB` (`95–96%` load) |
| Post-`9b14041` dense open-world (`085811` run) | `9,286–10,982` | 5s median `95–99 ms` (`83–217 ms`, `10.1–10.2 FPS`) | `60.2–61.9 ms` | — | `65.6–71.4 ms` | `0.0 ms` | — | — | — |
| Post-`9b14041` session (`095916` run) | `5,434–7,990` | `83.9–124.0 ms` (`11.9 FPS` at `5,434`, `8.1 FPS` at `7,990`) | `60.7 ms` | `27.5–29.6 ms` | `62.4–92.7 ms` (`68.6 ms` avg tail) | `0.0–0.7 ms` | `5,723 MB` net (`7,154` alloc / `7,027 MB` cap) | — | `955 MB` (list delta `-1,159 MB`) |

### Post-`9b14041` Verified Gains & Remaining Bottlenecks
1. **CPU Submit & GPU Idle Halved Behind `P2–P4`:**
   - Even at `5,434–10,982` draws/frame, `submit thread: preparing` fell from `98.5 ms` to `62.4–71.4 ms` (`copies in card's memory` `14.6 -> 8.3–9.0 ms`, `texture refreshes` `22.6 -> 9.9 ms`, `refreshes` `35.7 -> 26.6 ms`).
   - `card idle behind us` fell by more than half: `60.7 ms -> 27.5–29.6 ms`.
   - `VICTORY_ALLOCATOR_RENEW=512` turned host-list private-byte growth negative (`-1,159 MB`, `host lists idle: 0`), and `VICTORY_HEAP_PACK=1` freed `4,400` copies (`137 MB`) from sparse heaps.
2. **Next Wave Applied (`scarlett-fox` after `0abf001`):**
   - `watch::ask_ahead` (`crates/victory-gpu/src/watch.rs`): checks `ranges.len() < 2 || journal().kept` before filtering, allocating, and unstable-sorting ~10,000 ranges when `VICTORY_ASK_ONCE=1` already holds the submission's asking.
   - `VICTORY_SYNC_SIMD` (`crates/victory-gpu/src/descriptor/host.rs`, default ON unless `=0`): AVX2 32-byte load/compare/store fast path in `changed_records` for descriptor heap record scanning.
   - `VICTORY_MAP_DEFER=1`, `VICTORY_REMAP_SAME=1`, `VICTORY_DSTORAGE_WORKERS=physical`, `VICTORY_KEEP_FREED=0` enabled in `scripts/play-scarlett.ps1`.
   - `F11` / `Alt+Enter` borderless fullscreen toggle (`VICTORY_FULLSCREEN_KEY`, default ON unless `=0`) in `crates/victory-gpu/src/shell.rs`, `crates/victory-hle/src/modules/lifecycle.rs`, and `crates/victory-gpu/src/host.rs` to allow Windows Independent Flip without disturbing the default windowed start.
   - Offline PSO cache warming via `victory.exe warm --used` against `known-pipelines.bin` (`3,744` drawn pipelines of `83,596` known warmed in `646 s`; `0` failed/`0` crashed, median `152.6 ms`, p90 `3,729 ms`, max `40,061 ms`, `6,069 s` CPU compiler work saved).
3. **D3D12.X Vtable & 5-Shader Audit (`2026-10` GDKX Reference Verification):**
   - **Live unimplemented COM slot warnings fixed:**
     - `pipeline state` `0x58` (`GetInformationX`, called by FSR upscaler pass setup with `SCRATCH_SIZE_PER_WAVE_IN_UNITS_OF_256DW`): returns a static 4-byte zero `ID3DBlob` (`S_OK`), and `0x60` (`SetOptionX`) returns `S_OK`.
     - `command list` `0x1a8` / `0x1b0` (`ClearUnorderedAccessViewUint` / `ClearUnorderedAccessViewFloat`, called by FSR upscaler clear passes): implemented via `Host::uav_cpu_slot` + `descriptor::clear_uav` + `list::clear_uav` (with `list::thin` snapshot/replay parity) instead of silently dropping UAV clears; void `0x1b8`–`0x1d0` (`DiscardResource`, `SetMarker`, `BeginEvent`, `EndEvent`) and `0x1d8`/`0x1e0` (`InsertGpuMarker`/`InsertTimingMarker` on newer lists) wired to `ignored_state`.
     - `command queue` `0xb8` / `0xc0` (`SuspendX` / `ResumeX`) and void `0xd0`/`0xd8` (`InvalidateGraphicsTLBX` / `KickoffX`) wired cleanly.
   - **5 unsupported `a descriptor read only as data` shaders:** Verified with `VICTORY_DESC_WHY=1` — all 5 dynamically index `RootType::ResourceHeap` (`s_load_dwordx4`, dynamic lane index) to read raw buffer addresses (ray-tracing/BVH walk) and had **0 binds across all recorded playtest sessions**, so `victory-shader` was left untouched to keep all `25,689` cached shaders and `3,744` warmed PSOs valid.
4. **Interior/Eye Visual Fixes, Dual RT Launchers & P1 CPU/Reset Optimizations (`scarlett-fox`):**
   - **Visual fixes:** Enabled `VICTORY_AMBIENT=0.8` + `VICTORY_AMBIENT_AIR=1.5` (RT off only; auto-disabled if `builder_runs()`) paired with `VICTORY_AMBIENT_LEFTOVER=drop` (default when active, in `crates/victory-gpu/src/ambient.rs`) so stale unlit probe hues do not tint indoor walls or skin magenta; enabled `VICTORY_E5_ALPHA_ONE=1` (always ON, zero PSO invalidation) and added opt-in `VICTORY_E5_TARGETS=r11g11b10|r16g16b16a16` (`crates/victory-gpu/src/resource.rs`, default `r16g16b16a16`) to fix transparent/glowing character eyes from `R9G9B9E5` stand-ins; ported `#927` half-view fresh-table sizing (`fresh_table_len` + `named_need_with_half` in `crates/victory-gpu/src/draw.rs`).
   - **Four launchers & dual shader stamps:** originally `Play-Scarlett.cmd` (Series X, RT Off), `Play-Scarlett-RT.cmd` (Series X, RT On), `Play-Scarlett-SeriesS.cmd` (Series S, RT Off), `Play-Scarlett-SeriesS-RT.cmd` (Series S, RT On). Those named shortcuts now live in `scripts/dev/`; the player launcher is `Play-Scarlett.cmd` plus the F1 menu. Dual shader stamps `scarlett-shaders-ahead.txt` and `scarlett-shaders-ahead-rt.txt` in `scripts/play-scarlett.ps1`, plus `VICTORY_MEMORY_CARD_MB=1536` under `-RayTracing` to protect 8 GB VRAM budgets, are unchanged.
   - **P1 CPU/submit optimizations (zero shader/PSO invalidation):** Fixed per-frame `CreateCommandAllocator` churn in `HostList::reset` (`crates/victory-gpu/src/host.rs` cumulative call tracking + default `VICTORY_ALLOCATOR_RENEW=65536`, eliminating the `+15–25 ms/frame` reset spike seen with `512`); turned off per-submission `VICTORY_CARD_METER=0` timestamp command-list pairs (`44–80` fewer host command lists/frame); added `VICTORY_SPANS_QUICK` lock-free bounds skip (`PlacedSpans` in `crates/victory-gpu/src/descriptor/host.rs`) and `VICTORY_SWEEP_ASIDE` background `victory-sweep` worker (`crates/victory-gpu/src/host.rs`); pruned 7 verified-unused env vars from `scripts/play-scarlett.ps1`.
   - **Live log tee & RT observation:** Added `VICTORY_LOG_FILE` tee writer in `crates/victory-core/src/logging.rs` wired by `scripts/play-scarlett.ps1` into `logs/run-<mode>-<timestamp>.log` for all double-clicked `.cmd` sessions; confirmed Series S RT-on shows the expected experimental dynamic BVH hair/head bounding box artifact and `~556 ms` (`1.8 FPS`) software traversal/copy cost (`docs/fork-ray-tracing.md`, `tools/docs/rt-parked-T.md`), so RT-off launchers remain primary for smooth play.

---

## 4. Prioritized Next-Step Roadmap
*(Cross-referenced with `tools/docs/perf-research-forks.md`, `tools/docs/freeze-analysis.md`, and `tools/docs/memory-audit.md`)*

- **P1 — Eliminate Shared-Memory Window Copies & `preparing` Refreshes (`35.7 ms` refreshes + `3.4 GB` windows):**
  - Note: `VICTORY_INPLACE=1` cannot safely run alone with `late_stage() == 3` (`VICTORY_RELAY=1` default) because shader UAV writes to in-place buffers are not tracked in `Flight` ranges, and `OpenExistingHeapFromAddress1` turns down `Cover != None` page-pool windows anyway while locking untouched private pages into RAM. It should be evaluated together with the late-wait safety guard + `VICTORY_PORT_CONSTANTS=1` (`tools/docs/perf-research-forks.md` #1, 32-bit `185 MB` graphics heap in place) and `VICTORY_POOL_INPLACE` (`perf-research-forks.md` #2, `SEC_COMMIT` sections + `VICTORY_INPLACE_MB` cap).
- **P2 — Reclaim Never-Reset Command Allocators & Protect Free RAM (`800 MB` floor at 28 min):**
  - *Implemented on `scarlett-fox`:* `VICTORY_ALLOCATOR_RENEW=512` (`crates/victory-gpu/src/host.rs`, `draw.rs`, default `512` on `<= 32 GB` hosts) + `VICTORY_HEAP_PACK=1` (`scripts/play-scarlett.ps1`).
- **P3 — Trim Submit-Thread Card-Copy & Lock Contention (`14.6 ms` card copies):**
  - *Implemented on `scarlett-fox`:* `VICTORY_SEND_BY_RANGE=1` (`shadow.rs`), `VICTORY_COPY_NO_READBACK=1` (`host.rs`, `host/place.rs`), and `VICTORY_LOCK_SPLIT=1` (`descriptor/host.rs` `Made::LOCKS=16384`, `host.rs` 16-shard `RETIRED`).
- **P4 — Remove First-Encounter PSO Compilation Stutters (`128–431 ms` spikes):**
  - *Enabled in `scripts/play-scarlett.ps1`:* `VICTORY_PIPELINE_BOOK=1` (`crates/victory-gpu/src/pipeline/known.rs`) to record `known-pipelines.bin`; run `victory.exe warm --used` after sessions to pre-warm D3D12 PSO cache.
- **P5 — Optional UX Enhancement for Driver Frame Generation (NVIDIA Smooth Motion):**
  - `crates/victory-gpu/src/host.rs` creates a bordered windowed `DXGI_SWAP_EFFECT_FLIP_DISCARD` swapchain without borderless fullscreen or `VS_VERSIONINFO`, preventing Windows Independent Flip & NVIDIA App auto-detection. Adding `F11` / `Alt+Enter` borderless fullscreen + `ALLOW_TEARING` makes driver Smooth Motion / LSFG cleaner.

---

## 5. Build, Policy & Safety Checklist for Next Model / Agent
- **Pinned Rust:** `1.98.1` (`x86_64-pc-windows-msvc`), build with `cargo build --profile diag -p victory --features diagnostics --locked` (rename `target\diag\victory.exe` -> `.old` first if the game is running).
- **Asset Policy (`docs/asset-policy.md`):** Never paste game symbols, hashes, addresses, binaries, or screenshots into repo/issues/PRs. Always run `cargo xtask policy --staged` before committing.
- **Shader cache note:** Do not use text editors on `crates/victory-gpu/src/shader_cache.rs` (contains NUL bytes); `crates/victory-shader/build.rs` auto-tracks `"VICTORY_*"` switch strings via `translation_fingerprint()`.

---

## 6. Settings store for the F1 menu (Perf Dev, local commit; menu drawing is Shader Dev's)
- **What:** `crates/victory-gpu/src/settings.rs` (`pub mod settings`, not diag-gated). `items()` = `perf_items()` + `picture_items()` (empty hook for Shader Dev). `get`, `set` (saves at once, pokes the atomic for live items), `settings_path`, `restart_required`, `warning`, and `MENU_OPEN` (for the input swallow).
- **File:** `%LOCALAPPDATA%\victory\victory-settings.txt` (override: `VICTORY_SETTINGS_FILE`), `KEY=value` lines; `set` merges, an empty value removes the key. Only `scripts/play-scarlett.ps1` reads it (defaults < file < `-More`; `-DryRun` prints what wins). The running game never reads it back, so nothing changes until something calls `set()`.
- **Live now:** `VICTORY_CARD_ROOM_FOR_TARGETS_MB` and `VICTORY_TEXTURE_ROOM_PERCENT` (`resource.rs`: `OnceLock` -> atomics, same env defaults and clamps; `set_targets_room_mb`, `set_room_percent`). **Restart-only (saved, applied next start):** P2-P4 six (`ALLOCATOR_RENEW`, `HEAP_PACK`, `SEND_BY_RANGE`, `COPY_NO_READBACK`, `LOCK_SPLIT`, `PIPELINE_BOOK`), `TEXTURE_NO_WAIT`, `ASYNC_SUBMIT`, `JOIN_PARTS`, `FRAME_LOG`. Warnings: `COPY_NO_READBACK=1` can blotch Jason's skin; `HEAP_PACK=0` roughly doubles interior pop-in. Not offered: the rejected knobs (`TEXTURE_RAM_CAPS=0`, `VRAM_RAW_PCT`, `UNMAP_EXACT`, `PAGE_MIGRATE`) and frame generation.
- **Console default:** `scripts/play-scarlett.ps1` `-Console` defaults to `series-s`. The only player launcher is `Play-Scarlett.cmd` (settings from the F1 menu). `-NoRayTracing` (or `-RayTracing:$false`) forces ray tracing off over a saved `VICTORY_RAY_TRACING=1`. An explicit `-DLSS` wins over a saved `VICTORY_DLSS_MODE`.
- **Not live, and why:** everything else is a `OnceLock` read once (see the 2026-11-28 survey); `std::env::set_var` would silently do nothing for them, so the store never uses it.
- **Tests:** 6 new in `settings::tests`. `cargo test -p victory-gpu --lib`: baseline 406 pass / 3 fail (`hlehooks::tests::unmapped_is_counted_and_passed_on` in the full run only, `indirect::tests::host_list_budget_starts_empty_at_each_submission`, `indirect::tests::warp_batch_charges_every_execution`); with the store 412 pass / the same 3 fail.
