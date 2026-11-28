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

const DLSS_NOTE: &str = "SERIES S ONLY. THE GAME KEEPS ITS RENDER SIZE, SO THE MODE USED FOLLOWS IT. NEEDS THE NVIDIA FILES";

/// The picture rows.
pub(crate) static ITEMS: [Item; 4] = [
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
            ("dlaa", DLSS_NOTE),
            ("quality", DLSS_NOTE),
            ("balanced", DLSS_NOTE),
            ("performance", DLSS_NOTE),
            ("ultraperformance", DLSS_NOTE),
        ],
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
                "NEEDS A DLSS MODE SET AT START (RESTART). OFF HANDS THE UPSCALE BACK TO THE GAME FSR",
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
];
