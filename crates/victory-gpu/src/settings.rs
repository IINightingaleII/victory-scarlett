//! The settings store: what a player can change from a menu (F1), where it is
//! kept, and whether it takes effect now or at the next start.
//!
//! - **File.** `%LOCALAPPDATA%\victory\victory-settings.txt`, or the file
//!   `VICTORY_SETTINGS_FILE` names. Plain `KEY=value` lines (`#` starts a
//!   comment). [`set`] merges into the lines already there and writes at once;
//!   an empty value removes the key (the launcher's own default applies again).
//! - **Who reads the file.** `scripts/play-scarlett.ps1`, at every start:
//!   its built-in defaults, then this file, then `-More` (last word). The
//!   running game never reads the file back; it sees the result in its
//!   environment, exactly as before this module existed. Nothing here changes
//!   behaviour unless something calls [`set`].
//! - **Live items** ([`Apply::Live`]) are read by the game from an atomic, and
//!   [`set`] stores the new value there too: the next frame uses it.
//! - **Restart items** ([`Apply::Restart`]) are read once at start (a
//!   `OnceLock` and the like). [`set`] only saves them; [`restart_required`]
//!   says whether any differs from what this run started with. `std::env::set_var`
//!   is never used to "apply" anything: it would silently do nothing for them.
//!
//! The menu (`host/menu.rs`, Shader Dev's) draws [`items`], calls [`get`] to
//! show a row and [`set`] to change it, and sets [`MENU_OPEN`] while it is shown
//! so the title's keyboard and mouse can be held back. Picture rows (DLSS and
//! the like) go into [`picture_items`].

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};

/// Set while the settings menu is shown. `victory-hle`'s input reads it to
/// hold the keyboard (and the mouse) back from the title.
pub static MENU_OPEN: AtomicBool = AtomicBool::new(false);

/// When a changed value takes effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Apply {
    /// At the next frame: the game reads it from an atomic and [`set`] stores it there.
    Live,
    /// At the next start: the game reads it once.
    Restart,
}

/// Who owns the code behind an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Perf,
    Picture,
    App,
}

/// One row of the menu.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    /// The switch, `VICTORY_...`; also its key in the file.
    pub var: &'static str,
    /// The row's label (capitals: the menu font has no small letters).
    pub label: &'static str,
    /// `(stored value, shown label)`, in the order the menu cycles them.
    pub values: &'static [(&'static str, &'static str)],
    /// What the game does when the variable is not set at all (shown then).
    pub default: &'static str,
    pub apply: Apply,
    pub owner: Owner,
    /// `(stored value, text)`: shown under the row while it holds that value.
    pub warnings: &'static [(&'static str, &'static str)],
    /// Live items: stores the value (empty: back to `default`) where the game reads it.
    pub poke: Option<fn(&str)>,
    /// Live items: the value the game uses now (else [`get`] gives the last one set here).
    pub read: Option<fn() -> String>,
}

/// Why [`set`] did not do what was asked.
#[derive(Debug)]
pub enum Error {
    /// No such item.
    UnknownVar(String),
    /// A value the item does not list (the empty value is always allowed).
    NotAllowed { var: String, value: String },
    /// Neither `VICTORY_SETTINGS_FILE` nor `LOCALAPPDATA` is set. A live item was applied anyway.
    NoFile,
    /// The file could not be written. A live item was applied anyway.
    Io(std::io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownVar(v) => write!(f, "no setting {v}"),
            Error::NotAllowed { var, value } => write!(f, "{var} has no value {value:?}"),
            Error::NoFile => f.write_str("no folder for the settings file"),
            Error::Io(e) => write!(f, "settings file not written: {e}"),
        }
    }
}

impl std::error::Error for Error {}

const ON_OFF: &[(&str, &str)] = &[("1", "ON"), ("0", "OFF")];

#[cfg(windows)]
fn poke_targets_room(value: &str) {
    crate::resource::set_targets_room_mb(value.trim().parse().unwrap_or(3072));
}
#[cfg(not(windows))]
fn poke_targets_room(_: &str) {}
#[cfg(windows)]
fn read_targets_room() -> String {
    crate::resource::targets_room_mb().to_string()
}
#[cfg(not(windows))]
fn read_targets_room() -> String {
    "3072".into()
}
#[cfg(windows)]
fn poke_room_percent(value: &str) {
    crate::resource::set_room_percent(value.trim().parse().unwrap_or(90));
}
#[cfg(not(windows))]
fn poke_room_percent(_: &str) {}
#[cfg(windows)]
fn read_room_percent() -> String {
    crate::resource::room_percent().to_string()
}
#[cfg(not(windows))]
fn read_room_percent() -> String {
    "90".into()
}

/// The performance rows. Rejected knobs (`TEXTURE_RAM_CAPS=0`, `VRAM_RAW_PCT`,
/// `UNMAP_EXACT`, `PAGE_MIGRATE`) and frame generation are not here on purpose.
static PERF: [Item; 12] = [
    Item {
        var: "VICTORY_CARD_ROOM_FOR_TARGETS_MB",
        label: "RENDER TARGET RESERVE (MB)",
        values: &[("3072", "3072"), ("1536", "1536"), ("768", "768"), ("512", "512"), ("0", "0 (NONE)")],
        default: "3072",
        apply: Apply::Live,
        owner: Owner::Perf,
        warnings: &[("0", "NO RESERVE: THE CARD CAN FILL WITH TEXTURES BEFORE TARGETS")],
        poke: Some(poke_targets_room),
        read: Some(read_targets_room),
    },
    Item {
        var: "VICTORY_TEXTURE_ROOM_PERCENT",
        label: "TEXTURE VRAM LIMIT (%)",
        values: &[("80", "80"), ("85", "85"), ("88", "88"), ("90", "90"), ("92", "92"), ("94", "94")],
        default: "90",
        apply: Apply::Live,
        owner: Owner::Perf,
        warnings: &[("94", "HIGH: LESS ROOM LEFT FOR EVERYTHING ELSE ON THE CARD")],
        poke: Some(poke_room_percent),
        read: Some(read_room_percent),
    },
    Item {
        var: "VICTORY_HEAP_PACK",
        label: "PACK TEXTURE HEAPS",
        values: ON_OFF,
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[("0", "OFF: ABOUT TWICE THE TEXTURE POP-IN INSIDE BUILDINGS")],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_COPY_NO_READBACK",
        label: "SKIP COPY READ-BACK",
        values: ON_OFF,
        default: "1",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[("1", "ON: CAN BLOTCH CHARACTER SKIN (JASON). OFF IS CLEAN")],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_ALLOCATOR_RENEW",
        label: "RENEW COMMAND ALLOCATORS",
        values: &[("65536", "ON (65536)"), ("0", "OFF")],
        default: "65536",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[("0", "OFF: FREE RAM SHRINKS IN LONG SESSIONS")],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_SEND_BY_RANGE",
        label: "SEND CARD COPIES BY RANGE",
        values: ON_OFF,
        default: "1",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_LOCK_SPLIT",
        label: "SPLIT DESCRIPTOR LOCKS",
        values: ON_OFF,
        default: "1",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_PIPELINE_BOOK",
        label: "KEEP A BOOK OF PIPELINES",
        values: ON_OFF,
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_TEXTURE_NO_WAIT",
        label: "TEXTURE NO WAIT",
        values: ON_OFF,
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_ASYNC_SUBMIT",
        label: "ASYNC SUBMIT",
        values: ON_OFF,
        default: "0",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_JOIN_PARTS",
        label: "JOIN PARTS",
        values: &[("8", "8"), ("1", "1 (OFF)")],
        default: "1",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
    Item {
        var: "VICTORY_FRAME_LOG",
        label: "FRAME LOG (DIAGNOSTICS)",
        values: ON_OFF,
        default: "1",
        apply: Apply::Restart,
        owner: Owner::Perf,
        warnings: &[],
        poke: None,
        read: None,
    },
];

/// The performance rows (Perf Dev).
pub fn perf_items() -> &'static [Item] {
    &PERF
}

/// The picture rows (Shader Dev): DLSS mode and model, overlay, and so on.
///
/// Empty for now. To add rows, return a `static` array of [`Item`] from here
/// (`owner: Owner::Picture`). A [`Apply::Live`] row needs `poke` (stores the new
/// value where the game reads it; `""` means back to `default`) and, ideally,
/// `read` (the value in use now); a [`Apply::Restart`] row needs neither. Values
/// are the strings the launcher/env already understand (`VICTORY_DLSS_MODE`
/// takes `quality`, ...), because the file is merged into the environment at start.
pub fn picture_items() -> &'static [Item] {
    &crate::picture_items::ITEMS
}

/// Every row: [`perf_items`] then [`picture_items`].
pub fn items() -> &'static [Item] {
    static ALL: OnceLock<Vec<Item>> = OnceLock::new();
    ALL.get_or_init(|| perf_items().iter().chain(picture_items()).copied().collect())
}

fn find(var: &str) -> Option<&'static Item> {
    items().iter().find(|i| i.var == var)
}

/// Where the settings are kept: `VICTORY_SETTINGS_FILE`, else
/// `%LOCALAPPDATA%\victory\victory-settings.txt`.
pub fn settings_path() -> Option<PathBuf> {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    var("VICTORY_SETTINGS_FILE").or_else(|| var("LOCALAPPDATA").map(|dir| dir.join("victory").join("victory-settings.txt")))
}

/// The `VICTORY_*` keys of a settings text (a later line wins; comments and others are ignored).
/// (The launcher does this in PowerShell; here it is for the tests.)
#[cfg(test)]
pub(crate) fn parse(text: &str) -> BTreeMap<String, String> {
    text.lines().filter_map(line_pair).collect()
}

fn line_pair(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    (key.starts_with("VICTORY_") && key.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_'))
        .then(|| (key.to_owned(), value.trim().to_owned()))
}

const HEADER: &str = "# Saved by the settings menu (F1). scripts\\play-scarlett.ps1 applies these over its defaults at every start; -More wins. Delete a line to go back to the launcher's value.";

/// `text` with `key` set to `value`: other lines (comments too) stay where they are, the key's
/// own lines go, and the new one is added at the end. An empty value only removes the key.
pub(crate) fn merge(text: &str, key: &str, value: &str) -> String {
    let eol = if text.contains("\r\n") || text.is_empty() { "\r\n" } else { "\n" };
    let mut out: Vec<&str> = text.lines().filter(|l| line_pair(l).is_none_or(|(k, _)| k != key)).collect();
    if out.iter().all(|l| l.trim().is_empty()) {
        out.clear();
        out.push(HEADER);
    }
    let line = format!("{key}={value}");
    if !value.is_empty() {
        out.push(&line);
    }
    let mut text = out.join(eol);
    text.push_str(eol);
    text
}

/// Serialises writes of the file from this process.
static FILE: Mutex<()> = Mutex::new(());

fn write_merged(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let _held = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let old = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, merge(&old, key, value))?;
    std::fs::rename(&tmp, path)
}

/// Values set in this run, by switch: a live item's last one, a restart item's pending one
/// (empty: the launcher's value at the next start).
static SET: Mutex<BTreeMap<&'static str, String>> = Mutex::new(BTreeMap::new());

fn started(item: &Item) -> String {
    std::env::var(item.var).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty()).unwrap_or_else(|| item.default.to_owned())
}

/// The value of `var` now: a live item's from the game, a restart item's as it will be
/// after the next start (what was set, else what this run started with, else the default).
/// An unknown `var` gives its environment value, or `""`.
pub fn get(var: &str) -> String {
    let Some(item) = find(var) else {
        return std::env::var(var).unwrap_or_default();
    };
    if item.apply == Apply::Live
        && let Some(read) = item.read
    {
        return read();
    }
    match SET.lock().unwrap_or_else(|e| e.into_inner()).get(item.var) {
        Some(v) if !v.is_empty() => v.clone(),
        _ => started(item),
    }
}

/// Changes `var` and saves it at once ([`settings_path`]). A live item also takes effect now.
/// The empty value removes the key from the file (a live item goes back to its default).
/// Returns how the change applies; on a file error a live item has still been applied.
pub fn set(var: &str, value: &str) -> Result<Apply, Error> {
    set_in(settings_path().as_deref(), var, value)
}

pub(crate) fn set_in(path: Option<&Path>, var: &str, value: &str) -> Result<Apply, Error> {
    let item = find(var).ok_or_else(|| Error::UnknownVar(var.to_owned()))?;
    let value = value.trim();
    if !value.is_empty() && !item.values.iter().any(|(v, _)| *v == value) {
        return Err(Error::NotAllowed { var: var.to_owned(), value: value.to_owned() });
    }
    if item.apply == Apply::Live
        && let Some(poke) = item.poke
    {
        poke(if value.is_empty() { item.default } else { value });
    }
    SET.lock().unwrap_or_else(|e| e.into_inner()).insert(item.var, value.to_owned());
    let path = path.ok_or(Error::NoFile)?;
    write_merged(path, item.var, value).map_err(Error::Io)?;
    tracing::info!(var = item.var, value, apply = ?item.apply, "settings: saved");
    Ok(item.apply)
}

/// A restart item that was set in this run to something other than what the run started with
/// (or removed from the file, which the launcher answers with its own value).
pub fn restart_required() -> bool {
    let set = SET.lock().unwrap_or_else(|e| e.into_inner());
    set.iter().any(|(var, value)| {
        find(var).is_some_and(|item| item.apply == Apply::Restart && (value.is_empty() || *value != started(item)))
    })
}

/// The warning for `var` at `value`, if the item has one (for the line under the row).
pub fn warning(var: &str, value: &str) -> Option<&'static str> {
    find(var)?.warnings.iter().find(|(v, _)| *v == value).map(|(_, text)| *text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_reads_victory_keys_only_and_the_last_line_wins() {
        let m = parse("# c\r\nVICTORY_A=1\r\n  VICTORY_B = two \r\nOTHER=3\r\nVICTORY_A=9\r\nnot a line\r\nVICTORY_lower=1\r\nVICTORY_C=\r\n");
        assert_eq!(m.get("VICTORY_A").map(String::as_str), Some("9"));
        assert_eq!(m.get("VICTORY_B").map(String::as_str), Some("two"));
        assert_eq!(m.get("VICTORY_C").map(String::as_str), Some(""));
        assert_eq!(m.len(), 3, "{m:?}");
    }

    #[test]
    fn merge_replaces_adds_keeps_comments_and_removes_on_empty() {
        let first = merge("", "VICTORY_A", "1");
        assert!(first.starts_with("# Saved by the settings menu"));
        assert_eq!(parse(&first).len(), 1);
        let text = "# mine\r\nVICTORY_A=1\r\nVICTORY_B=2\r\n";
        let m = merge(text, "VICTORY_A", "5");
        assert_eq!(m, "# mine\r\nVICTORY_B=2\r\nVICTORY_A=5\r\n");
        let m = merge(&m, "VICTORY_C", "7");
        assert_eq!(parse(&m).len(), 3);
        let m = merge(&m, "VICTORY_B", "");
        assert_eq!(m, "# mine\r\nVICTORY_A=5\r\nVICTORY_C=7\r\n");
        // Unix line ends stay Unix.
        assert_eq!(merge("VICTORY_A=1\nVICTORY_B=2\n", "VICTORY_A", "3"), "VICTORY_B=2\nVICTORY_A=3\n");
        // Removing the last key leaves the header, not an empty file.
        assert!(merge("VICTORY_A=1\r\n", "VICTORY_A", "").starts_with('#'));
    }

    #[test]
    fn items_have_no_duplicates_and_defaults_and_warnings_are_listed_values() {
        let all = items();
        for (i, a) in all.iter().enumerate() {
            assert!(a.var.starts_with("VICTORY_"), "{}", a.var);
            assert!(all[i + 1..].iter().all(|b| b.var != a.var), "{} twice", a.var);
            assert!(!a.values.is_empty());
            assert!(a.values.iter().any(|(v, _)| *v == a.default), "{} default {}", a.var, a.default);
            for (v, _) in a.warnings {
                assert!(a.values.iter().any(|(x, _)| x == v), "{} warning for {v}", a.var);
            }
            assert_eq!(a.apply == Apply::Live, a.poke.is_some(), "{}", a.var);
            for (_, label) in a.values {
                assert!(label.bytes().all(|b| !b.is_ascii_lowercase()), "{label}");
            }
        }
        assert!(picture_items().iter().all(|i| i.owner == Owner::Picture));
        for rejected in ["VICTORY_TEXTURE_RAM_CAPS", "VICTORY_VRAM_RAW_PCT", "VICTORY_UNMAP_EXACT", "VICTORY_PAGE_MIGRATE", "VICTORY_FRAMEGEN"] {
            assert!(find(rejected).is_none(), "{rejected}");
        }
    }

    #[test]
    fn set_saves_rejects_and_tracks_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("victory-settings.txt");
        // create_dir_all on first save.
        assert!(matches!(set_in(Some(&path), "VICTORY_HEAP_PACK", "0"), Ok(Apply::Restart)));
        assert_eq!(parse(&std::fs::read_to_string(&path).unwrap()).get("VICTORY_HEAP_PACK").map(String::as_str), Some("0"));
        assert_eq!(get("VICTORY_HEAP_PACK"), "0");
        // Not a value the row lists, and not a row at all.
        assert!(matches!(set_in(Some(&path), "VICTORY_HEAP_PACK", "banana"), Err(Error::NotAllowed { .. })));
        assert!(matches!(set_in(Some(&path), "VICTORY_NOPE", "1"), Err(Error::UnknownVar(_))));
        assert!(matches!(set_in(None, "VICTORY_LOCK_SPLIT", "0"), Err(Error::NoFile)));
        // Empty removes the key from the file.
        set_in(Some(&path), "VICTORY_HEAP_PACK", "").unwrap();
        assert!(!parse(&std::fs::read_to_string(&path).unwrap()).contains_key("VICTORY_HEAP_PACK"));
        // A pending restart item is reported; going back to what the run started with clears it.
        let item = find("VICTORY_JOIN_PARTS").unwrap();
        let same = started(item);
        let other = item.values.iter().map(|(v, _)| *v).find(|v| *v != same).unwrap();
        set_in(Some(&path), item.var, other).unwrap();
        assert!(restart_required());
        set_in(Some(&path), item.var, &same).unwrap();
        // (The two above left pending items of their own.)
        SET.lock().unwrap().remove("VICTORY_HEAP_PACK");
        SET.lock().unwrap().remove("VICTORY_LOCK_SPLIT");
        assert!(!restart_required());
    }

    #[test]
    fn warnings_follow_the_value() {
        assert!(warning("VICTORY_COPY_NO_READBACK", "1").is_some());
        assert!(warning("VICTORY_COPY_NO_READBACK", "0").is_none());
        assert!(warning("VICTORY_HEAP_PACK", "0").is_some());
        assert!(warning("VICTORY_HEAP_PACK", "1").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn set_updates_the_atomics_and_an_empty_value_goes_back_to_the_default() {
        let before = (crate::resource::targets_room_mb(), crate::resource::room_percent());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("victory-settings.txt");
        assert!(matches!(set_in(Some(&path), "VICTORY_CARD_ROOM_FOR_TARGETS_MB", "512"), Ok(Apply::Live)));
        assert_eq!(crate::resource::targets_room_mb(), 512);
        assert_eq!(get("VICTORY_CARD_ROOM_FOR_TARGETS_MB"), "512");
        assert!(matches!(set_in(Some(&path), "VICTORY_TEXTURE_ROOM_PERCENT", "94"), Ok(Apply::Live)));
        assert_eq!(crate::resource::room_percent(), 94);
        assert_eq!(get("VICTORY_TEXTURE_ROOM_PERCENT"), "94");
        let saved = parse(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(saved.get("VICTORY_CARD_ROOM_FOR_TARGETS_MB").map(String::as_str), Some("512"));
        assert_eq!(saved.get("VICTORY_TEXTURE_ROOM_PERCENT").map(String::as_str), Some("94"));
        set_in(Some(&path), "VICTORY_CARD_ROOM_FOR_TARGETS_MB", "").unwrap();
        assert_eq!(crate::resource::targets_room_mb(), 3072);
        // Put the process back as it was for the other tests.
        crate::resource::set_targets_room_mb(before.0);
        crate::resource::set_room_percent(before.1);
    }
}