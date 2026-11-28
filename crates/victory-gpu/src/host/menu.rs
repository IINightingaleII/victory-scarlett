//! The F1 settings menu (diagnostics builds, as the statistics box is): the rows of
//! [`crate::settings::items`] grouped by owner, drawn over the picture as that box is (its dot
//! font and its pass, `host/panel.rs`).
//!
//! Keys: `F1` shows and hides it; `Up`/`Down` pick a row, `Left`/`Right`/`Enter` change its
//! value (`Left` back, the others on, round the list), `Delete` or `Backspace` resets the row to
//! the launcher's value, `Esc` closes. The last line of the list, RESET ALL TO DEFAULT, resets
//! every row with `Enter` pressed twice in a row (the first press only asks). `F11` and `Insert` are not taken. The key-downs come from
//! our window's messages (`crate::shell::take_menu_keys`), and, until a message of them has ever
//! come (a title that pumps no key messages), from polling, as the box's `Insert` does.
//!
//! While it is shown [`crate::settings::MENU_OPEN`] is set, which the title's input module reads
//! to hold the keyboard back (a real gamepad is left alone); it stays set a moment after the
//! close so that the `Esc` that closed it does not open the title's own menu.
//!
//! A change is made with [`crate::settings::set`]: a live row takes effect at once and every
//! row is saved to the settings file the launcher reads at the next start. A file that cannot
//! be written does not undo a live change: the menu says so. A banner says when something
//! changed needs a restart.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::ID3D12Resource;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_BACK, VK_DELETE, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_UP,
};

use super::panel::{
    self, COLUMNS, INK_DIM, INK_GOOD, INK_HEAD, INK_WARN, INK_WHITE, Line, PLAIN_LINES, Pass,
};
use super::{Host, HostList};
use crate::settings::{self, Apply, Error, Item, Owner};

/// How long [`crate::settings::MENU_OPEN`] stays set after the close.
const HOLD: Duration = Duration::from_millis(300);

/// Lines under the rows for the warning of the row picked, and the one after them for the note.
const WARNING_LINES: usize = 3;
/// The lines that are not rows: the title, two of help, the banner, the warning, the note.
const FIXED_LINES: usize = 4 + WARNING_LINES + 1;

/// What the menu reads and changes: [`crate::settings`], or something else in the tests.
pub(super) trait Store {
    fn items(&self) -> &'static [Item];
    fn get(&self, var: &str) -> String;
    fn set(&mut self, var: &str, value: &str) -> Result<Apply, Error>;
    fn warning(&self, var: &str, value: &str) -> Option<&'static str>;
    fn restart_required(&self) -> bool;
}

/// The real settings.
struct Real;

impl Store for Real {
    fn items(&self) -> &'static [Item] {
        settings::items()
    }
    fn get(&self, var: &str) -> String {
        settings::get(var)
    }
    fn set(&mut self, var: &str, value: &str) -> Result<Apply, Error> {
        settings::set(var, value)
    }
    fn warning(&self, var: &str, value: &str) -> Option<&'static str> {
        settings::warning(var, value)
    }
    fn restart_required(&self) -> bool {
        settings::restart_required()
    }
}

/// A key the menu acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Key {
    Toggle,
    Up,
    Down,
    Left,
    Right,
    Enter,
    Reset,
    Close,
}

/// The virtual keys of [`Key`]s. Not `F11` (fullscreen) or `Insert` (the statistics box).
const WATCHED: [u16; 9] = [
    VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_DELETE, VK_BACK, VK_ESCAPE,
];

pub(super) fn key_of(vk: u16) -> Option<Key> {
    Some(match vk {
        VK_F1 => Key::Toggle,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_RETURN => Key::Enter,
        VK_DELETE | VK_BACK => Key::Reset,
        VK_ESCAPE => Key::Close,
        _ => return None,
    })
}

/// The value after (`step` 1) or before (`-1`) `current` in the item's list, round it. A value
/// the list does not have (a launcher's own, say): forward goes to the first, back to the last.
fn next_value(item: &Item, current: &str, step: isize) -> &'static str {
    let n = item.values.len() as isize;
    let i = match item.values.iter().position(|(v, _)| *v == current) {
        Some(i) => (i as isize + step).rem_euclid(n),
        None if step > 0 => 0,
        None => n - 1,
    };
    item.values[i as usize].0
}

/// `text` as the font shows it: capitals, and a space for a character it has no dots for.
fn sanitize(text: &str) -> String {
    text.chars()
        .map(|c| {
            let c = c.to_ascii_uppercase();
            if c.is_ascii_uppercase() || c.is_ascii_digit() || ".,:/-+=_%()[]<>|! ".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect()
}

/// `text` cut to `width` characters, or padded with spaces to it.
fn fit(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    while out.len() < width {
        out.push(' ');
    }
    out
}

/// `text` as at most `most` lines of at most `width` characters, broken between words (the last
/// line is cut when the text is longer).
fn wrap(text: &str, width: usize, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(line) = out.last_mut()
            && line.len() + 1 + word.len() <= width
        {
            line.push(' ');
            line.push_str(word);
        } else if out.len() < most {
            out.push(word.chars().take(width).collect());
        } else {
            break;
        }
    }
    out
}

fn owner_name(owner: Owner) -> &'static str {
    match owner {
        Owner::Perf => "PERFORMANCE",
        Owner::Picture => "PICTURE",
        Owner::App => "APP",
    }
}

/// A line of the list: a group's heading or a row (its index in the items).
enum Entry {
    Heading(Owner),
    Row(usize),
    /// The line after the rows: every row back to the launcher's value.
    ResetAll,
}

/// What is picked and the last thing said; no drawing in it.
pub(super) struct State {
    /// The row picked; one past the last is the reset-all line.
    at: usize,
    /// Reset-all was asked once: the next `Enter` does it.
    armed: bool,
    /// The note under the warning, and its colour.
    note: Option<Line>,
}

impl State {
    pub(super) const fn new() -> State {
        State { at: 0, armed: false, note: None }
    }

    /// Acts on `key` (not [`Key::Toggle`] or [`Key::Close`]: the menu's own).
    pub(super) fn key(&mut self, key: Key, store: &mut dyn Store) {
        let n = store.items().len();
        if n == 0 {
            return;
        }
        // The rows and the reset-all line.
        let lines = n + 1;
        let on_reset_all = self.at == n;
        match key {
            Key::Up => self.at = (self.at + lines - 1) % lines,
            Key::Down => self.at = (self.at + 1) % lines,
            Key::Left | Key::Right | Key::Enter if on_reset_all => self.reset_all(store),
            Key::Left => self.change(store, -1),
            Key::Right | Key::Enter => self.change(store, 1),
            Key::Reset if on_reset_all => {}
            Key::Reset => self.reset(store),
            Key::Toggle | Key::Close => {}
        }
        // Anything but the second ask drops the first.
        if !(on_reset_all && matches!(key, Key::Left | Key::Right | Key::Enter)) {
            self.armed = false;
        }
        if matches!(key, Key::Up | Key::Down) {
            self.note = None;
        }
    }

    /// The first ask says what it does; the second resets every row ([`Store::set`] with the
    /// empty value: the launcher's own value at the next start, a live row's default now).
    fn reset_all(&mut self, store: &mut dyn Store) {
        if !self.armed {
            self.armed = true;
            self.note = Some((
                "PRESS ENTER AGAIN TO RESET EVERY ROW".to_owned(),
                INK_WARN,
            ));
            return;
        }
        let mut restart_rows = 0;
        let mut failed: Option<Error> = None;
        for item in store.items() {
            match store.set(item.var, "") {
                Ok(Apply::Restart) => restart_rows += 1,
                Ok(Apply::Live) => {}
                Err(e) => {
                    failed.get_or_insert(e);
                }
            }
        }
        let (text, ink) = match failed {
            Some(Error::NoFile) => (
                "RESET, NOT SAVED: NO FOLDER FOR THE SETTINGS FILE".to_owned(),
                INK_WARN,
            ),
            Some(e) => (format!("RESET, NOT ALL SAVED: {e}"), INK_WARN),
            None if restart_rows > 0 => (
                format!("ALL RESET. {restart_rows} [R] ROWS TAKE EFFECT AT THE NEXT START"),
                INK_GOOD,
            ),
            None => ("ALL RESET".to_owned(), INK_GOOD),
        };
        self.note = Some((fit(&sanitize(&text), COLUMNS as usize).trim_end().to_owned(), ink));
    }

    fn change(&mut self, store: &mut dyn Store, step: isize) {
        let Some(item) = store.items().get(self.at) else {
            return;
        };
        let current = store.get(item.var);
        let next = next_value(item, &current, step);
        self.note = Some(Self::said(item, store.set(item.var, next), "SAVED"));
    }

    fn reset(&mut self, store: &mut dyn Store) {
        let Some(item) = store.items().get(self.at) else {
            return;
        };
        let said = Self::said(item, store.set(item.var, ""), "RESET");
        self.note = Some(said);
    }

    /// What to tell of a [`Store::set`]. A live item that could not be saved is applied all the
    /// same, and nothing is undone.
    fn said(item: &Item, result: Result<Apply, Error>, done: &str) -> Line {
        let live = item.apply == Apply::Live;
        let (text, ink) = match result {
            Ok(Apply::Live) => (format!("{done}. APPLIED NOW"), INK_GOOD),
            Ok(Apply::Restart) => (format!("{done}. TAKES EFFECT AT THE NEXT START"), INK_GOOD),
            Err(Error::NoFile) if live => (
                "APPLIED NOW, NOT SAVED: NO FOLDER FOR THE FILE".to_owned(),
                INK_WARN,
            ),
            Err(Error::NoFile) => (
                "NOT SAVED: NO FOLDER FOR THE SETTINGS FILE".to_owned(),
                INK_WARN,
            ),
            Err(Error::Io(e)) if live => (format!("APPLIED NOW, NOT SAVED: {e}"), INK_WARN),
            Err(Error::Io(e)) => (format!("NOT SAVED: {e}"), INK_WARN),
            Err(e) => (format!("NOT CHANGED: {e}"), INK_WARN),
        };
        (
            fit(&sanitize(&text), COLUMNS as usize)
                .trim_end()
                .to_owned(),
            ink,
        )
    }

    /// The menu's lines: at most [`PLAIN_LINES`], the rows scrolled to keep the one picked.
    pub(super) fn lines(&self, store: &dyn Store) -> Vec<Line> {
        let items = store.items();
        let columns = COLUMNS as usize;
        let mut out: Vec<Line> = Vec::with_capacity(PLAIN_LINES as usize);
        out.push((
            format!(
                "VICTORY SETTINGS  ROW {}/{}  [F1]",
                (self.at + 1).min(items.len() + 1),
                items.len() + 1
            ),
            INK_HEAD,
        ));
        out.push(("UP/DOWN PICK  LEFT/RIGHT/ENTER CHANGE".to_owned(), INK_DIM));
        out.push((
            "DEL RESET ROW  ESC/F1 CLOSE  [R] = AT NEXT START".to_owned(),
            INK_DIM,
        ));
        out.push(if store.restart_required() {
            (
                "RESTART THE GAME TO APPLY THE [R] CHANGES".to_owned(),
                INK_WARN,
            )
        } else {
            ("NO RESTART NEEDED".to_owned(), INK_DIM)
        });
        // The list: a heading where the owner changes.
        let mut entries: Vec<Entry> = Vec::with_capacity(items.len() + 3);
        for (i, item) in items.iter().enumerate() {
            if i == 0 || items[i - 1].owner != item.owner {
                entries.push(Entry::Heading(item.owner));
            }
            entries.push(Entry::Row(i));
        }
        entries.push(Entry::ResetAll);
        let room = (PLAIN_LINES as usize).saturating_sub(FIXED_LINES).max(1);
        let picked = entries
            .iter()
            .position(|e| match e {
                Entry::Row(i) => *i == self.at,
                Entry::ResetAll => self.at == items.len(),
                Entry::Heading(_) => false,
            })
            .unwrap_or(0);
        let start = picked
            .saturating_sub(room / 2)
            .min(entries.len().saturating_sub(room));
        for entry in entries.iter().skip(start).take(room) {
            match entry {
                Entry::Heading(owner) => {
                    out.push((format!("-- {} --", owner_name(*owner)), INK_DIM))
                }
                Entry::ResetAll => {
                    let picked = self.at == items.len();
                    out.push((
                        format!("{}RESET ALL TO DEFAULT", if picked { "> " } else { "  " }),
                        if picked { INK_HEAD } else { INK_WHITE },
                    ));
                }
                Entry::Row(i) => {
                    let item = &items[*i];
                    let value = store.get(item.var);
                    let shown = item
                        .values
                        .iter()
                        .find(|(v, _)| *v == value)
                        .map_or(value.as_str(), |(_, label)| *label);
                    let marker = if *i == self.at { "> " } else { "  " };
                    let tag = if item.apply == Apply::Restart {
                        "[R]"
                    } else {
                        "   "
                    };
                    let text = format!(
                        "{marker}{}{}{tag}",
                        fit(&sanitize(item.label), 27),
                        fit(&sanitize(shown), 17)
                    );
                    let ink = if *i == self.at {
                        INK_HEAD
                    } else if store.warning(item.var, &value).is_some() {
                        INK_WARN
                    } else {
                        INK_WHITE
                    };
                    out.push((fit(&text, columns).trim_end().to_owned(), ink));
                }
            }
        }
        // The warning of the row picked, then the note.
        let warning = match items.get(self.at) {
            Some(item) => store
                .warning(item.var, &store.get(item.var))
                .map(|w| wrap(&sanitize(w), columns - 2, WARNING_LINES))
                .unwrap_or_default(),
            None => wrap(
                "ENTER TWICE: EVERY ROW BACK TO THE LAUNCHER VALUE",
                columns - 2,
                WARNING_LINES,
            ),
        };
        for k in 0..WARNING_LINES {
            out.push((
                warning
                    .get(k)
                    .map_or_else(String::new, |l| format!("! {l}")),
                INK_WARN,
            ));
        }
        out.push(self.note.clone().unwrap_or_default());
        out
    }
}

/// The menu of a presenter.
pub(super) struct Menu {
    state: State,
    open: bool,
    /// Where "shown" is published (the real one is [`settings::MENU_OPEN`]).
    flag: &'static AtomicBool,
    /// The flag stays set until then after the close.
    hold_until: Option<Instant>,
    /// A key message ever came: no polling then.
    messages: bool,
    /// Polled keys' last state.
    down: [bool; WATCHED.len()],
    lines: Vec<Line>,
    /// What the pass has uploaded.
    painted: Vec<Line>,
    pass: Option<Pass>,
    failed: bool,
}

impl Menu {
    pub(super) fn new() -> Menu {
        Menu::with_flag(&settings::MENU_OPEN)
    }

    fn with_flag(flag: &'static AtomicBool) -> Menu {
        Menu {
            state: State::new(),
            open: false,
            flag,
            hold_until: None,
            messages: false,
            down: [false; WATCHED.len()],
            lines: Vec::new(),
            painted: Vec::new(),
            pass: None,
            failed: false,
        }
    }

    /// A frame was presented: act on the keys, publish whether it is shown, and lay out the
    /// lines for [`Menu::draw`].
    pub(super) fn frame(&mut self) {
        let mut keys = crate::shell::take_menu_keys();
        if !keys.is_empty() {
            self.messages = true;
        } else if !self.messages {
            keys = self.polled();
        }
        self.act(&keys, &mut Real, Instant::now());
        if self.open {
            self.lines = self.state.lines(&Real);
        }
    }

    /// Keys went down (virtual-key codes, oldest first) at `now`.
    fn act(&mut self, keys: &[u16], store: &mut dyn Store, now: Instant) {
        for key in keys.iter().filter_map(|&vk| key_of(vk)) {
            match (key, self.open) {
                (Key::Toggle, open) => self.set_open(!open, now),
                (_, false) => {}
                (Key::Close, true) => self.set_open(false, now),
                (key, true) => self.state.key(key, store),
            }
        }
        let held = self.hold_until.is_some_and(|t| now < t);
        self.flag.store(self.open || held, Ordering::Relaxed);
    }

    fn set_open(&mut self, open: bool, now: Instant) {
        if open == self.open {
            return;
        }
        self.open = open;
        if open {
            self.hold_until = None;
            self.state.note = None;
            self.state.armed = false;
            // Held from the key-down on, not from the next frame.
            self.flag.store(true, Ordering::Relaxed);
        } else {
            self.hold_until = Some(now + HOLD);
            self.lines.clear();
        }
        tracing::info!("settings menu {}", if open { "shown" } else { "hidden" });
    }

    /// Key-downs seen by asking the keyboard (only while our window is in front): all the keys
    /// while shown, `F1` while not.
    fn polled(&mut self) -> Vec<u16> {
        let ours = panel::ours_in_front();
        let mut out = Vec::new();
        for (i, &vk) in WATCHED.iter().enumerate() {
            if !self.open && vk != VK_F1 {
                self.down[i] = false;
                continue;
            }
            // SAFETY: a plain query.
            let now = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
            if now && !self.down[i] {
                out.push(vk);
            }
            self.down[i] = now;
        }
        out
    }

    /// Records the menu drawn onto `back`, a buffer of the swap chain of that size and format in
    /// the state to be copied into (left in it). Shown, the middle of the picture.
    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        if !self.open || self.failed || self.lines.is_empty() {
            return;
        }
        // Not the title's: the frame recorder leaves it out.
        let _ours = crate::replay::record::unrecorded();
        if self.pass.as_ref().is_none_or(|p| p.format() != format) {
            // (What the card may still read stays: a format changes once or twice in a run.)
            std::mem::forget(self.pass.take());
            match Pass::new(host, format) {
                Ok(pass) => self.pass = Some(pass),
                Err(e) => {
                    tracing::warn!(error = %e, format = format.0, "settings menu not made; it stays hidden");
                    self.failed = true;
                    return;
                }
            }
            self.painted.clear();
        }
        let Some(pass) = &mut self.pass else { return };
        if self.painted != self.lines {
            let (picture, h) = panel::paint_plain(&self.lines);
            pass.write_picture(&picture, h);
            self.painted.clone_from(&self.lines);
        }
        pass.record_at(
            host,
            &list.list,
            back,
            (width, height),
            panel::scale(height),
            true,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn noop(_: &str) {}

    const OFF_ON: &[(&str, &str)] = &[("0", "OFF"), ("1", "ON")];
    static FAKE: [Item; 4] = [
        Item {
            var: "VICTORY_T_LIVE",
            label: "A LIVE ROW",
            values: &[("3072", "3072"), ("1536", "1536"), ("0", "0 (NONE)")],
            default: "3072",
            apply: Apply::Live,
            owner: Owner::Perf,
            warnings: &[(
                "0",
                "NO RESERVE: THE CARD CAN FILL WITH TEXTURES BEFORE TARGETS, AND THEN A LONG TEXT THAT GOES ON AND ON AND ON AND ON AND ON AND ON AND ON AND ON AND ON AND ON",
            )],
            poke: Some(noop),
            read: None,
        },
        Item {
            var: "VICTORY_T_RESTART",
            label: "A RESTART ROW",
            values: OFF_ON,
            default: "0",
            apply: Apply::Restart,
            owner: Owner::Perf,
            warnings: &[],
            poke: None,
            read: None,
        },
        Item {
            var: "VICTORY_T_MODE",
            label: "DLSS MODE",
            values: &[
                ("off", "OFF (GAME FSR)"),
                ("dlaa", "DLAA"),
                ("quality", "QUALITY"),
            ],
            default: "off",
            apply: Apply::Restart,
            owner: Owner::Picture,
            warnings: &[("quality", "SERIES S ONLY.")],
            poke: None,
            read: None,
        },
        Item {
            var: "VICTORY_T_OVERLAY",
            label: "OVERLAY",
            values: OFF_ON,
            default: "0",
            apply: Apply::Live,
            owner: Owner::Picture,
            warnings: &[],
            poke: Some(noop),
            read: None,
        },
    ];

    #[derive(Clone, Copy, PartialEq)]
    enum Fail {
        No,
        NoFile,
        Io,
    }

    struct Fake {
        items: &'static [Item],
        values: BTreeMap<&'static str, String>,
        calls: Vec<(String, String)>,
        fail: Fail,
        restart: bool,
    }

    impl Fake {
        fn new(items: &'static [Item]) -> Fake {
            Fake {
                items,
                values: BTreeMap::new(),
                calls: Vec::new(),
                fail: Fail::No,
                restart: false,
            }
        }
    }

    impl Store for Fake {
        fn items(&self) -> &'static [Item] {
            self.items
        }
        fn get(&self, var: &str) -> String {
            let item = self.items.iter().find(|i| i.var == var).unwrap();
            self.values
                .get(item.var)
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| item.default.to_owned())
        }
        fn set(&mut self, var: &str, value: &str) -> Result<Apply, Error> {
            let item = self
                .items
                .iter()
                .find(|i| i.var == var)
                .ok_or_else(|| Error::UnknownVar(var.into()))?;
            if !value.is_empty() && !item.values.iter().any(|(v, _)| *v == value) {
                return Err(Error::NotAllowed {
                    var: var.into(),
                    value: value.into(),
                });
            }
            // As the real one: kept first, then the file.
            self.values.insert(item.var, value.to_owned());
            self.calls.push((var.to_owned(), value.to_owned()));
            match self.fail {
                Fail::No => Ok(item.apply),
                Fail::NoFile => Err(Error::NoFile),
                Fail::Io => Err(Error::Io(std::io::Error::other("disk full"))),
            }
        }
        fn warning(&self, var: &str, value: &str) -> Option<&'static str> {
            self.items
                .iter()
                .find(|i| i.var == var)?
                .warnings
                .iter()
                .find(|(v, _)| *v == value)
                .map(|(_, t)| *t)
        }
        fn restart_required(&self) -> bool {
            self.restart
        }
    }

    fn check_lines(lines: &[Line]) {
        assert!(lines.len() <= PLAIN_LINES as usize, "{} lines", lines.len());
        for (text, _) in lines {
            assert!(
                text.len() <= COLUMNS as usize,
                "{text:?} is {} long",
                text.len()
            );
            for c in text.bytes() {
                assert_ne!(
                    panel::glyph(c.to_ascii_uppercase()),
                    panel::glyph(b'#'),
                    "{text:?}: {:?} has no dots",
                    c as char
                );
            }
        }
    }

    #[test]
    fn values_cycle_both_ways_round_the_list() {
        let item = &FAKE[0];
        assert_eq!(next_value(item, "3072", 1), "1536");
        assert_eq!(next_value(item, "0", 1), "3072");
        assert_eq!(next_value(item, "3072", -1), "0");
        assert_eq!(next_value(item, "1536", -1), "3072");
        // A value the list lacks: forward the first, back the last.
        assert_eq!(next_value(item, "999", 1), "3072");
        assert_eq!(next_value(item, "999", -1), "0");
        // Whole circles come back.
        let mut v = "3072";
        for _ in 0..item.values.len() {
            v = next_value(item, v, 1);
        }
        assert_eq!(v, "3072");
    }

    #[test]
    fn up_and_down_wrap_and_left_right_enter_change_the_row_picked() {
        let mut store = Fake::new(&FAKE);
        let mut state = State::new();
        // Up from the first row lands on the reset-all line, one past the last row.
        state.key(Key::Up, &mut store);
        assert_eq!(state.at, FAKE.len());
        state.key(Key::Down, &mut store);
        assert_eq!(state.at, 0);
        state.key(Key::Right, &mut store);
        state.key(Key::Enter, &mut store);
        state.key(Key::Left, &mut store);
        assert_eq!(
            store.calls,
            [
                ("VICTORY_T_LIVE", "1536"),
                ("VICTORY_T_LIVE", "0"),
                ("VICTORY_T_LIVE", "1536")
            ]
            .map(|(a, b)| (a.to_owned(), b.to_owned()))
        );
        // Only listed values are ever sent: the store would refuse others.
        assert!(
            state
                .note
                .as_ref()
                .is_some_and(|(t, ink)| t.contains("APPLIED NOW") && *ink == INK_GOOD)
        );
        // Moving clears the note.
        state.key(Key::Down, &mut store);
        assert!(state.note.is_none());
    }

    #[test]
    fn reset_sends_the_empty_value() {
        let mut store = Fake::new(&FAKE);
        let mut state = State::new();
        state.key(Key::Down, &mut store);
        state.key(Key::Right, &mut store);
        assert_eq!(store.get("VICTORY_T_RESTART"), "1");
        assert!(state.note.as_ref().unwrap().0.contains("NEXT START"));
        state.key(Key::Reset, &mut store);
        assert_eq!(
            store.calls.last().unwrap(),
            &("VICTORY_T_RESTART".to_owned(), String::new())
        );
        assert_eq!(store.get("VICTORY_T_RESTART"), "0");
        assert!(state.note.as_ref().unwrap().0.starts_with("RESET"));
    }

    #[test]
    fn reset_all_asks_once_then_clears_every_row() {
        let mut store = Fake::new(&FAKE);
        let mut state = State::new();
        // Some rows changed.
        state.key(Key::Right, &mut store);
        state.key(Key::Down, &mut store);
        state.key(Key::Right, &mut store);
        let before = store.calls.len();
        // On the reset-all line: the first Enter only asks.
        state.at = FAKE.len();
        state.key(Key::Enter, &mut store);
        assert_eq!(store.calls.len(), before, "the first Enter only asks");
        assert!(state.note.as_ref().unwrap().0.contains("ENTER AGAIN"));
        check_lines(&state.lines(&store));
        // Moving away drops the ask: coming back asks again.
        state.key(Key::Up, &mut store);
        state.key(Key::Down, &mut store);
        state.key(Key::Enter, &mut store);
        assert_eq!(store.calls.len(), before);
        // The second Enter in a row resets every row with the empty value.
        state.key(Key::Enter, &mut store);
        let reset: Vec<&str> = store.calls[before..].iter().map(|(v, x)| {
            assert!(x.is_empty());
            v.as_str()
        }).collect();
        assert_eq!(reset, FAKE.iter().map(|i| i.var).collect::<Vec<_>>());
        assert_eq!(store.get("VICTORY_T_LIVE"), "3072");
        assert_eq!(store.get("VICTORY_T_RESTART"), "0");
        let (text, ink) = state.note.clone().unwrap();
        assert!(text.starts_with("ALL RESET") && text.contains("2 [R]"), "{text}");
        assert_eq!(ink, INK_GOOD);
        // Delete on the line does nothing.
        let n = store.calls.len();
        state.key(Key::Reset, &mut store);
        assert_eq!(store.calls.len(), n);
        // The line is drawn, picked, with its warning.
        let lines = state.lines(&store);
        check_lines(&lines);
        assert!(lines.iter().any(|(t, _)| t == "> RESET ALL TO DEFAULT"));
        assert!(lines.iter().any(|(t, _)| t.starts_with("! ENTER TWICE")));
        // A file that cannot be written says so.
        store.fail = Fail::Io;
        state.key(Key::Enter, &mut store);
        state.key(Key::Enter, &mut store);
        assert!(state.note.as_ref().unwrap().0.contains("NOT ALL SAVED"));
    }

    #[test]
    fn a_file_that_cannot_be_written_says_so_and_undoes_nothing() {
        for (fail, word) in [(Fail::NoFile, "NO FOLDER"), (Fail::Io, "DISK FULL")] {
            let mut store = Fake::new(&FAKE);
            store.fail = fail;
            let mut state = State::new();
            // A live row: applied, not saved.
            state.key(Key::Right, &mut store);
            let (text, ink) = state.note.clone().unwrap();
            assert!(
                text.starts_with("APPLIED NOW, NOT SAVED") && text.contains(word),
                "{text}"
            );
            assert_eq!(ink, INK_WARN);
            assert_eq!(store.get("VICTORY_T_LIVE"), "1536", "not reverted");
            // A restart row: not saved.
            state.key(Key::Down, &mut store);
            state.key(Key::Right, &mut store);
            let (text, _) = state.note.clone().unwrap();
            assert!(
                text.starts_with("NOT SAVED") && text.contains(word),
                "{text}"
            );
            assert_eq!(store.get("VICTORY_T_RESTART"), "1", "not reverted");
            check_lines(&state.lines(&store));
        }
    }

    #[test]
    fn rows_are_grouped_by_owner_and_a_banner_says_when_a_restart_is_due() {
        let mut store = Fake::new(&FAKE);
        let state = State::new();
        let lines = state.lines(&store);
        check_lines(&lines);
        let text: Vec<&str> = lines.iter().map(|(t, _)| t.as_str()).collect();
        let (perf, picture) = (
            text.iter().position(|t| *t == "-- PERFORMANCE --").unwrap(),
            text.iter().position(|t| *t == "-- PICTURE --").unwrap(),
        );
        assert!(perf < picture);
        assert!(text[perf + 1].starts_with("> A LIVE ROW") && text[perf + 1].contains("3072"));
        assert!(
            text[perf + 2].starts_with("  A RESTART ROW")
                && text[perf + 2].ends_with("[R]")
                && text[perf + 2].contains("OFF")
        );
        assert!(text[picture + 1].contains("OFF (GAME FSR)"));
        assert!(
            !text[perf + 1].contains("[R]"),
            "a live row has no restart tag"
        );
        assert_eq!(text[3], "NO RESTART NEEDED");
        store.restart = true;
        assert!(state.lines(&store)[3].0.contains("RESTART THE GAME"));
        assert_eq!(state.lines(&store)[3].1, INK_WARN);
    }

    #[test]
    fn the_warning_of_the_row_picked_is_shown_wrapped_and_the_row_is_marked() {
        let mut store = Fake::new(&FAKE);
        store.values.insert("VICTORY_T_LIVE", "0".into());
        let state = State::new();
        let lines = state.lines(&store);
        check_lines(&lines);
        let warn: Vec<&str> = lines
            .iter()
            .filter(|(t, _)| t.starts_with("! "))
            .map(|(t, _)| t.as_str())
            .collect();
        assert_eq!(warn.len(), WARNING_LINES, "{warn:?}");
        assert!(warn[0].starts_with("! NO RESERVE: THE CARD CAN FILL"));
        // A row that is not picked but holds a value with a warning is in the warning colour.
        let mut state = State::new();
        state.key(Key::Down, &mut store);
        let lines = state.lines(&store);
        let row = lines
            .iter()
            .find(|(t, _)| t.contains("A LIVE ROW"))
            .unwrap();
        assert_eq!(row.1, INK_WARN);
        // Nothing to warn of: blank lines, so the box keeps its height.
        let blank = state.lines(&store);
        assert_eq!(blank.len(), lines.len());
        assert!(blank.iter().filter(|(t, _)| t.starts_with("! ")).count() == 0);
    }

    #[test]
    fn with_many_rows_the_list_scrolls_and_keeps_the_pick_in_view() {
        let items: Vec<Item> = (0..40)
            .map(|i| Item {
                var: Box::leak(format!("VICTORY_T_{i}").into_boxed_str()),
                label: Box::leak(format!("ROW NUMBER {i}").into_boxed_str()),
                values: OFF_ON,
                default: "0",
                apply: Apply::Restart,
                owner: if i < 20 { Owner::Perf } else { Owner::Picture },
                warnings: &[],
                poke: None,
                read: None,
            })
            .collect();
        let mut store = Fake::new(Box::leak(items.into_boxed_slice()));
        let mut state = State::new();
        for step in 0..45 {
            let lines = state.lines(&store);
            check_lines(&lines);
            assert_eq!(lines.len(), PLAY_ROOM_AND_FIXED, "step {step}");
            let marked: Vec<&Line> = lines.iter().filter(|(t, _)| t.starts_with("> ")).collect();
            assert_eq!(marked.len(), 1, "step {step}: the pick is in view");
            if state.at < 40 {
                assert!(marked[0].0.contains(&format!("ROW NUMBER {}", state.at)));
            } else {
                assert_eq!(marked[0].0, "> RESET ALL TO DEFAULT");
            }
            state.key(Key::Down, &mut store);
        }
        // Up from the top goes to the reset-all line, and once more to the last row.
        let mut state = State::new();
        state.key(Key::Up, &mut store);
        assert_eq!(state.at, 40);
        assert!(
            state
                .lines(&store)
                .iter()
                .any(|(t, _)| t == "> RESET ALL TO DEFAULT")
        );
        state.key(Key::Up, &mut store);
        assert_eq!(state.at, 39);
        assert!(
            state
                .lines(&store)
                .iter()
                .any(|(t, _)| t.starts_with("> ROW NUMBER 39"))
        );
    }

    /// With more rows than room: every line the box has.
    const PLAY_ROOM_AND_FIXED: usize = PLAIN_LINES as usize;

    #[test]
    fn every_real_row_fits_the_box_with_every_value() {
        // The real rows, read only (nothing is set).
        let store = Real;
        assert!(!settings::items().is_empty());
        for at in 0..=settings::items().len() {
            let state = State { at, armed: false, note: None };
            check_lines(&state.lines(&store));
            for item in settings::items() {
                for (_, label) in item.values {
                    assert!(label.len() <= 17, "{} {label}", item.var);
                }
                assert!(item.label.len() <= 27, "{}", item.var);
                for (_, w) in item.warnings {
                    let words = sanitize(w).split_whitespace().collect::<Vec<_>>().join(" ");
                    assert_eq!(
                        wrap(&words, COLUMNS as usize - 2, WARNING_LINES).join(" "),
                        words,
                        "{} warning does not fit in {WARNING_LINES} lines: {w}",
                        item.var
                    );
                }
            }
        }
        // The picture rows are there, under their own heading.
        let lines = State::new().lines(&store);
        check_lines(&lines);
        assert!(
            settings::items()
                .iter()
                .any(|i| i.var == "VICTORY_DLSS_MODE" && i.owner == Owner::Picture)
        );
    }

    #[test]
    fn f1_toggles_esc_closes_and_other_keys_do_nothing_while_shut() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let mut menu = Menu::with_flag(&FLAG);
        let mut store = Fake::new(&FAKE);
        let t0 = Instant::now();
        // Shut: arrows, Enter, Esc change nothing and set nothing.
        menu.act(&[VK_DOWN, VK_RETURN, VK_ESCAPE, VK_RIGHT], &mut store, t0);
        assert!(!menu.open && !FLAG.load(Ordering::Relaxed) && store.calls.is_empty());
        menu.act(&[VK_F1], &mut store, t0);
        assert!(menu.open && FLAG.load(Ordering::Relaxed));
        // Shown: keys act in order, in one go.
        menu.act(&[VK_DOWN, VK_RETURN], &mut store, t0);
        assert_eq!(
            store.calls,
            [("VICTORY_T_RESTART".to_owned(), "1".to_owned())]
        );
        // Esc closes; the flag stays set a moment (the title must not see that Esc), then goes.
        menu.act(&[VK_ESCAPE], &mut store, t0);
        assert!(!menu.open && FLAG.load(Ordering::Relaxed));
        menu.act(&[], &mut store, t0 + HOLD / 2);
        assert!(FLAG.load(Ordering::Relaxed));
        menu.act(&[], &mut store, t0 + HOLD + Duration::from_millis(1));
        assert!(!FLAG.load(Ordering::Relaxed));
        // F1 opens again at once, and closes.
        menu.act(&[VK_F1, VK_F1, VK_F1], &mut store, t0 + HOLD * 2);
        assert!(menu.open && FLAG.load(Ordering::Relaxed));
        menu.act(&[VK_F1], &mut store, t0 + HOLD * 2);
        assert!(!menu.open);
        // Opening again clears the old note.
        menu.state.note = Some(("OLD".into(), INK_GOOD));
        menu.act(&[VK_F1], &mut store, t0 + HOLD * 3);
        assert!(menu.state.note.is_none());
    }

    #[test]
    fn f11_and_insert_are_not_the_menus_keys_and_every_key_has_a_name() {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_F11, VK_INSERT};
        assert_eq!(key_of(VK_F11), None);
        assert_eq!(key_of(VK_INSERT), None);
        for vk in WATCHED {
            assert!(key_of(vk).is_some(), "{vk:#x}");
        }
        assert_eq!(key_of(VK_DELETE), Some(Key::Reset));
        assert_eq!(key_of(VK_BACK), Some(Key::Reset));
        // The shell queues exactly these keys (and only F1 while shut): the two lists agree.
        for vk in WATCHED {
            assert!(
                crate::shell::is_menu_key(usize::from(vk), false, true),
                "{vk:#x}"
            );
        }
        assert!(!crate::shell::is_menu_key(usize::from(VK_F11), false, true));
        assert!(!crate::shell::is_menu_key(
            usize::from(VK_INSERT),
            false,
            true
        ));
    }

    #[test]
    fn text_is_made_fit_for_the_font() {
        assert_eq!(sanitize("a b's #1; c\\d?"), "A B S  1  C D ");
        assert_eq!(fit("ABC", 5), "ABC  ");
        assert_eq!(fit("ABCDEFG", 5), "ABCDE");
        assert_eq!(wrap("ONE TWO THREE FOUR", 7, 2), vec!["ONE TWO", "THREE"]);
        assert_eq!(wrap("", 7, 2), Vec::<String>::new());
    }
}
