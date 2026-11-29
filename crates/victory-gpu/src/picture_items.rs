//! The picture rows of the F1 menu ([`crate::settings::picture_items`]): DLSS and the overlay.
//!
//! Values are what the launcher and the environment already understand, because the settings
//! file is merged into the environment at the next start.
//!
//! - **DLSS mode** (`VICTORY_DLSS_MODE`) and **DLSS model** (`VICTORY_DLSS_PRESET`) are read once
//!   at start: Streamline is loaded before the device exists. Restart rows.
//! - **DLSS active** (`VICTORY_DLSS_ACTIVE`) is live: off, the title's own FidelityFX upscales
//!   again from the next frame (the same path as when DLSS is not loaded); on, DLSS takes over
//!   with a fresh history. It does nothing unless a DLSS mode was set at start.
//! - **Overlay** (`VICTORY_OVERLAY`) is live: the statistics box (`Insert` shows it too).
//!
//! No render size row: the title keeps its own render size on Series S without the image patch
//! (this build has none), so a "resolution" could only change DLSS's label, not the picture.

use crate::settings::{Apply, Item, Owner};

const ON_OFF: &[(&str, &str)] = &[("1", "ON"), ("0", "OFF")];

#[cfg(windows)]
fn poke_dlss_active(value: &str) {
    crate::streamline::set_active(value.trim() != "0");
}
#[cfg(not(windows))]
fn poke_dlss_active(_: &str) {}

#[cfg(windows)]
fn poke_framegen_x(value: &str) {
    let times = value.trim().parse::<u32>().unwrap_or(2);
    crate::streamline::set_framegen(times);
}
#[cfg(not(windows))]
fn poke_framegen_x(_: &str) {}

fn read_framegen_x() -> String {
    #[cfg(windows)]
    {
        crate::streamline::framegen_wanted().to_string()
    }
    #[cfg(not(windows))]
    {
        "2".into()
    }
}

fn read_dlss_active() -> String {
    #[cfg(windows)]
    {
        if crate::streamline::active() {
            "1"
        } else {
            "0"
        }
        .into()
    }
    #[cfg(not(windows))]
    {
        "1".into()
    }
}

fn poke_overlay(value: &str) {
    #[cfg(all(windows, feature = "diagnostics"))]
    crate::host::panel::set_shown(value.trim() == "1");
    #[cfg(not(all(windows, feature = "diagnostics")))]
    let _ = value;
}

fn read_overlay() -> String {
    #[cfg(all(windows, feature = "diagnostics"))]
    {
        if crate::host::panel::is_shown() {
            "1"
        } else {
            "0"
        }
        .into()
    }
    #[cfg(not(all(windows, feature = "diagnostics")))]
    {
        // (Only diagnostics builds have the box: what was asked at start.)
        if crate::switch::on("VICTORY_OVERLAY") || crate::switch::on("VICTORY_PANEL") {
            "1"
        } else {
            "0"
        }
        .into()
    }
}

const DLSS_NOTE: &str = "SERIES S RENDERS 720P: THIS IS WHAT RUNS. NEEDS THE NVIDIA FILES";
const DLSS_NOTE_AS_QUALITY: &str = "SERIES S RENDERS 720P: ACTS AS QUALITY, UNLESS SERIES S RENDER SIZE IS FROM DLSS MODE. NEEDS THE NVIDIA FILES";
const DLSS_NOTE_ULTRA: &str = "SERIES S RENDERS 720P: ACTS AS QUALITY. WITH SERIES S RENDER SIZE FROM DLSS MODE: 540P, AS PERFORMANCE. NEEDS THE NVIDIA FILES";

/// The picture rows.
pub(crate) static ITEMS: [Item; 10] = [
    Item {
        // Not a switch of the game: the launcher reads it (its `-Console`), and the game
        // sets it at start to the console it runs as (apps/victory/src/run.rs).
        var: "VICTORY_CONSOLE",
        label: "CONSOLE",
        values: &[("series-s", "SERIES S"), ("series-x", "SERIES X")],
        default: "series-s",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[(
            "series-x",
            "SERIES X: THE GAME USES ITS OWN UPSCALER, SO DLSS STAYS OFF (SERIES S ONLY FOR NOW)",
        )],
        poke: None,
        read: None,
    },
    Item {
        // Not a switch of the game either: the launcher turns it into its `-RayTracing`
        // (the game sets it at start from VICTORY_BVH_BUILDER, which that makes).
        var: "VICTORY_RAY_TRACING",
        label: "RAY TRACING",
        values: &[("0", "OFF"), ("1", "ON")],
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[(
            "1",
            "BETTER LIGHT, MUCH SLOWER. THE SHADERS ARE TRANSLATED AGAIN AT THE NEXT START (MINUTES)",
        )],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_DLSS_MODE",
        label: "DLSS MODE",
        values: &[
            ("off", "OFF (GAME FSR)"),
            ("dlaa", "DLAA"),
            ("quality", "QUALITY"),
            ("balanced", "BALANCED"),
            ("performance", "PERFORMANCE"),
            ("ultraperformance", "ULTRAPERFORMANCE"),
        ],
        default: "off",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[
            ("dlaa", DLSS_NOTE_AS_QUALITY),
            ("quality", DLSS_NOTE),
            ("balanced", DLSS_NOTE_AS_QUALITY),
            ("performance", DLSS_NOTE_AS_QUALITY),
            ("ultraperformance", DLSS_NOTE_ULTRA),
        ],
        poke: None,
        read: None,
    },
    Item {
        // Read by the app before the title is mapped (apps/victory/src/series_s_size.rs).
        var: "VICTORY_DLSS_SIZE",
        label: "SERIES S RENDER SIZE",
        values: &[("game", "GAME 720P"), ("dlss", "FROM DLSS MODE")],
        default: "game",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[(
            "dlss",
            "TEST: DLAA 1080P, QUALITY 720P, BALANCED 626P, PERFORMANCE 540P (ULTRA: 540P). ONLY WITH DLSS ON. DLSS CANNOT BE PAUSED THEN",
        )],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_DLSS_PRESET",
        label: "DLSS MODEL",
        values: &[
            ("default", "DEFAULT"),
            ("k", "K"),
            ("j", "J"),
            ("m", "M"),
            ("l", "L"),
            ("e", "E"),
            ("f", "F"),
        ],
        default: "default",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_DLSS_ACTIVE",
        label: "DLSS TAKES THE UPSCALE",
        values: ON_OFF,
        default: "1",
        apply: Apply::Live,
        owner: Owner::Picture,
        warnings: &[
            (
                "1",
                "NEEDS A DLSS MODE SET AT START. OFF: GAME FSR. STAYS ON WHILE SERIES S RENDER SIZE IS FROM DLSS MODE",
            ),
            (
                "0",
                "GAME FSR UPSCALES. BACK ON, DLSS STARTS A FRESH HISTORY: A FEW SOFT FRAMES",
            ),
        ],
        poke: Some(poke_dlss_active),
        read: Some(read_dlss_active),
    },
    Item {
        var: "VICTORY_FRAMEGEN",
        label: "DLSS FRAME GENERATION",
        values: &[("0", "OFF"), ("1", "ON")],
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[(
            "1",
            "RTX 40/50 ONLY, NEEDS NVIDIA FILES AND ASYNC SUBMIT. CHANGE 2X-6X LIVE BELOW",
        )],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_FRAMEGEN_X",
        label: "FRAME GEN MULTIPLIER",
        values: &[
            ("2", "2X"),
            ("3", "3X (RTX 50)"),
            ("4", "4X (RTX 50)"),
            ("5", "5X (RTX 50)"),
            ("6", "6X (RTX 50)"),
            ("0", "OFF (PAUSED)"),
        ],
        default: "2",
        apply: Apply::Live,
        owner: Owner::Picture,
        warnings: &[
            ("3", "3X MULTI-FRAME GEN: RTX 50 ONLY (CLAMPS TO 2X ON RTX 40)"),
            ("4", "4X MULTI-FRAME GEN: RTX 50 ONLY (CLAMPS TO 2X ON RTX 40)"),
            ("5", "5X MULTI-FRAME GEN: RTX 50 ONLY (CLAMPS TO 2X ON RTX 40)"),
            ("6", "6X MULTI-FRAME GEN: RTX 50 ONLY (CLAMPS TO 2X ON RTX 40)"),
            ("0", "FRAME GENERATION PAUSED UNTIL TURNED BACK UP"),
        ],
        poke: Some(poke_framegen_x),
        read: Some(read_framegen_x),
    },
    Item {
        var: "VICTORY_OVERLAY",
        label: "STATISTICS OVERLAY",
        values: ON_OFF,
        default: "0",
        apply: Apply::Live,
        owner: Owner::Picture,
        warnings: &[],
        poke: Some(poke_overlay),
        read: Some(read_overlay),
    },
    Item {
        var: "VICTORY_TEXTURE_QUALITY",
        label: "TEXTURE QUALITY",
        values: &[
            ("full", "FULL (ORIGINAL)"),
            ("high", "HIGH (-1 MIP)"),
            ("medium", "MEDIUM (-2 MIPS)"),
            ("low", "LOW (-3 MIPS)"),
        ],
        default: "full",
        apply: Apply::Restart,
        owner: Owner::Picture,
        warnings: &[
            ("high", "SKIPS TOP MIP OVER 256 PX: SAVES VRAM AND RAM"),
            ("medium", "SKIPS UP TO 2 TOP MIPS: BIGGER VRAM AND RAM SAVING"),
            ("low", "SKIPS UP TO 3 TOP MIPS: MINIMUM VRAM AND RAM"),
        ],
        poke: None,
        read: None,
    },
];
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dlss_mode_row_says_the_game_keeps_720p() {
        let row = ITEMS.iter().find(|i| i.var == "VICTORY_DLSS_MODE").unwrap();
        for (value, _) in row.values.iter().filter(|(v, _)| *v != "off") {
            let note = row
                .warnings
                .iter()
                .find(|(v, _)| v == value)
                .unwrap_or_else(|| panic!("{value} has no note"))
                .1;
            assert!(note.contains("720P"), "{value}: {note}");
            // Quality is what runs for every mode but quality itself, which says so plainly.
            assert_eq!(note.contains("ACTS AS QUALITY"), *value != "quality", "{value}");
            // The menu shows three lines of its width less the "! ".
            assert!(note.len() <= 3 * 46, "{value}: too long");
        }
    }
}

#[cfg(test)]
mod launcher_rows {
    use super::*;

    #[test]
    fn console_and_ray_tracing_rows_are_restart_rows_with_listed_defaults() {
        for var in ["VICTORY_CONSOLE", "VICTORY_RAY_TRACING"] {
            let row = ITEMS.iter().find(|i| i.var == var).unwrap();
            assert_eq!(row.apply, Apply::Restart);
            assert!(row.values.iter().any(|(v, _)| *v == row.default));
        }
        // Series S is the default console, as the menu's owner asked.
        let size = ITEMS.iter().find(|i| i.var == "VICTORY_DLSS_SIZE").unwrap();
        assert_eq!((size.apply, size.default), (Apply::Restart, "game"), "opt-in, at start");
        let console = ITEMS.iter().find(|i| i.var == "VICTORY_CONSOLE").unwrap();
        assert_eq!(console.default, "series-s");
    }
}
