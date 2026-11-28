//! The Series S scene at the DLSS mode's size (opt-in: `VICTORY_DLSS_SIZE=dlss`, the F1 menu's
//! SERIES S RENDER SIZE row). Stock, the Series S title renders 1280x720 and upscales to
//! 1920x1080 through its FidelityFX path, so every DLSS mode runs as quality. With this, the
//! title's image is patched before it is mapped so that its FidelityFX path renders at the
//! mode's share of 1920x1080: DLAA 1920x1080, balanced 1113x626, performance 960x540
//! (ultra performance is held at 540: nothing smaller is made). Quality is the game's own
//! 720p: nothing is patched for it.
//!
//! Only with DLSS taking the upscale: the title's own FidelityFX below 720p stopped the game at
//! its start (0xc0000094, a division by zero in the title). So it is patched only on Series S,
//! only when Streamline loaded with DLSS, and only for the one retail build whose bytes it was
//! made for, each place checked against the hash of its stock bytes first (nothing is written
//! if one differs; the game then runs stock). The patched copy goes to a cache folder of its
//! own per mode (under the cache folder, `images/series-s-<mode>`), never to the repository;
//! no bytes of the title are kept here, only hashes.
//!
//! Ported from trustno1-coder's VIctory-NVIDIA fork (`apps/victory/src/native_1440p.rs`,
//! `prepare_upscaler`, commit 63b902f), which has it from DexNom's fork (DexNom/VIctory,
//! `apps/victory/src/native_1440p.rs`, `prepare_fsr_4k`), GPL-3.0-or-later as this repository.

use anyhow::{Context, Result, ensure};
use victory_hle::streamline::plan::Mode;
use victory_loader::PreparedImage;

/// The retail build (1.0.2.1) the places below are known in: BLAKE3 of the whole executable.
pub(super) const RETAIL_BUILD: &str =
    "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The title's renderer selection: `mov eax, 6; cmovne eax, ecx` (its own temporal pass, or
/// with the upscaler there the FidelityFX path, 7).
const RENDERER_SELECTION: u32 = 0x007e_9421;
const STOCK_RENDERER_SELECTION: &str =
    "f0633abf37df17124108b1e37be64645bd4b2412b0524c2f89334f22bd948464";
/// The FidelityFX path's render size: the console check's result (Series S) is noted as the
/// FidelityFX quality mode and picks the scaled branch, whose scale multiplies the output.
const UPSCALER_SIZING: u32 = 0x028e_f69a;
const STOCK_UPSCALER_SIZING: &str =
    "2ae2ac102d12ca003cb218413ef018e4dba68fc2003654a30c1743e13a820ffd";
/// The native branch's load of 1.0, and the scaled branch's load of the scale.
const NATIVE_LOAD: u32 = 0x028e_f6a8;
const STOCK_NATIVE_LOAD: &str = "2579c24601d173b086a8136edf54ffd82720e6bf186f9139274bb09a45ddadf5";
const SCALED_LOAD: u32 = 0x028e_f6b2;
const STOCK_SCALED_LOAD: &str = "e218882c95d2e16163a409d55b3451519414eb87c4d6220785dc09852d4e14f4";
/// The scale the scaled branch loads (shared with other code: checked, not written).
const UPSCALER_SCALE: u32 = 0x0615_d95c;
/// The title's temporal scene scale (stock 2/3), set to the same scale as the stock image pairs them.
const TEMPORAL_SCALE: u32 = 0x028f_1e7e;

/// The smallest scene height made (the fork's 540; below it nothing was tried).
pub(super) const LOWEST_HEIGHT: u32 = 540;
/// The Series S output the scene is a share of.
pub(super) const OUTPUT: [u32; 2] = [1920, 1080];

/// Whether the opt-in is set (`VICTORY_DLSS_SIZE=dlss`; the menu's SERIES S RENDER SIZE row).
pub(super) fn asked() -> bool {
    std::env::var("VICTORY_DLSS_SIZE").is_ok_and(|v| v.trim().eq_ignore_ascii_case("dlss"))
}

/// The mode the scene is patched to, or why it stays stock. `dlss`: the DLSS mode, when
/// Streamline loaded with DLSS (None otherwise).
pub(super) fn choose(series_s: bool, dlss: Option<Mode>) -> Result<Mode, &'static str> {
    if !series_s {
        return Err("Series S only (Series X renders through its own temporal pass)");
    }
    let Some(mode) = dlss else {
        return Err(
            "DLSS is not on (no DLSS mode, or Streamline did not load): the title's own FidelityFX must not run below 720p",
        );
    };
    match mode {
        Mode::Quality => Err("quality is the game's own 1280x720: nothing to patch"),
        // Never below 540p.
        Mode::UltraPerformance => Ok(Mode::Performance),
        other => Ok(other),
    }
}

/// The places patched, as the image holds them.
pub(super) trait Fields {
    fn field(&mut self, rva: u32, len: usize) -> Result<&mut [u8]>;
}

impl Fields for PreparedImage {
    fn field(&mut self, rva: u32, len: usize) -> Result<&mut [u8]> {
        let offset = self.info.rva_to_file_offset(rva).context("render size field missing")? as usize;
        self.bytes.get_mut(offset..offset + len).context("incomplete render size field")
    }
}

/// Whether `bytes` are the stock ones whose BLAKE3 hash (hex) is `hash`.
fn same(bytes: &[u8], hash: &str) -> bool {
    blake3::hash(bytes).to_hex().as_str() == hash
}

/// Patches `image` (of the build whose hash is `build`) for the scene at `mode`'s share of the
/// 1920x1080 output. Everything is checked before anything is written.
pub(super) fn prepare(image: &mut impl Fields, build: &str, mode: Mode) -> Result<()> {
    ensure!(build == RETAIL_BUILD, "the render size is only known for the retail build {RETAIL_BUILD}, not {build}");
    ensure!(mode != Mode::Quality && mode != Mode::UltraPerformance, "no patch for {}", mode.name());
    ensure!(mode.render_size(OUTPUT)[1] >= LOWEST_HEIGHT, "below {LOWEST_HEIGHT}p");
    ensure!(same(image.field(RENDERER_SELECTION, 8)?, STOCK_RENDERER_SELECTION), "unexpected renderer selection");
    ensure!(same(image.field(UPSCALER_SIZING, 14)?, STOCK_UPSCALER_SIZING), "unexpected upscaler render size selection");
    ensure!(same(image.field(NATIVE_LOAD, 10)?, STOCK_NATIVE_LOAD), "unexpected upscaler native scale load");
    ensure!(same(image.field(SCALED_LOAD, 8)?, STOCK_SCALED_LOAD), "unexpected upscaler scaled load");
    ensure!(*image.field(UPSCALER_SCALE, 4)? == (2.0f32 / 3.0).to_le_bytes(), "unexpected upscaler scale");
    ensure!(*image.field(TEMPORAL_SCALE, 4)? == (2.0f32 / 3.0).to_le_bytes(), "unexpected temporal scene scale");
    // Renderer 7 (the FidelityFX path) every time it is asked.
    image.field(RENDERER_SELECTION, 8)?.copy_from_slice(&[0xb8, 7, 0, 0, 0, 0x90, 0x90, 0x90]);
    // `mov eax, mode; mov [r14+0x90], eax; jmp scaled`.
    image
        .field(UPSCALER_SIZING, 14)?
        .copy_from_slice(&[0xb8, mode.ffx_mode(), 0, 0, 0, 0x41, 0x89, 0x86, 0x90, 0, 0, 0, 0xeb, 0x0a]);
    // The jump leaves the native branch unreached: its load's operand becomes a literal of
    // ours (the mode's scale), which the scaled branch loads.
    let literal = NATIVE_LOAD + 4;
    image.field(literal, 4)?.copy_from_slice(&mode.scale().to_le_bytes());
    let displacement = literal as i32 - (SCALED_LOAD as i32 + 8);
    image.field(SCALED_LOAD + 4, 4)?.copy_from_slice(&displacement.to_le_bytes());
    image.field(TEMPORAL_SCALE, 4)?.copy_from_slice(&mode.scale().to_le_bytes());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// An image of zeros at every place: not the stock bytes.
    #[derive(Default)]
    struct Zeros(HashMap<u32, Vec<u8>>);

    impl Fields for Zeros {
        fn field(&mut self, rva: u32, len: usize) -> Result<&mut [u8]> {
            let bytes = self.0.entry(rva).or_insert_with(|| vec![0; len]);
            Ok(&mut bytes[..len])
        }
    }

    #[test]
    fn the_scene_follows_the_mode_and_never_goes_below_540() {
        let s = |m| choose(true, Some(m));
        assert_eq!(s(Mode::Dlaa), Ok(Mode::Dlaa));
        assert_eq!(s(Mode::Balanced), Ok(Mode::Balanced));
        assert_eq!(s(Mode::Performance), Ok(Mode::Performance));
        assert_eq!(s(Mode::UltraPerformance), Ok(Mode::Performance), "held at 540");
        assert!(s(Mode::Quality).is_err(), "the game's own 720p");
        for m in [Mode::Dlaa, Mode::Quality, Mode::Balanced, Mode::Performance, Mode::UltraPerformance] {
            if let Ok(made) = s(m) {
                assert!(made.render_size(OUTPUT)[1] >= LOWEST_HEIGHT, "{}", m.name());
            }
        }
        assert_eq!(Mode::Dlaa.render_size(OUTPUT), [1920, 1080]);
        assert_eq!(Mode::Balanced.render_size(OUTPUT), [1113, 626]);
        assert_eq!(Mode::Performance.render_size(OUTPUT), [960, 540]);
    }

    #[test]
    fn without_dlss_or_off_series_s_it_stays_stock() {
        assert!(choose(true, None).is_err());
        assert!(choose(false, Some(Mode::Performance)).is_err());
    }

    #[test]
    fn another_build_or_other_bytes_are_refused_and_nothing_is_written() {
        let mut image = Zeros::default();
        let other = "0".repeat(64);
        assert!(prepare(&mut image, &other, Mode::Performance).is_err());
        assert!(image.0.is_empty(), "not even read for another build");
        let err = prepare(&mut image, RETAIL_BUILD, Mode::Performance).unwrap_err();
        assert!(err.to_string().contains("renderer selection"), "{err}");
        assert!(image.0.values().all(|b| b.iter().all(|&x| x == 0)), "nothing written");
        // Never for quality (stock) or below 540.
        assert!(prepare(&mut image, RETAIL_BUILD, Mode::Quality).is_err());
        assert!(prepare(&mut image, RETAIL_BUILD, Mode::UltraPerformance).is_err());
        assert!(image.0.values().all(|b| b.iter().all(|&x| x == 0)));
    }

    #[test]
    fn the_stock_hashes_are_hashes_only() {
        for h in [STOCK_RENDERER_SELECTION, STOCK_UPSCALER_SIZING, STOCK_NATIVE_LOAD, STOCK_SCALED_LOAD, RETAIL_BUILD] {
            assert_eq!(h.len(), 64);
            assert!(h.bytes().all(|b| b.is_ascii_hexdigit()));
        }
    }
}
