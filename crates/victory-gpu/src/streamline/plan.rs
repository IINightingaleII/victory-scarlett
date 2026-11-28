//! Ported from trustno1-coder/VIctory-NVIDIA (`crates/victory-gpu/src/streamline/plan.rs`,
//! GPL-3.0-or-later); the switch parsing, signer check and overlay text are ours.
//!
//! What does not need the library: the switches, which DLSS mode a title's
//! render and output sizes call for, the FidelityFX states and flags as the
//! host and Streamline read them, and the camera constants built from what an
//! upscaling names.

use super::abi;

/// `VICTORY_DLSS_MODE`: the DLSS mode asked for, named as DLSS names its
/// modes. Without an image patch (not in this build) the title keeps its own
/// render size, and the DLSS mode used is the one that size calls for
/// ([`pick_mode`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Dlaa,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
}

impl Mode {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name.trim().to_ascii_lowercase().as_str() {
            "dlaa" | "native" => Mode::Dlaa,
            "quality" => Mode::Quality,
            "balanced" => Mode::Balanced,
            "performance" => Mode::Performance,
            "ultraperformance" | "ultra-performance" | "ultra_performance" => {
                Mode::UltraPerformance
            }
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Dlaa => "dlaa",
            Mode::Quality => "quality",
            Mode::Balanced => "balanced",
            Mode::Performance => "performance",
            Mode::UltraPerformance => "ultraperformance",
        }
    }

    /// The render size over the output size (DLSS's ratios).
    pub fn scale(self) -> f32 {
        match self {
            Mode::Dlaa => 1.0,
            Mode::Quality => 2.0 / 3.0,
            Mode::Balanced => 0.58,
            Mode::Performance => 0.5,
            Mode::UltraPerformance => 1.0 / 3.0,
        }
    }

    /// The FidelityFX quality mode of the same ratio (native AA, quality,
    /// balanced, performance, ultra performance), which the title notes.
    pub fn ffx_mode(self) -> u8 {
        match self {
            Mode::Dlaa => 0,
            Mode::Quality => 1,
            Mode::Balanced => 2,
            Mode::Performance => 3,
            Mode::UltraPerformance => 4,
        }
    }

    /// The `sl::DLSSMode` of the same ratio.
    pub fn sl_mode(self) -> u32 {
        match self {
            Mode::Dlaa => abi::DLSS_DLAA,
            Mode::Quality => abi::DLSS_MAX_QUALITY,
            Mode::Balanced => abi::DLSS_BALANCED,
            Mode::Performance => abi::DLSS_MAX_PERFORMANCE,
            Mode::UltraPerformance => abi::DLSS_ULTRA_PERFORMANCE,
        }
    }

    /// The render size the title makes of `output` at this scale (it
    /// truncates, as the title's own sizing code does).
    pub fn render_size(self, output: [u32; 2]) -> [u32; 2] {
        output.map(|v| (v as f32 * self.scale()) as u32)
    }
}

/// `VICTORY_DLSS_PRESET`: the DLSS model for every mode (`sl::DLSSPreset`).
pub fn preset(name: &str) -> Option<u32> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "" | "default" => 0,
        "e" => 5,
        "f" => 6,
        "j" => 10,
        "k" => 11,
        "l" => 12,
        "m" => 13,
        _ => return None,
    })
}

/// The name of a `sl::DLSSMode`.
pub fn sl_mode_name(mode: u32) -> &'static str {
    match mode {
        abi::DLSS_OFF => "off",
        abi::DLSS_MAX_PERFORMANCE => "performance",
        abi::DLSS_BALANCED => "balanced",
        abi::DLSS_MAX_QUALITY => "quality",
        abi::DLSS_ULTRA_PERFORMANCE => "ultra performance",
        abi::DLSS_ULTRA_QUALITY => "ultra quality",
        abi::DLSS_DLAA => "DLAA",
        _ => "?",
    }
}

/// The DLSS modes tried for a render size, largest render size first.
pub const MODES: [u32; 6] = [
    abi::DLSS_DLAA,
    abi::DLSS_ULTRA_QUALITY,
    abi::DLSS_MAX_QUALITY,
    abi::DLSS_BALANCED,
    abi::DLSS_MAX_PERFORMANCE,
    abi::DLSS_ULTRA_PERFORMANCE,
];

/// The DLSS mode for a title that renders `render` for an output of
/// `output`: of the modes whose optimal render size (`optimal`, from the
/// library) holds `render` (DLSS makes its feature for that size and takes
/// smaller ones as a sub-rectangle), the one with the smallest.
pub fn pick_mode(
    render: [u32; 2],
    output: [u32; 2],
    optimal: impl Fn(u32) -> Option<[u32; 2]>,
) -> Option<u32> {
    if render[0] == 0 || render[1] == 0 || render[0] > output[0] || render[1] > output[1] {
        return None;
    }
    MODES
        .iter()
        .filter_map(|&mode| optimal(mode).map(|size| (mode, size)))
        .filter(|&(_, size)| {
            size[0] >= render[0]
                && size[1] >= render[1]
                && size[0] <= output[0]
                && size[1] <= output[1]
        })
        .min_by_key(|&(_, size)| u64::from(size[0]) * u64::from(size[1]))
        .map(|(mode, _)| mode)
}

// FidelityFX API upscale flags (`FFX_UPSCALE_ENABLE_*`).
pub const FFX_HIGH_DYNAMIC_RANGE: u32 = 1 << 0;
pub const FFX_DISPLAY_RESOLUTION_MOTION_VECTORS: u32 = 1 << 1;
pub const FFX_MOTION_VECTORS_JITTER_CANCELLATION: u32 = 1 << 2;
pub const FFX_DEPTH_INVERTED: u32 = 1 << 3;
pub const FFX_DEPTH_INFINITE: u32 = 1 << 4;
pub const FFX_AUTO_EXPOSURE: u32 = 1 << 5;

/// A FidelityFX resource state as the host resource state it means (as the
/// PC backend reads it); `None` for generic read and indirect arguments,
/// which a texture DLSS reads cannot be in. (From DexNom's `fidelityfx.rs`.)
pub fn host_state(state: u32) -> Option<u32> {
    Some(match state {
        0x1 | 0x80 => 0,  // common, present
        0x2 => 0x8,       // unordered access
        0x4 => 0x40,      // compute read
        0x8 => 0x80,      // pixel read
        0xc => 0xc0,      // both
        0x10 => 0x800,    // copy source
        0x20 => 0x400,    // copy destination
        0x100 => 0x4,     // render target
        0x200 => 0x10,    // depth write
        _ => return None, // generic read, indirect arguments
    })
}

/// The host state DLSS is told an input is in: the one the title gave, or,
/// where that cannot be a texture's, shader resource.
pub fn input_state(ffx_state: u32) -> u32 {
    host_state(ffx_state)
        .filter(|&s| s != 0x800 && s != 0x400 && s != 0)
        .unwrap_or(0xc0)
}

/// The host state DLSS is told the output is in: the one the title gave if
/// that is unordered access, else unordered access.
pub fn output_state(ffx_state: u32) -> u32 {
    host_state(ffx_state).filter(|&s| s == 0x8).unwrap_or(0x8)
}

/// What an upscaling says of the camera, and of how to read its inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub jitter: [f32; 2],
    /// Multiplies the motion vectors into render pixels (FidelityFX).
    pub motion_scale: [f32; 2],
    pub render: [u32; 2],
    pub output: [u32; 2],
    pub near: f32,
    pub far: f32,
    pub fov_y: f32,
    pub reset: bool,
    /// The context's creation flags (`FFX_*` above).
    pub flags: u32,
}

impl Camera {
    pub fn depth_inverted(&self) -> bool {
        self.flags & FFX_DEPTH_INVERTED != 0
    }

    pub fn display_motion_vectors(&self) -> bool {
        self.flags & FFX_DISPLAY_RESOLUTION_MOTION_VECTORS != 0
    }

    /// The camera with its nearer plane as the near one. FidelityFX takes
    /// the two distances in either order (its upscaler reads the smaller as
    /// the near plane and lets the inverted-depth flag say which end of the
    /// depth range it is), and the title, whose depth is inverted, names the
    /// far plane first (near 10000, far 0.15 in the first dispatch of
    /// 2026-11-26). Streamline's constants name them as they are.
    pub fn planes_in_order(&self) -> Camera {
        let mut camera = *self;
        if self.near > self.far && self.far > 0.0 {
            (camera.near, camera.far) = (self.far, self.near);
        }
        camera
    }

    /// The size the motion vectors cover.
    pub fn motion_size(&self) -> [u32; 2] {
        if self.display_motion_vectors() {
            self.output
        } else {
            self.render
        }
    }

    /// Streamline's motion vector scale: it multiplies by the render size
    /// itself before handing the scale to DLSS, which then gets FidelityFX's
    /// scale back.
    pub fn mvec_scale(&self, multiplier: [f32; 2]) -> [f32; 2] {
        let size = self.motion_size();
        [0, 1].map(|i| self.motion_scale[i] * multiplier[i] / size[i].max(1) as f32)
    }

    /// The common constants of a frame. The title names no camera matrices:
    /// the projection is made of the field of view, the aspect and the depth
    /// range it gives; camera motion is in the motion vectors, so the
    /// clip-to-previous-clip matrices stay the identity and the camera stands
    /// at the origin looking down +z.
    pub fn constants(
        &self,
        jitter_multiplier: [f32; 2],
        mvec_multiplier: [f32; 2],
    ) -> abi::Constants {
        let aspect = self.render[0].max(1) as f32 / self.render[1].max(1) as f32;
        let view_to_clip = projection(
            self.near,
            self.far,
            self.fov_y,
            aspect,
            self.depth_inverted(),
        );
        let clip_to_view = invert(&view_to_clip).unwrap_or(IDENTITY);
        abi::Constants {
            base: abi::BaseStructure::new(abi::CONSTANTS, 2),
            camera_view_to_clip: view_to_clip,
            clip_to_camera_view: clip_to_view,
            clip_to_lens_clip: IDENTITY,
            clip_to_prev_clip: IDENTITY,
            prev_clip_to_clip: IDENTITY,
            jitter_offset: [
                self.jitter[0] * jitter_multiplier[0],
                self.jitter[1] * jitter_multiplier[1],
            ],
            mvec_scale: self.mvec_scale(mvec_multiplier),
            camera_pinhole_offset: [0.0, 0.0],
            camera_pos: [0.0, 0.0, 0.0],
            camera_up: [0.0, 1.0, 0.0],
            camera_right: [1.0, 0.0, 0.0],
            camera_fwd: [0.0, 0.0, 1.0],
            camera_near: self.near,
            camera_far: self.far,
            camera_fov: self.fov_y,
            camera_aspect_ratio: aspect,
            motion_vectors_invalid_value: 0.0,
            depth_inverted: abi::boolean(self.depth_inverted()),
            camera_motion_included: abi::TRUE,
            motion_vectors_3d: abi::FALSE,
            reset: abi::boolean(self.reset),
            orthographic_projection: abi::FALSE,
            motion_vectors_dilated: abi::FALSE,
            motion_vectors_jittered: abi::boolean(
                self.flags & FFX_MOTION_VECTORS_JITTER_CANCELLATION != 0,
            ),
            min_relative_linear_depth_object_separation: 40.0,
        }
    }
}

pub const IDENTITY: abi::Float4x4 = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

/// A left-handed perspective projection in Streamline's layout (row vectors,
/// rows as stored): depth 0 at `near` and 1 at `far`, or reversed; a far
/// plane past 1e30 (or not finite) is at infinity. Degenerate inputs give
/// the identity.
pub fn projection(near: f32, far: f32, fov_y: f32, aspect: f32, inverted: bool) -> abi::Float4x4 {
    if !(near > 0.0 && fov_y > 0.0 && fov_y < std::f32::consts::PI && aspect > 0.0) || near.is_nan()
    {
        return IDENTITY;
    }
    let y = 1.0 / (fov_y * 0.5).tan();
    let x = y / aspect;
    let infinite = !far.is_finite() || far > 1e30 || far <= near;
    let (a, b) = match (infinite, inverted) {
        (false, false) => (far / (far - near), -near * far / (far - near)),
        (false, true) => (near / (near - far), far * near / (far - near)),
        (true, false) => (1.0, -near),
        (true, true) => (0.0, near),
    };
    [
        [x, 0.0, 0.0, 0.0],
        [0.0, y, 0.0, 0.0],
        [0.0, 0.0, a, 1.0],
        [0.0, 0.0, b, 0.0],
    ]
}

/// A 4x4 inverse by cofactors; `None` if singular.
pub fn invert(m: &abi::Float4x4) -> Option<abi::Float4x4> {
    let a: [f64; 16] = std::array::from_fn(|i| f64::from(m[i / 4][i % 4]));
    let mut inv = [0f64; 16];
    inv[0] = a[5] * a[10] * a[15] - a[5] * a[11] * a[14] - a[9] * a[6] * a[15]
        + a[9] * a[7] * a[14]
        + a[13] * a[6] * a[11]
        - a[13] * a[7] * a[10];
    inv[4] = -a[4] * a[10] * a[15] + a[4] * a[11] * a[14] + a[8] * a[6] * a[15]
        - a[8] * a[7] * a[14]
        - a[12] * a[6] * a[11]
        + a[12] * a[7] * a[10];
    inv[8] = a[4] * a[9] * a[15] - a[4] * a[11] * a[13] - a[8] * a[5] * a[15]
        + a[8] * a[7] * a[13]
        + a[12] * a[5] * a[11]
        - a[12] * a[7] * a[9];
    inv[12] = -a[4] * a[9] * a[14] + a[4] * a[10] * a[13] + a[8] * a[5] * a[14]
        - a[8] * a[6] * a[13]
        - a[12] * a[5] * a[10]
        + a[12] * a[6] * a[9];
    inv[1] = -a[1] * a[10] * a[15] + a[1] * a[11] * a[14] + a[9] * a[2] * a[15]
        - a[9] * a[3] * a[14]
        - a[13] * a[2] * a[11]
        + a[13] * a[3] * a[10];
    inv[5] = a[0] * a[10] * a[15] - a[0] * a[11] * a[14] - a[8] * a[2] * a[15]
        + a[8] * a[3] * a[14]
        + a[12] * a[2] * a[11]
        - a[12] * a[3] * a[10];
    inv[9] = -a[0] * a[9] * a[15] + a[0] * a[11] * a[13] + a[8] * a[1] * a[15]
        - a[8] * a[3] * a[13]
        - a[12] * a[1] * a[11]
        + a[12] * a[3] * a[9];
    inv[13] = a[0] * a[9] * a[14] - a[0] * a[10] * a[13] - a[8] * a[1] * a[14]
        + a[8] * a[2] * a[13]
        + a[12] * a[1] * a[10]
        - a[12] * a[2] * a[9];
    inv[2] = a[1] * a[6] * a[15] - a[1] * a[7] * a[14] - a[5] * a[2] * a[15]
        + a[5] * a[3] * a[14]
        + a[13] * a[2] * a[7]
        - a[13] * a[3] * a[6];
    inv[6] = -a[0] * a[6] * a[15] + a[0] * a[7] * a[14] + a[4] * a[2] * a[15]
        - a[4] * a[3] * a[14]
        - a[12] * a[2] * a[7]
        + a[12] * a[3] * a[6];
    inv[10] = a[0] * a[5] * a[15] - a[0] * a[7] * a[13] - a[4] * a[1] * a[15]
        + a[4] * a[3] * a[13]
        + a[12] * a[1] * a[7]
        - a[12] * a[3] * a[5];
    inv[14] = -a[0] * a[5] * a[14] + a[0] * a[6] * a[13] + a[4] * a[1] * a[14]
        - a[4] * a[2] * a[13]
        - a[12] * a[1] * a[6]
        + a[12] * a[2] * a[5];
    inv[3] = -a[1] * a[6] * a[11] + a[1] * a[7] * a[10] + a[5] * a[2] * a[11]
        - a[5] * a[3] * a[10]
        - a[9] * a[2] * a[7]
        + a[9] * a[3] * a[6];
    inv[7] = a[0] * a[6] * a[11] - a[0] * a[7] * a[10] - a[4] * a[2] * a[11]
        + a[4] * a[3] * a[10]
        + a[8] * a[2] * a[7]
        - a[8] * a[3] * a[6];
    inv[11] = -a[0] * a[5] * a[11] + a[0] * a[7] * a[9] + a[4] * a[1] * a[11]
        - a[4] * a[3] * a[9]
        - a[8] * a[1] * a[7]
        + a[8] * a[3] * a[5];
    inv[15] = a[0] * a[5] * a[10] - a[0] * a[6] * a[9] - a[4] * a[1] * a[10]
        + a[4] * a[2] * a[9]
        + a[8] * a[1] * a[6]
        - a[8] * a[2] * a[5];
    let det = a[0] * inv[0] + a[1] * inv[4] + a[2] * inv[8] + a[3] * inv[12];
    if det.abs() < 1e-30 || !det.is_finite() {
        return None;
    }
    Some(std::array::from_fn(|r| {
        std::array::from_fn(|c| (inv[r * 4 + c] / det) as f32)
    }))
}

/// `"x,y"` as two multipliers (`VICTORY_DLSS_JITTER`, `VICTORY_DLSS_MV`):
/// what a run may have to flip; unset or malformed is `[1, 1]`.
pub fn pair(value: Option<&str>) -> [f32; 2] {
    let Some(value) = value else {
        return [1.0, 1.0];
    };
    let mut parts = value.split(',').map(|p| p.trim().parse::<f32>());
    match (parts.next(), parts.next(), parts.next()) {
        (Some(Ok(x)), Some(Ok(y)), None) if x.is_finite() && y.is_finite() => [x, y],
        _ => [1.0, 1.0],
    }
}

/// DLSS on or off and its mode from `VICTORY_DLSS_MODE` (`mode`) and the
/// older `VICTORY_DLSS=1` (`legacy`, quality): unset, empty, `off` or `0` is
/// off; an unknown name is an error.
pub fn asked_mode(mode: Option<&str>, legacy: Option<&str>) -> Result<Option<Mode>, String> {
    match mode.map(str::trim) {
        Some(name) if !name.is_empty() => {
            if name == "0" || name.eq_ignore_ascii_case("off") {
                return Ok(None);
            }
            Mode::from_name(name).map(Some).ok_or_else(|| {
                format!("VICTORY_DLSS_MODE={name}: not one of off, dlaa, quality, balanced, performance, ultraperformance")
            })
        }
        _ => Ok(legacy
            .is_some_and(|v| v.trim() == "1")
            .then_some(Mode::Quality)),
    }
}

/// Failed evaluations from which DLSS is given up, if they are nine in
/// ten of the evaluations recorded.
pub const NGX_FAILED_ENOUGH: u64 = 90;

/// Whether DLSS is given up for the run (the driver refused nearly every
/// upscaling).
pub fn dlss_failing(failed: u64, evaluated: u64) -> bool {
    failed >= NGX_FAILED_ENOUGH && failed * 10 >= evaluated * 9
}

/// Whether an Authenticode signer's display name is NVIDIA's ("NVIDIA
/// Corporation", as Streamline's and NGX's DLLs are signed).
pub fn nvidia_signer(name: &str) -> bool {
    let name = name.trim();
    name.eq_ignore_ascii_case("NVIDIA Corporation")
        || name.eq_ignore_ascii_case("NVIDIA Corporation PE Sign v2014")
}

/// The overlay's longest line (`crate::host::panel`'s columns).
pub const OVERLAY_COLUMNS: usize = 50;

/// The asked mode as the overlay's line has room for it.
fn asked_short(mode: Mode) -> &'static str {
    match mode {
        Mode::UltraPerformance => "ULTRA PERF",
        Mode::Performance => "PERF",
        Mode::Balanced => "BALANCED",
        Mode::Quality => "QUALITY",
        Mode::Dlaa => "DLAA",
    }
}

/// The overlay's DLSS line and whether it is a warning. `asked`: the mode
/// when Streamline loaded with DLSS; `live`: DLSS has a device and is not
/// given up; `shown`: render, output and `sl::DLSSMode` of the last upscaling
/// DLSS recorded; `why_off`: the reason it is off.
pub fn overlay_text(
    asked: Option<Mode>,
    live: bool,
    shown: Option<([u32; 2], [u32; 2], u32)>,
    why_off: Option<&str>,
) -> (String, bool) {
    let (mut text, warn) = match (asked, live, shown) {
        (Some(mode), true, Some((render, output, used))) => {
            let used_name = sl_mode_name(used).to_ascii_uppercase();
            // The title, not the menu, picks the render size, so a mode other than the one
            // that fits it is not what runs: say what runs, why, and what was asked.
            let text = if mode.sl_mode() != used {
                format!(
                    "DLSS {used_name} (GAME RENDERS {}P, ASKED {})",
                    render[1],
                    asked_short(mode)
                )
            } else {
                format!(
                    "DLSS ON {used_name}  {}X{} > {}X{}",
                    render[0], render[1], output[0], output[1]
                )
            };
            (text, false)
        }
        (Some(mode), true, None) => (
            format!(
                "DLSS ON {}  NO UPSCALE YET",
                mode.name().to_ascii_uppercase()
            ),
            false,
        ),
        (Some(_), false, _) => (
            format!("DLSS OFF: {}", why_off.unwrap_or("NO DEVICE YET")),
            true,
        ),
        (None, _, _) => match why_off {
            None | Some("OFF") => ("DLSS OFF (GAME FSR)".to_owned(), false),
            Some(why) => (format!("DLSS OFF: {why}"), true),
        },
    };
    text.truncate(OVERLAY_COLUMNS);
    (text, warn)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// DLSS's optimal render sizes for a 2560x1440 output, as the 310 SDK
    /// reports them (ultra quality has none).
    fn optimal_1440p(mode: u32) -> Option<[u32; 2]> {
        Some(match mode {
            abi::DLSS_DLAA => [2560, 1440],
            abi::DLSS_MAX_QUALITY => [1707, 960],
            abi::DLSS_BALANCED => [1485, 835],
            abi::DLSS_MAX_PERFORMANCE => [1280, 720],
            abi::DLSS_ULTRA_PERFORMANCE => [853, 480],
            _ => return None,
        })
    }

    #[test]
    fn the_title_render_sizes_pick_their_mode() {
        let out = [2560, 1440];
        for (mode, sl) in [
            (Mode::Dlaa, abi::DLSS_DLAA),
            (Mode::Quality, abi::DLSS_MAX_QUALITY),
            (Mode::Balanced, abi::DLSS_BALANCED),
            (Mode::Performance, abi::DLSS_MAX_PERFORMANCE),
            (Mode::UltraPerformance, abi::DLSS_ULTRA_PERFORMANCE),
        ] {
            let render = mode.render_size(out);
            assert_eq!(
                pick_mode(render, out, optimal_1440p),
                Some(sl),
                "{mode:?} {render:?}"
            );
            assert_eq!(mode.sl_mode(), sl);
            assert_eq!(Mode::from_name(mode.name()), Some(mode));
        }
        assert_eq!(Mode::Quality.render_size(out), [1706, 960]);
        assert_eq!(Mode::Balanced.render_size(out), [1484, 835]);
        // Series S: a 1280x720 scene for a 1920x1080 output is quality.
        let s = |mode: u32| optimal_1440p(mode).map(|[w, h]| [w * 3 / 4, h * 3 / 4]);
        assert_eq!(
            pick_mode([1280, 720], [1920, 1080], s),
            Some(abi::DLSS_MAX_QUALITY)
        );
        // A size between modes takes the next larger one.
        assert_eq!(
            pick_mode([1600, 900], out, optimal_1440p),
            Some(abi::DLSS_MAX_QUALITY)
        );
        // Nothing for a render larger than the output, or empty.
        assert_eq!(pick_mode([2561, 1440], out, optimal_1440p), None);
        assert_eq!(pick_mode([0, 1440], out, optimal_1440p), None);
        assert_eq!(pick_mode([1280, 720], out, |_| None), None);
    }

    #[test]
    fn names_and_presets() {
        assert_eq!(Mode::from_name(" Quality "), Some(Mode::Quality));
        assert_eq!(
            Mode::from_name("ultra-performance"),
            Some(Mode::UltraPerformance)
        );
        assert_eq!(Mode::from_name("fast"), None);
        assert_eq!(Mode::Balanced.ffx_mode(), 2);
        assert_eq!(preset("K"), Some(11));
        assert_eq!(preset("default"), Some(0));
        assert_eq!(preset("a"), None);
        assert_eq!(sl_mode_name(abi::DLSS_DLAA), "DLAA");
    }

    #[test]
    fn states_read_as_the_pc_backend_reads_them() {
        assert_eq!(host_state(0xc), Some(0xc0));
        assert_eq!(host_state(0x2), Some(0x8));
        assert_eq!(host_state(0x200), Some(0x10));
        assert_eq!(host_state(0x14), None);
        // Inputs a texture cannot be read in are read as shader resources.
        assert_eq!(input_state(0x14), 0xc0);
        assert_eq!(input_state(0x10), 0xc0);
        assert_eq!(input_state(0x4), 0x40);
        assert_eq!(input_state(0x200), 0x10);
        assert_eq!(output_state(0x2), 0x8);
        assert_eq!(output_state(0x100), 0x8);
    }

    fn camera(flags: u32) -> Camera {
        Camera {
            jitter: [0.25, -0.5],
            motion_scale: [1706.0, 960.0],
            render: [1706, 960],
            output: [2560, 1440],
            near: 0.1,
            far: 10_000.0,
            fov_y: 1.0,
            reset: true,
            flags,
        }
    }

    #[test]
    fn constants_follow_the_upscaling() {
        let c = camera(FFX_HIGH_DYNAMIC_RANGE | FFX_DEPTH_INVERTED | FFX_AUTO_EXPOSURE)
            .constants([1.0, 1.0], [1.0, 1.0]);
        // Motion vectors in UV space scaled to pixels: Streamline gets them
        // back to [-1, 1].
        assert_eq!(c.mvec_scale, [1.0, 1.0]);
        assert_eq!(c.jitter_offset, [0.25, -0.5]);
        assert_eq!(
            (c.depth_inverted, c.reset, c.camera_motion_included),
            (abi::TRUE, abi::TRUE, abi::TRUE)
        );
        assert_eq!(c.motion_vectors_jittered, abi::FALSE);
        assert!((c.camera_aspect_ratio - 1706.0 / 960.0).abs() < 1e-6);
        let flipped = camera(0).constants([-1.0, 1.0], [1.0, -2.0]);
        assert_eq!(flipped.jitter_offset, [-0.25, -0.5]);
        assert_eq!(flipped.mvec_scale, [1.0, -2.0]);
        assert_eq!(flipped.depth_inverted, abi::FALSE);
        // Display-resolution motion vectors are scaled by the output size.
        let display = camera(FFX_DISPLAY_RESOLUTION_MOTION_VECTORS);
        assert_eq!(display.motion_size(), [2560, 1440]);
        assert_eq!(
            display.mvec_scale([1.0, 1.0]),
            [1706.0 / 2560.0, 960.0 / 1440.0]
        );
    }

    /// Points at the near and far planes land at the depth the convention
    /// says; the inverse maps clip space back.
    #[test]
    fn projections_place_near_and_far() {
        let depth = |m: &abi::Float4x4, z: f32| {
            let (zc, wc) = (z * m[2][2] + m[3][2], z * m[2][3] + m[3][3]);
            zc / wc
        };
        let standard = projection(0.5, 100.0, 1.2, 16.0 / 9.0, false);
        assert!((depth(&standard, 0.5) - 0.0).abs() < 1e-5);
        assert!((depth(&standard, 100.0) - 1.0).abs() < 1e-5);
        let reversed = projection(0.5, 100.0, 1.2, 16.0 / 9.0, true);
        assert!((depth(&reversed, 0.5) - 1.0).abs() < 1e-5);
        assert!((depth(&reversed, 100.0) - 0.0).abs() < 1e-5);
        let infinite = projection(0.5, f32::MAX, 1.2, 1.0, true);
        assert!((depth(&infinite, 0.5) - 1.0).abs() < 1e-5);
        assert!(depth(&infinite, 1e7) < 1e-6);
        assert_eq!(projection(0.0, 100.0, 1.2, 1.0, false), IDENTITY);
        let inverse = invert(&standard).unwrap();
        let product: abi::Float4x4 = std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..4).map(|k| standard[r][k] * inverse[k][c]).sum())
        });
        for r in 0..4 {
            for c in 0..4 {
                let want = if r == c { 1.0 } else { 0.0 };
                assert!(
                    (product[r][c] - want).abs() < 1e-4,
                    "{r} {c} {}",
                    product[r][c]
                );
            }
        }
        assert_eq!(invert(&[[0.0; 4]; 4]), None);
    }

    /// The title names the far plane first (inverted depth): in order, the
    /// projection puts the nearer plane at depth 1 and the farther at 0; as
    /// named, it took the farther for the near plane of an endless range.
    #[test]
    fn planes_named_far_first_are_put_in_order() {
        let mut named = camera(FFX_DEPTH_INVERTED);
        (named.near, named.far) = (10_000.0, 0.15);
        let ordered = named.planes_in_order();
        assert_eq!((ordered.near, ordered.far), (0.15, 10_000.0));
        assert_eq!(ordered.planes_in_order(), ordered);
        let c = ordered.constants([1.0, 1.0], [1.0, 1.0]);
        assert_eq!((c.camera_near, c.camera_far), (0.15, 10_000.0));
        let depth = |z: f32| {
            let m = &c.camera_view_to_clip;
            (z * m[2][2] + m[3][2]) / (z * m[2][3] + m[3][3])
        };
        assert!((depth(0.15) - 1.0).abs() < 1e-5 && depth(10_000.0).abs() < 1e-5);
        // As named: an endless range from 10000 on.
        let wrong = named.constants([1.0, 1.0], [1.0, 1.0]);
        assert_eq!(wrong.camera_view_to_clip[3][2], 10_000.0);
        // An endless far plane, or a plane at 0, is left alone.
        let mut endless = camera(FFX_DEPTH_INVERTED);
        (endless.near, endless.far) = (0.15, f32::MAX);
        assert_eq!(endless.planes_in_order(), endless);
        (endless.near, endless.far) = (0.15, 0.0);
        assert_eq!(endless.planes_in_order(), endless);
    }

    #[test]
    fn multiplier_pairs() {
        assert_eq!(pair(None), [1.0, 1.0]);
        assert_eq!(pair(Some("-1, 1")), [-1.0, 1.0]);
        assert_eq!(pair(Some("1")), [1.0, 1.0]);
        assert_eq!(pair(Some("1,2,3")), [1.0, 1.0]);
        assert_eq!(pair(Some("x,1")), [1.0, 1.0]);
    }

    #[test]
    fn dlss_is_asked_for_by_its_mode() {
        assert_eq!(asked_mode(None, None), Ok(None));
        assert_eq!(asked_mode(Some(""), None), Ok(None));
        assert_eq!(asked_mode(Some("off"), Some("1")), Ok(None));
        assert_eq!(asked_mode(Some("0"), None), Ok(None));
        assert_eq!(asked_mode(Some(" Quality "), None), Ok(Some(Mode::Quality)));
        assert_eq!(asked_mode(Some("dlaa"), None), Ok(Some(Mode::Dlaa)));
        assert_eq!(
            asked_mode(Some("ultra-performance"), None),
            Ok(Some(Mode::UltraPerformance))
        );
        assert_eq!(asked_mode(None, Some("1")), Ok(Some(Mode::Quality)));
        assert_eq!(asked_mode(None, Some("0")), Ok(None));
        assert!(asked_mode(Some("fast"), None).is_err());
    }

    /// The Series S output: the title's 1280x720 render is DLSS quality, a
    /// 1920x1080 render DLAA (sizes as the 310 SDK reports them for 1080p).
    #[test]
    fn series_s_render_sizes_pick_their_mode() {
        let optimal = |mode: u32| -> Option<[u32; 2]> {
            Some(match mode {
                abi::DLSS_DLAA => [1920, 1080],
                abi::DLSS_MAX_QUALITY => [1280, 720],
                abi::DLSS_BALANCED => [1114, 626],
                abi::DLSS_MAX_PERFORMANCE => [960, 540],
                abi::DLSS_ULTRA_PERFORMANCE => [640, 360],
                _ => return None,
            })
        };
        let out = [1920, 1080];
        assert_eq!(
            pick_mode([1280, 720], out, optimal),
            Some(abi::DLSS_MAX_QUALITY)
        );
        assert_eq!(pick_mode([1920, 1080], out, optimal), Some(abi::DLSS_DLAA));
        assert_eq!(
            pick_mode([960, 540], out, optimal),
            Some(abi::DLSS_MAX_PERFORMANCE)
        );
        assert_eq!(
            pick_mode([1000, 600], out, optimal),
            Some(abi::DLSS_BALANCED)
        );
        assert_eq!(pick_mode([2560, 1440], out, optimal), None);
        assert_eq!(pick_mode([0, 720], out, optimal), None);
    }

    #[test]
    fn dlss_is_given_up_when_nearly_every_upscaling_fails() {
        assert!(!dlss_failing(89, 89));
        assert!(dlss_failing(90, 100));
        assert!(!dlss_failing(90, 101));
        assert!(dlss_failing(600, 600));
        assert!(!dlss_failing(100, 1000));
    }

    #[test]
    fn only_nvidia_signs_what_is_loaded() {
        assert!(nvidia_signer("NVIDIA Corporation"));
        assert!(nvidia_signer(" nvidia corporation "));
        assert!(!nvidia_signer("NVIDIA Corporation Evil"));
        assert!(!nvidia_signer("Advanced Micro Devices, Inc."));
        assert!(!nvidia_signer("Microsoft Windows"));
        assert!(!nvidia_signer(""));
    }

    #[test]
    fn the_overlay_says_what_dlss_does() {
        let line = |a, l, s, w| overlay_text(a, l, s, w);
        let quality = Some(([1280, 720], [1920, 1080], abi::DLSS_MAX_QUALITY));
        assert_eq!(
            line(Some(Mode::Quality), true, quality, None),
            ("DLSS ON QUALITY  1280X720 > 1920X1080".to_owned(), false)
        );
        assert_eq!(
            line(Some(Mode::Dlaa), true, quality, None),
            (
                "DLSS QUALITY (GAME RENDERS 720P, ASKED DLAA)".to_owned(),
                false
            )
        );
        assert_eq!(
            line(Some(Mode::Dlaa), true, None, None).0,
            "DLSS ON DLAA  NO UPSCALE YET"
        );
        assert_eq!(
            line(
                Some(Mode::Quality),
                false,
                None,
                Some("DEVICE HAND-OVER FAILED")
            ),
            ("DLSS OFF: DEVICE HAND-OVER FAILED".to_owned(), true)
        );
        assert_eq!(
            line(None, false, None, Some("OFF")),
            ("DLSS OFF (GAME FSR)".to_owned(), false)
        );
        assert_eq!(
            line(None, false, None, None),
            ("DLSS OFF (GAME FSR)".to_owned(), false)
        );
        assert_eq!(
            line(None, false, None, Some("NO NVIDIA FILES")),
            ("DLSS OFF: NO NVIDIA FILES".to_owned(), true)
        );
        let long = line(
            Some(Mode::UltraPerformance),
            true,
            Some(([1920, 1080], [1920, 1080], abi::DLSS_ULTRA_PERFORMANCE)),
            None,
        );
        assert!(long.0.len() <= OVERLAY_COLUMNS);
        // The title keeps 720p: whatever was asked, quality runs, and the line says so.
        for (mode, asked) in [
            (Mode::Balanced, "BALANCED"),
            (Mode::Performance, "PERF"),
            (Mode::UltraPerformance, "ULTRA PERF"),
        ] {
            let (text, warn) = line(Some(mode), true, quality, None);
            assert_eq!(text, format!("DLSS QUALITY (GAME RENDERS 720P, ASKED {asked})"));
            assert!(text.len() <= OVERLAY_COLUMNS && !warn);
        }
    }
}
