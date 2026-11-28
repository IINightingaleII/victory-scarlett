//! Diagnostics: the run's numbers on the picture, an overlay in the upper
//! right corner of what is shown (`VICTORY_OVERLAY=1` or `VICTORY_PANEL=1`
//! starts with it shown; off by default). `Insert` shows and hides it (the
//! key still reaches the title), and so does `F3` while our window has the
//! focus.
//!
//! Only counters the CPU already holds are read: no readback, no fence and
//! no wait. The text is laid out twice a second on the presenting thread,
//! as one byte a dot (`paint`) put into a mapped upload buffer; each frame a
//! single triangle drawn with a scissor around the box blends it over the
//! swap chain's buffer (premultiplied, a translucent black background). The
//! title's picture is not touched before it is copied there, so saved
//! frames and the frame recorder see the title's own. Hidden, a frame costs
//! an atomic read and two key-state queries.

use std::collections::VecDeque;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::{PCSTR, s};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_F3, VK_INSERT};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::{Host, HostList, transition};

/// How often the numbers change.
const EVERY: Duration = Duration::from_millis(500);

/// A character's dots, and with the space beside and below it.
const GLYPH: (u32, u32) = (5, 7);
pub(super) const CELL: (u32, u32) = (6, 9);
/// Characters in a line, the most lines, and the box's rim in dots.
pub(super) const COLUMNS: u32 = 50;
const MAX_LINES: u32 = 24;
pub(super) const RIM: u32 = 4;
/// The frame-time graph under the text: its height and the gap above it,
/// in dots; one column of dots a frame.
const GRAPH: u32 = 26;
const GRAPH_GAP: u32 = 4;
const GRAPH_FRAMES: usize = (COLUMNS * CELL.0) as usize;
/// Frames kept for the averages and the 1% low.
const HISTORY: usize = 600;
/// How much of the picture behind the box the background darkens.
const BACK_ALPHA: f32 = 0.62;

/// The texts are put into one of these in turn: the card reads the others,
/// at most half a second old.
const UPLOADS: usize = 4;

/// Colours of the dots (the shader's `INK`).
const INK_BACK: u8 = 0;
pub(super) const INK_WHITE: u8 = 1;
pub(super) const INK_HEAD: u8 = 2;
pub(super) const INK_GOOD: u8 = 3;
pub(super) const INK_WARN: u8 = 4;
const INK_BAD: u8 = 5;
pub(super) const INK_DIM: u8 = 6;

fn asked() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| crate::switch::on("VICTORY_OVERLAY") || crate::switch::on("VICTORY_PANEL"))
}

/// Whether it is shown now.
fn shown() -> &'static AtomicBool {
    static SHOWN: OnceLock<AtomicBool> = OnceLock::new();
    SHOWN.get_or_init(|| AtomicBool::new(asked()))
}

/// Shows or hides it (the F1 menu's row; `Insert` does the same).
pub(crate) fn set_shown(on: bool) {
    shown().store(on, Ordering::Relaxed);
}

/// Whether it is shown now.
pub(crate) fn is_shown() -> bool {
    shown().load(Ordering::Relaxed)
}

/// The key went down since the last call (`down` holds its last state).
pub(super) fn went_down(down: &AtomicBool, key: u16) -> bool {
    // SAFETY: a plain query.
    let now = unsafe { GetAsyncKeyState(i32::from(key)) } < 0;
    !down.swap(now, Ordering::Relaxed) && now
}

/// One of our windows is in front.
pub(super) fn ours_in_front() -> bool {
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// Seven rows of five dots, the leftmost the highest bit.
#[rustfmt::skip]
pub(super) const fn glyph(c: u8) -> [u8; 7] {
    match c {
        b'0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        b'1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        b'3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        b'4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        b'5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        b'6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        b'7' => [0b11111, 0b00001, 0b00010, 0b00010, 0b00100, 0b00100, 0b00100],
        b'8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        b'9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        b'A' => [0b00100, 0b01010, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001],
        b'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        b'C' => [0b01111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b01111],
        b'D' => [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
        b'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        b'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        b'G' => [0b01111, 0b10000, 0b10000, 0b10011, 0b10001, 0b10001, 0b01111],
        b'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        b'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        b'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
        b'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        b'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        b'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        b'N' => [0b10001, 0b11001, 0b11001, 0b10101, 0b10011, 0b10011, 0b10001],
        b'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        b'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        b'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        b'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        b'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        b'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        b'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        b'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        b'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        b'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        b'.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        b',' => [0, 0, 0, 0, 0b01100, 0b00100, 0b01000],
        b':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        b'/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        b'-' => [0, 0, 0, 0b11111, 0, 0, 0],
        b'+' => [0, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0],
        b'=' => [0, 0, 0b11111, 0, 0b11111, 0, 0],
        b'_' => [0, 0, 0, 0, 0, 0, 0b11111],
        b'%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        b'(' => [0b00010, 0b00100, 0b01000, 0b01000, 0b01000, 0b00100, 0b00010],
        b')' => [0b01000, 0b00100, 0b00010, 0b00010, 0b00010, 0b00100, 0b01000],
        b'[' => [0b01110, 0b01000, 0b01000, 0b01000, 0b01000, 0b01000, 0b01110],
        b']' => [0b01110, 0b00010, 0b00010, 0b00010, 0b00010, 0b00010, 0b01110],
        b'<' => [0b00010, 0b00100, 0b01000, 0b10000, 0b01000, 0b00100, 0b00010],
        b'>' => [0b01000, 0b00100, 0b00010, 0b00001, 0b00010, 0b00100, 0b01000],
        b'|' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        b'!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0, 0b00100],
        b' ' => [0; 7],
        _ => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11111],
    }
}

/// The box's width in dots, and the bytes of one of its rows.
const WIDTH: u32 = COLUMNS * CELL.0 + 2 * RIM;
const PITCH: u32 = WIDTH.next_multiple_of(4);
/// The box's height in dots with `lines` lines of text.
const fn height(lines: u32) -> u32 {
    2 * RIM + lines * CELL.1 + GRAPH_GAP + GRAPH
}
pub(super) const MAX_HEIGHT: u32 = height(MAX_LINES);
const BYTES: u64 = PITCH as u64 * MAX_HEIGHT as u64;

/// Pixels to a dot for a picture that high: two at 1080 and 1440 lines,
/// four at 2160.
pub(super) fn scale(height: u32) -> u32 {
    (height / 540).max(1)
}

/// A line of text and its colour.
pub(super) type Line = (String, u8);

/// The dot `x`, `y` of the text: its colour, or none.
fn ink(lines: &[Line], x: u32, y: u32) -> Option<u8> {
    let (x, y) = (x.checked_sub(RIM)?, y.checked_sub(RIM)?);
    if x % CELL.0 >= GLYPH.0 || y % CELL.1 >= GLYPH.1 || x / CELL.0 >= COLUMNS {
        return None;
    }
    let (text, colour) = lines.get((y / CELL.1) as usize)?;
    let c = *text.as_bytes().get((x / CELL.0) as usize)?;
    let lit = (glyph(c.to_ascii_uppercase())[(y % CELL.1) as usize] >> (GLYPH.0 - 1 - x % CELL.0)) & 1 != 0;
    lit.then_some(*colour)
}

/// The most lines of text [`paint_plain`] takes: the room [`Pass`] has for a picture.
pub(super) const PLAIN_LINES: u32 = (MAX_HEIGHT - 2 * RIM) / CELL.1;

/// The box as a dot a byte, rows of [`PITCH`] bytes, and its height in
/// dots: `lines` (at most [`PLAIN_LINES`]) and nothing under them (the menu's).
pub(super) fn paint_plain(lines: &[Line]) -> (Vec<u8>, u32) {
    let lines = &lines[..lines.len().min(PLAIN_LINES as usize)];
    let h = 2 * RIM + lines.len() as u32 * CELL.1;
    let mut out = vec![INK_BACK; (PITCH * h) as usize];
    for y in RIM..h - RIM {
        let row = (y * PITCH) as usize;
        for x in RIM..WIDTH - RIM {
            if let Some(colour) = ink(lines, x, y) {
                out[row + x as usize] = colour;
            }
        }
    }
    (out, h)
}

/// The box as a dot a byte, rows of [`PITCH`] bytes, and its height in
/// dots: `lines` (at most [`MAX_LINES`]), then the graph of `frames` (frame
/// times in ms, the newest last).
fn paint(lines: &[Line], frames: &[f32]) -> (Vec<u8>, u32) {
    let lines = &lines[..lines.len().min(MAX_LINES as usize)];
    let h = height(lines.len() as u32);
    let mut out = vec![INK_BACK; (PITCH * h) as usize];
    let text_h = RIM + lines.len() as u32 * CELL.1;
    for y in RIM..text_h {
        let row = (y * PITCH) as usize;
        for x in RIM..WIDTH - RIM {
            if let Some(colour) = ink(lines, x, y) {
                out[row + x as usize] = colour;
            }
        }
    }
    // The graph: a column a frame, the newest at the right; its top is the
    // slowest frame shown, rounded up to 50 ms. Twice the median and more
    // is red, one and a half times yellow.
    let top_y = text_h + GRAPH_GAP;
    let shown = &frames[frames.len().saturating_sub(GRAPH_FRAMES)..];
    let ceiling = (shown.iter().copied().fold(0.0f32, f32::max) / 50.0).ceil().max(1.0) * 50.0;
    let median = {
        let mut sorted = shown.to_vec();
        sorted.sort_by(f32::total_cmp);
        sorted.get(sorted.len() / 2).copied().unwrap_or(0.0)
    };
    for x in RIM..WIDTH - RIM {
        // A dim frame: the top and bottom rows.
        out[(top_y * PITCH + x) as usize] = INK_DIM;
        out[((top_y + GRAPH - 1) * PITCH + x) as usize] = INK_DIM;
    }
    let left = WIDTH - RIM - shown.len() as u32;
    for (i, &ms) in shown.iter().enumerate() {
        let bar = ((ms / ceiling) * (GRAPH - 2) as f32).round().clamp(1.0, (GRAPH - 2) as f32) as u32;
        let colour = if ms >= 2.0 * median {
            INK_BAD
        } else if ms >= 1.5 * median {
            INK_WARN
        } else {
            INK_GOOD
        };
        let x = left + i as u32;
        for y in top_y + GRAPH - 1 - bar..top_y + GRAPH - 1 {
            out[(y * PITCH + x) as usize] = colour;
        }
    }
    (out, h)
}

/// The counters read for it. They grow, and go back to 0 with the frame-rate
/// line (right behind a look of ours).
#[derive(Clone, Copy, Default)]
struct Counters([u64; COUNTERS]);

const COUNTERS: usize = 12;

fn process_cpu_us() -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: our own process and four valid out pointers.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user) };
    let to_us = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10;
    to_us(user).saturating_add(to_us(kernel))
}

fn logical_cpus() -> f64 {
    static CPUS: OnceLock<f64> = OnceLock::new();
    *CPUS.get_or_init(|| std::thread::available_parallelism().map_or(1, usize::from) as f64)
}

impl Counters {
    fn now() -> Counters {
        use super::{CARD_CLOCK_US, COPY_BACK, PREPARING};
        use crate::copystat::{C, peek};
        let get = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
        Counters([
            super::worked(),
            get(&CARD_CLOCK_US[0]),
            get(&CARD_CLOCK_US[1]),
            get(&CARD_CLOCK_US[2]),
            get(&PREPARING[3]),
            get(&COPY_BACK[0]),
            get(&COPY_BACK[1]),
            get(&crate::shadow::CARD_STATS[0]),
            crate::draw::dropped_now(),
            peek(C::RecordNs),
            crate::draw::drawn(),
            process_cpu_us(),
        ])
    }

    /// What came since `before`, per frame.
    fn since(self, before: Counters, frames: f64) -> [f64; COUNTERS] {
        let mut out = [0.0; COUNTERS];
        for (i, out) in out.iter_mut().enumerate() {
            let (was, is) = (before.0[i], self.0[i]);
            *out = if is >= was { is - was } else { is } as f64 / frames;
        }
        out
    }
}

/// The system's memory in bytes: in use and all.
fn system_memory() -> (u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a plain structure, all zeros a valid value.
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: a structure of ours with its length set.
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (0, 0);
    }
    (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys)
}

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// The switches worth seeing that are set (`NAME=VALUE`, without the
/// `VICTORY_`), and how many `VICTORY_` variables are set in all. Read once:
/// they do not change while the title runs.
fn switches() -> &'static (Vec<String>, usize) {
    const SHOWN: [&str; 16] = [
        "THIN", "GPU_ONLY", "KNOWN_WRITES", "PIPELINE_WAIT_MS", "ASYNC_SUBMIT", "RELAY", "CARD_STEPS",
        "TEXTURE_NO_WAIT", "LEVELS_ON_DEMAND", "WHOLE_SECTIONS", "WAVE_PAIRS_FIRST", "LOOP_EXITS",
        "MEMORY_CARD_MB", "PRESENT_SKIP", "AB", "CAPTURE",
    ];
    static ALL: OnceLock<(Vec<String>, usize)> = OnceLock::new();
    ALL.get_or_init(|| {
        let count = std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("VICTORY_")).count();
        let set = SHOWN
            .iter()
            .filter_map(|name| {
                let value = env(&format!("VICTORY_{name}"))?;
                let value: String = value.chars().take(8).collect();
                Some(format!("{name}={value}"))
            })
            .collect();
        (set, count)
    })
}

/// `words` joined by two spaces into lines of at most [`COLUMNS`]
/// characters, the first beginning with `first`; at most `most` lines.
fn wrapped(first: &str, words: &[String], most: usize) -> Vec<String> {
    let mut out = vec![first.to_owned()];
    for word in words {
        let last = out.last_mut().expect("a line");
        if last.len() + 2 + word.len() <= COLUMNS as usize {
            if !last.is_empty() {
                last.push_str("  ");
            }
            last.push_str(word);
        } else if out.len() < most {
            out.push(format!(" {word}"));
        } else {
            break;
        }
    }
    out
}

fn format_name(format: DXGI_FORMAT) -> &'static str {
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM => "RGBA8",
        DXGI_FORMAT_B8G8R8A8_UNORM => "BGRA8",
        DXGI_FORMAT_R10G10B10A2_UNORM => "RGB10A2",
        DXGI_FORMAT_R16G16B16A16_FLOAT => "RGBA16F",
        _ => "OTHER",
    }
}

/// What the numbers were made from.
struct Look<'a> {
    /// [`Counters`] per frame.
    c: [f64; COUNTERS],
    /// The average frame's time, the 1% low's (the 99th percentile frame
    /// time) and the longest's, in ms.
    ms: f64,
    low: f64,
    worst: f64,
    /// What this took of a frame on the CPU, in microseconds.
    cost: f64,
    /// The picture: size and format.
    picture: (u32, u32, DXGI_FORMAT),
    host: &'a Host,
}

/// The text.
fn text(l: &Look) -> Vec<Line> {
    let gb = |bytes: u64| bytes as f64 / (1u64 << 30) as f64;
    let c = &l.c;
    let mut out: Vec<Line> = Vec::with_capacity(MAX_LINES as usize);
    let console = match crate::console::current() {
        crate::console::Console::SeriesS => "SERIES S",
        crate::console::Console::SeriesX => "SERIES X",
    };
    let (w, h, format) = l.picture;
    out.push((format!("VICTORY  {console}  {w}X{h} {}  [INS]", format_name(format)), INK_HEAD));
    let fps = |ms: f64| 1e3 / ms.max(0.001);
    out.push((
        format!("FPS {:.1}  1% LOW {:.1}  ({:.1} / {:.0} MS)", fps(l.ms), fps(l.low), l.ms, l.low),
        INK_WHITE,
    ));
    out.push((format!("FRAME {:.1} MS  LONGEST {:.0} MS", l.ms, l.worst), INK_WHITE));
    // The card's busy time from the card-clock counters the CPU already has.
    let idle = (c[1] / 1e3).min(l.ms);
    let gpu_busy = l.ms - idle;
    let gpu_pct = (gpu_busy / l.ms.max(0.001) * 100.0).clamp(0.0, 100.0);
    out.push((
        format!("GPU {:>3.0}%  BUSY {:.1}  IDLE BEHIND {:.1} MS", gpu_pct, gpu_busy, c[2] / 1e3),
        if gpu_pct >= 95.0 { INK_WARN } else { INK_WHITE },
    ));
    let cpus = logical_cpus();
    let cpu_pct = ((c[11] / 1e3) / (l.ms.max(0.001) * cpus) * 100.0).clamp(0.0, 100.0);
    let sub_pct = ((c[0] / 1e3) / l.ms.max(0.001) * 100.0).clamp(0.0, 100.0);
    out.push((
        format!("CPU {:>3.0}% ({:.0}T)  SUBMIT {:>3.0}% ({:.1} MS)", cpu_pct, cpus, sub_pct, c[0] / 1e3),
        if cpu_pct >= 85.0 || sub_pct >= 80.0 { INK_WARN } else { INK_WHITE },
    ));
    out.push((format!("WAIT GPU {:.1}  RECORD {:.1}  COPY BACK {:.1} MS", c[3] / 1e3, c[9] / 1e6, c[5] / 1e3), INK_WHITE));
    out.push((
        format!("DRAWS {:.0}  DROPPED {:.1}/F (NO PIPELINE)", c[10], c[8]),
        if c[8] >= 1.0 { INK_WARN } else { INK_WHITE },
    ));
    let [budget, used, _, shared] = l.host.video_memory().unwrap_or_default();
    let tight = budget > 0 && used * 100 >= budget * 95;
    out.push((
        format!("VRAM {:.2}/{:.2} GB  SHARED {:.2} GB", gb(used), gb(budget), gb(shared)),
        if tight { INK_BAD } else { INK_WHITE },
    ));
    let (working, private) = crate::copystat::process_memory();
    let (sys_used, sys_all) = system_memory();
    let free_gb = gb(sys_all.saturating_sub(sys_used));
    out.push((
        format!("RAM FREE {:.1}/{:.0}  USE {:.1}  COMMIT {:.1} GB", free_gb, gb(sys_all), gb(working), gb(private)),
        if free_gb < 1.5 {
            INK_BAD
        } else if crate::residency::pressured() {
            INK_WARN
        } else {
            INK_WHITE
        },
    ));
    out.push((
        format!("MB/F UP {:.1}  TEXTURES {:.1}  BACK {:.1}", c[7] / 1e6, c[4] / 1e6, c[6] / 1e6),
        INK_WHITE,
    ));
    let (cached, translated) = crate::shader_cache::counts();
    out.push((format!("SHADERS FROM CACHE {cached}  TRANSLATED {translated}"), INK_WHITE));
    let waiting = crate::pipeline::making();
    let failed = crate::pipeline::failed();
    out.push((
        format!("PIPELINES WAITING {waiting}  FAILED {failed}  VARIANTS {}", crate::pipeline::variants_made()),
        if failed > 0 || waiting > 0 { INK_WARN } else { INK_WHITE },
    ));
    let q = |i: usize| crate::draw::HEAP_TEXTURES_QUEUE[i].load(Ordering::Relaxed);
    out.push((
        format!("TEXTURE QUEUE {}  DUE {}  NOT MAPPED {}  OLDEST {} F", q(0), q(1), q(2), q(4)),
        if q(1) > 0 { INK_WARN } else { INK_WHITE },
    ));
    let full = crate::draw::HEAP_TEXTURES_FULL.load(Ordering::Relaxed);
    out.push((
        format!(
            "TEXTURES UP {} ({} MB)  WAITING {}  CARD FULL {full}",
            crate::draw::HEAP_TEXTURES.load(Ordering::Relaxed),
            crate::draw::HEAP_TEXTURE_BYTES.load(Ordering::Relaxed) >> 20,
            crate::draw::HEAP_TEXTURES_WAITING.load(Ordering::Relaxed),
        ),
        if full > 0 { INK_WARN } else { INK_WHITE },
    ));
    let on = |b: bool| if b { "ON" } else { "OFF" };
    let rt = crate::switch::on("VICTORY_BVH_BUILDER");
    let probe = crate::switch::on("VICTORY_PROBE_RAYS");
    let ambient = env("VICTORY_AMBIENT").unwrap_or_else(|| "OFF".into());
    out.push((format!("RT {}  PROBE RAYS {}  AMBIENT {ambient}", on(rt), on(probe)), INK_HEAD));
    let (dlss, warn) = crate::streamline::overlay_line();
    out.push((dlss, if warn { INK_WARN } else { INK_HEAD }));
    // The translator's switch (victory-shader `emit::lower`): on unless 0.
    let guard = std::env::var_os("VICTORY_NAN_GUARD_STORES").is_none_or(|v| v != "0");
    out.push((format!("NAN STORE GUARD {}  NAN METER {}", on(guard), on(crate::nanmeter::on())), INK_HEAD));
    let (set, count) = switches();
    for line in wrapped(&format!("{count} VICTORY_ SET:"), set, 3) {
        out.push((line, INK_DIM));
    }
    out.push((format!("OVERLAY CPU {:.0} US/F   INSERT HIDES  F1 MENU", l.cost), INK_DIM));
    out
}

const SOURCE: &str = r#"
#define RS "RootConstants(num32BitConstants=8, b0), DescriptorTable(SRV(t0, numDescriptors=1), visibility=SHADER_VISIBILITY_PIXEL)"
cbuffer Box : register(b0) { uint2 origin; uint scale; uint pitch; uint2 dots; float back; uint unused; };
ByteAddressBuffer mask : register(t0);
static const float3 INK[7] = {
    float3(0, 0, 0), float3(1, 1, 1), float3(0.45, 0.85, 1), float3(0.35, 0.9, 0.35),
    float3(1, 0.85, 0.25), float3(1, 0.3, 0.3), float3(0.55, 0.55, 0.6)
};
[RootSignature(RS)]
float4 vs(uint id : SV_VertexID) : SV_Position {
    float2 uv = float2((id << 1) & 2, id & 2);
    return float4(uv * float2(2, -2) + float2(-1, 1), 0, 1);
}
[RootSignature(RS)]
float4 ps(float4 at : SV_Position) : SV_Target {
    uint2 d = (uint2(at.xy) - origin) / scale;
    if (any(d >= dots)) discard;
    uint i = d.y * pitch + d.x;
    uint v = (mask.Load(i & ~3u) >> ((i & 3u) * 8u)) & 0xFFu;
    if (v == 0) return float4(0, 0, 0, back);
    return float4(INK[min(v, 6u)], 1);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointer is ours.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("overlay"), None, None, entry, target, 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

/// The pass for one format of the swap chain.
pub(super) struct Pass {
    format: DXGI_FORMAT,
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    step: u64,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    /// The upload written last, and the box's height in dots there.
    turn: usize,
    dots_high: u32,
}

// SAFETY: free-threaded objects, and memory only written under the presenter's lock.
unsafe impl Send for Pass {}

impl Pass {
    pub(super) fn new(host: &Host, format: DXGI_FORMAT) -> windows::core::Result<Pass> {
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        let uploads = (0..UPLOADS)
            .map(|_| host.upload_buffer(BYTES))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(windows::core::Error::empty)?;
        // SAFETY: the blobs' own bytes, alive through the calls; plain creation.
        unsafe {
            let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
            let device = &host.device;
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes(&vs))?;
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC {
                    FillMode: D3D12_FILL_MODE_SOLID,
                    CullMode: D3D12_CULL_MODE_NONE,
                    ..Default::default()
                },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = format;
            // Premultiplied: the background darkens what is behind it.
            desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            };
            let pso = device.CreateGraphicsPipelineState(&desc)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: UPLOADS as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
            let cpu = views.GetCPUDescriptorHandleForHeapStart();
            for (i, (buffer, _)) in uploads.iter().enumerate() {
                let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: 0,
                            NumElements: (BYTES / 4) as u32,
                            StructureByteStride: 0,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                        },
                    },
                };
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + i * step as usize };
                device.CreateShaderResourceView(Some(buffer), Some(&view), at);
            }
            Ok(Pass { format, root, pso, views, step: u64::from(step), uploads, turn: 0, dots_high: 0 })
        }
    }

    pub(super) fn format(&self) -> DXGI_FORMAT {
        self.format
    }

    fn write(&mut self, lines: &[Line], frames: &[f32]) {
        let (picture, h) = paint(lines, frames);
        self.write_picture(&picture, h);
    }

    /// Puts a painted box (`paint`'s or `paint_plain`'s) of `h` dots in height where the card reads it next.
    pub(super) fn write_picture(&mut self, picture: &[u8], h: u32) {
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of at least the picture's size, which the card read a second or more ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.dots_high = h;
    }

    /// Records the box drawn over `back` (a `width` by `height` buffer in
    /// the state to be copied into, and left in it) with `scale` pixels a dot,
    /// in the upper right corner.
    fn record(&self, host: &Host, list: &ID3D12GraphicsCommandList, back: &ID3D12Resource, size: (u32, u32), scale: u32) {
        self.record_at(host, list, back, size, scale, false);
    }

    /// As [`Pass::record`], in the upper right corner or (`centred`) the middle of the picture.
    pub(super) fn record_at(
        &self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        scale: u32,
        centred: bool,
    ) {
        let (w, h) = (WIDTH * scale, self.dots_high * scale);
        let margin = 6 * scale;
        let (left, top) = if centred {
            (width.saturating_sub(w) / 2, height.saturating_sub(h) / 2)
        } else {
            (width.saturating_sub(w + margin), margin.min(height.saturating_sub(h)))
        };
        let constants: [u32; 8] = [left, top, scale, PITCH, WIDTH, self.dots_high, BACK_ALPHA.to_bits(), 0];
        // SAFETY: an open list, live resources and our own heap; the
        // constants outlive the call.
        unsafe {
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            let rtv = host.rtv(Some(back), None);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.SetGraphicsRoot32BitConstants(0, 8, constants.as_ptr().cast(), 0);
            let gpu = self.views.GetGPUDescriptorHandleForHeapStart();
            list.SetGraphicsRootDescriptorTable(1, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: gpu.ptr + self.turn as u64 * self.step });
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: width as f32, Height: height as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[windows::Win32::Foundation::RECT {
                left: left as i32,
                top: top as i32,
                right: (left + w).min(width) as i32,
                bottom: (top + h).min(height) as i32,
            }]);
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
    }
}

/// The overlay of a presenter.
pub(super) struct Panel {
    since: Instant,
    frames: u32,
    last: Instant,
    worst: f64,
    /// Frame times in ms, the newest last.
    history: VecDeque<f32>,
    /// What this took since the last text.
    cost: Duration,
    before: Counters,
    lines: Vec<Line>,
    changed: bool,
    /// The picture last drawn on: size and format.
    picture: (u32, u32, DXGI_FORMAT),
    pass: Option<Pass>,
    failed: bool,
    /// Key states for the polled keys; whether an `Insert` message ever
    /// came (then `Insert` is not polled); when polling last toggled.
    f3: AtomicBool,
    insert: AtomicBool,
    messages: bool,
    polled_at: Option<Instant>,
}

impl Panel {
    pub(super) fn new() -> Panel {
        let now = Instant::now();
        Panel {
            since: now,
            frames: 0,
            last: now,
            worst: 0.0,
            history: VecDeque::with_capacity(HISTORY),
            cost: Duration::ZERO,
            before: Counters::default(),
            lines: Vec::new(),
            changed: false,
            picture: (0, 0, DXGI_FORMAT_UNKNOWN),
            pass: None,
            failed: false,
            f3: AtomicBool::new(false),
            insert: AtomicBool::new(false),
            messages: false,
            polled_at: None,
        }
    }

    /// Whether a key asked to show or hide it since the last call: an
    /// `Insert` the window got (`crate::shell::take_overlay_presses`), or,
    /// with our window in front, `F3`, or `Insert` polled until a message
    /// of it has come (a title that pumps no key messages). A press seen
    /// both ways counts once.
    fn toggled(&mut self) -> bool {
        let f3 = went_down(&self.f3, VK_F3);
        let insert = went_down(&self.insert, VK_INSERT);
        let presses = crate::shell::take_overlay_presses();
        if presses > 0 {
            self.messages = true;
            if self.polled_at.take().is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                // That press was seen polled and acted on already.
                return presses % 2 == 0;
            }
            return presses % 2 == 1;
        }
        let insert = insert && !self.messages;
        if (f3 || insert) && ours_in_front() {
            if insert {
                self.polled_at = Some(Instant::now());
            }
            return true;
        }
        false
    }

    /// A frame was presented; `line`: the counters go back to 0 right behind
    /// this call. (Hidden, it asks for the keys' state and no more.)
    pub(super) fn frame(&mut self, line: bool) {
        if self.toggled() {
            let now = !shown().fetch_xor(true, Ordering::Relaxed);
            tracing::info!("overlay {}", if now { "shown" } else { "hidden" });
        }
        if !shown().load(Ordering::Relaxed) {
            self.frames = 0;
            return;
        }
        let now = Instant::now();
        if self.frames == 0 && now - self.last > 2 * EVERY {
            // (Shown from here on.)
            (self.since, self.last, self.worst, self.before) = (now, now, 0.0, Counters::now());
            self.history.clear();
            self.frames = 0;
        }
        let ms = (now - self.last).as_secs_f64() * 1e3;
        if self.frames > 0 || !self.history.is_empty() {
            if self.history.len() == HISTORY {
                self.history.pop_front();
            }
            self.history.push_back(ms as f32);
        }
        self.frames += 1;
        self.worst = self.worst.max(ms);
        self.last = now;
        let elapsed = now - self.since;
        if elapsed < EVERY && !(line && elapsed * 2 >= EVERY) {
            return;
        }
        let Some(host) = super::host() else { return };
        let frames = f64::from(self.frames);
        let counters = Counters::now();
        let c = counters.since(self.before, frames);
        self.before = counters;
        let low = {
            let mut sorted: Vec<f32> = self.history.iter().copied().collect();
            sorted.sort_by(f32::total_cmp);
            sorted.get((sorted.len() * 99 / 100).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0)
        };
        let look = Look {
            c,
            ms: elapsed.as_secs_f64() * 1e3 / frames,
            low: f64::from(low),
            worst: self.worst,
            cost: self.cost.as_secs_f64() * 1e6 / frames,
            picture: self.picture,
            host,
        };
        self.lines = text(&look);
        self.changed = true;
        (self.since, self.frames, self.worst) = (now, 0, 0.0);
        self.cost = now.elapsed();
    }

    /// Records the box drawn onto `back`, a buffer of the swap chain of
    /// that size and format in the state to be copied into (left in it).
    pub(super) fn draw(
        &mut self,
        host: &Host,
        list: &HostList,
        back: &ID3D12Resource,
        (width, height): (u32, u32),
        format: DXGI_FORMAT,
    ) {
        if !shown().load(Ordering::Relaxed) || self.lines.is_empty() || self.failed {
            return;
        }
        let began = Instant::now();
        // Not the title's: the frame recorder leaves it out.
        let _ours = crate::replay::record::unrecorded();
        self.picture = (width, height, format);
        if self.pass.as_ref().is_none_or(|p| p.format != format) {
            // (What the card may still read stays: a format changes once or twice in a run.)
            std::mem::forget(self.pass.take());
            match Pass::new(host, format) {
                Ok(pass) => self.pass = Some(pass),
                Err(e) => {
                    tracing::warn!(error = %e, format = format.0, "overlay not made; it stays hidden");
                    self.failed = true;
                    return;
                }
            }
            self.changed = true;
        }
        let Some(pass) = &mut self.pass else { return };
        if std::mem::take(&mut self.changed) {
            let frames: Vec<f32> = self.history.iter().copied().collect();
            pass.write(&self.lines, &frames);
        }
        pass.record(host, &list.list, back, (width, height), scale(height));
        self.cost += began.elapsed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every character the lines use has its own picture, and no two look
    /// alike.
    #[test]
    fn characters_differ() {
        let used: Vec<u8> = (b'0'..=b'9').chain(b'A'..=b'Z').chain(*b".,:/-+=_%()[]<>|! ").collect();
        for (i, a) in used.iter().enumerate() {
            assert_ne!(glyph(*a), glyph(b'#'), "{} has a picture", *a as char);
            assert!(glyph(*a).iter().all(|row| row >> GLYPH.0 == 0));
            for b in &used[i + 1..] {
                assert_ne!(glyph(*a), glyph(*b), "{} {}", *a as char, *b as char);
            }
        }
    }

    #[test]
    fn a_plain_box_has_no_graph_and_fits_the_uploads() {
        let lines = vec![("I".to_owned(), INK_WHITE), (" i".to_owned(), INK_HEAD)];
        let (dots, h) = paint_plain(&lines);
        assert_eq!(h, 2 * RIM + 2 * CELL.1);
        assert_eq!(dots.len(), (PITCH * h) as usize);
        assert_eq!(dots[(RIM * PITCH + RIM + 2) as usize], INK_WHITE);
        assert_eq!(dots[((RIM + CELL.1) * PITCH + RIM + CELL.0 + 2) as usize], INK_HEAD);
        // The most lines still fit what a pass uploads, and more are cut.
        let many: Vec<Line> = (0..PLAIN_LINES + 5).map(|_| ("I".to_owned(), INK_WHITE)).collect();
        let (dots, h) = paint_plain(&many);
        assert_eq!(h, 2 * RIM + PLAIN_LINES * CELL.1);
        assert!(h <= MAX_HEIGHT && dots.len() as u64 <= BYTES);
    }

    #[test]
    fn a_box_is_painted() {
        let lines = vec![("I".to_owned(), INK_WHITE), (" i".to_owned(), INK_HEAD)];
        let frames = [10.0, 10.0, 10.0, 40.0];
        let (dots, h) = paint(&lines, &frames);
        assert_eq!(h, height(2));
        assert_eq!(dots.len(), (PITCH * h) as usize);
        let at = |x: u32, y: u32| dots[(y * PITCH + x) as usize];
        // The rim is background, the first letter's top row lit in its middle.
        assert_eq!(at(0, 0), INK_BACK);
        assert_eq!(at(RIM + 2, RIM), INK_WHITE);
        assert_eq!(at(RIM, RIM), INK_BACK);
        // Small letters are shown as capitals, a line and a cell on, in the line's colour.
        assert_eq!(at(RIM + CELL.0 + 2, RIM + CELL.1), INK_HEAD);
        // Nothing past a line's end.
        assert_eq!(at(RIM + CELL.0 * 2 + 2, RIM + CELL.1), INK_BACK);
        // The graph: the newest frame at the right, four times the median: red, to the top.
        let graph_top = RIM + 2 * CELL.1 + GRAPH_GAP;
        let x = WIDTH - RIM - 1;
        assert_eq!(at(x, graph_top), INK_DIM);
        assert_eq!(at(x, graph_top + GRAPH - 2), INK_BAD);
        assert_eq!(at(x - 1, graph_top + GRAPH - 2), INK_GOOD);
        // A 10 ms frame under a 50 ms ceiling reaches a fifth of the way up.
        assert_eq!(at(x - 1, graph_top + 2), INK_BACK);
    }

    #[test]
    fn the_box_fits_its_buffer() {
        let lines: Vec<Line> = (0..MAX_LINES + 5).map(|i| (format!("LINE {i}"), INK_WHITE)).collect();
        let (dots, h) = paint(&lines, &[1.0; GRAPH_FRAMES + 50]);
        assert_eq!(h, MAX_HEIGHT);
        assert!(dots.len() as u64 <= BYTES);
    }

    #[test]
    fn long_switch_lists_wrap() {
        let words: Vec<String> = (0..40).map(|i| format!("SWITCH_{i}=1")).collect();
        let lines = wrapped("80 SET:", &words, 3);
        assert_eq!(lines.len(), 3);
        assert!(lines.iter().all(|l| l.len() <= COLUMNS as usize));
        assert!(lines[0].starts_with("80 SET:  SWITCH_0=1"));
    }

    #[test]
    fn counters_that_went_back_to_nothing_count_from_there() {
        let (mut a, mut b) = (Counters::default(), Counters::default());
        (a.0[0], b.0[0]) = (10, 30);
        (a.0[1], b.0[1]) = (50, 20);
        let c = b.since(a, 10.0);
        assert_eq!((c[0], c[1]), (2.0, 2.0));
    }

    #[test]
    fn cpu_gpu_ram_overlay_lines_fit_columns_and_glyphs() {
        let lines = [
            format!("GPU {:>3.0}%  BUSY {:.1}  IDLE BEHIND {:.1} MS", 100.0, 999.9, 999.9),
            format!("CPU {:>3.0}% ({:.0}T)  SUBMIT {:>3.0}% ({:.1} MS)", 100.0, 32.0, 100.0, 999.9),
            format!("WAIT GPU {:.1}  RECORD {:.1}  COPY BACK {:.1} MS", 999.9, 999.9, 999.9),
            format!("RAM FREE {:.1}/{:.0}  USE {:.1}  COMMIT {:.1} GB", 12.3, 32.0, 12.3, 99.9),
            format!("MB/F UP {:.1}  TEXTURES {:.1}  BACK {:.1}", 999.9, 999.9, 999.9),
        ];
        for line in &lines {
            assert!(line.len() <= COLUMNS as usize, "too wide ({}): {line}", line.len());
            for b in line.bytes() {
                if b != b' ' {
                    assert_ne!(glyph(b.to_ascii_uppercase()), glyph(b'#'), "missing glyph '{b}' in {line}");
                }
            }
        }
        if let Some(host) = crate::host::host() {
            let look = Look {
                c: [0.0; COUNTERS],
                ms: 33.3,
                low: 60.0,
                worst: 100.0,
                cost: 50.0,
                picture: (1920, 1080, DXGI_FORMAT_R8G8B8A8_UNORM),
                host,
            };
            let full = text(&look);
            assert!(full.len() <= MAX_LINES as usize, "lines {} > {MAX_LINES}", full.len());
            for (line, _) in &full {
                assert!(line.len() <= COLUMNS as usize, "too wide ({}): {line}", line.len());
            }
        }
    }

    /// The box is blended over a picture on the card: outside it the picture
    /// stays, its background darkens what is behind it, its text is lit.
    #[test]
    fn the_box_is_blended_over_the_picture() {
        let Some(host) = crate::host::host() else {
            eprintln!("skipping the overlay readback: no D3D12 device");
            return;
        };
        let format = DXGI_FORMAT_R8G8B8A8_UNORM;
        let (width, height) = (1280u32, 720u32);
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            ..Default::default()
        };
        let mut target: Option<ID3D12Resource> = None;
        unsafe {
            host.device
                .CreateCommittedResource(
                    &D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() },
                    D3D12_HEAP_FLAG_NONE,
                    &desc,
                    D3D12_RESOURCE_STATE_RENDER_TARGET,
                    None,
                    &mut target,
                )
                .unwrap();
        }
        let target = target.unwrap();
        let mut pass = Pass::new(host, format).unwrap();
        let lines = vec![("I".to_owned(), INK_WHITE)];
        pass.write(&lines, &[10.0; 8]);
        let list = host.new_list().unwrap();
        let cmds = &list.list;
        let scale = scale(height);
        let (buffer, footprint) = unsafe {
            cmds.ClearRenderTargetView(host.rtv(Some(&target), None), &[0.5, 0.5, 0.5, 1.0], None);
            cmds.ResourceBarrier(&[transition(&target, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
            pass.record(host, cmds, &target, (width, height), scale);
            cmds.ResourceBarrier(&[transition(&target, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            crate::capture::read_back(&host.device, cmds, &target).unwrap()
        };
        list.close();
        host.execute(&[&list]);
        unsafe { host.device.GetDeviceRemovedReason().unwrap() };
        let pitch = footprint.Footprint.RowPitch as usize;
        let mut mapped = std::ptr::null_mut();
        unsafe { buffer.Map(0, None, Some(&mut mapped)).unwrap() };
        let start = mapped as *const u8;
        let pixel = |x: u32, y: u32| -> [u8; 4] {
            // SAFETY: within the mapped read-back of the whole texture.
            unsafe {
                let at = start.add(footprint.Offset as usize + y as usize * pitch + x as usize * 4);
                std::slice::from_raw_parts(at, 4).try_into().unwrap()
            }
        };
        let margin = 6 * scale;
        let left = width - WIDTH * scale - margin;
        let (outside, back, letter) = (
            pixel(left - 2, margin + 1),
            pixel(left + 1, margin + 1),
            pixel(left + (RIM + 2) * scale, margin + RIM * scale),
        );
        unsafe { buffer.Unmap(0, None) };
        eprintln!("overlay readback: outside {outside:?}, background {back:?}, letter {letter:?}");
        assert!(outside[..3].iter().all(|&v| v.abs_diff(128) <= 1), "outside {outside:?}");
        let darkened = (127.5 * (1.0 - BACK_ALPHA)).round() as u8;
        assert!(back[..3].iter().all(|&v| v.abs_diff(darkened) <= 2), "background {back:?}");
        assert_eq!(letter[..3], [255, 255, 255]);
    }
}
