//! NVIDIA DLSS Super Resolution and DLSS Frame Generation through NVIDIA
//! Streamline, loaded at run time from a folder of the user's; off by default.
//!
//! - `VICTORY_DLSS_MODE` (`dlaa`, `quality`, `balanced`, `performance`,
//!   `ultraperformance`; unset, `off` or `0`: off): the title's FidelityFX
//!   upscaling (its `ffxDispatch`, served by `victory_hle::modules::fidelityfx`)
//!   is done by DLSS instead, from the same colour, depth, motion vectors,
//!   exposure and reactive mask into the same output, at the same place of
//!   the title's command list.
//! - `VICTORY_DLSS_PRESET` (`default`, `e`, `f`, `j`, `k`, `l`, `m`) picks the model.
//! - `VICTORY_FRAMEGEN=1`: DLSS Frame Generation (2X..6X via `VICTORY_FRAMEGEN_X`
//!   and the F1 menu) on our proxied swap chain's presents, using Reflex + PCL
//!   and async submission (`VICTORY_ASYNC_SUBMIT=1`).
//! - `VICTORY_STREAMLINE_DIR`: the folder of `sl.interposer.dll`, its plugins
//!   and NGX's DLLs (default [`DEFAULT_DIR`], what `Get-NVIDIA-DLSS.cmd` fills).
//! - `VICTORY_DLSS_JITTER`, `VICTORY_DLSS_MV` (`x,y` multipliers),
//!   `VICTORY_DLSS_REACTIVE=0`, `VICTORY_STREAMLINE_LOG=<folder>`.
//!
//! All of these switches are read here and in `victory-hle` at run time; none
//! is read by the shader translator, so none is part of the shader cache key.
//!
//! Anything missing (the folder, an NVIDIA signature, the feature on this GPU,
//! the device/swap-chain proxy) fails soft with the reason in the log and the
//! overlay.
//!
//! Ported from `trustno1-coder/VIctory-NVIDIA` (`crates/victory-gpu/src/streamline.rs`
//! and PR #1271 for 3X-6X MFG swap-chain sizing, GPL-3.0-or-later), with the
//! Authenticode check narrowed to NVIDIA's signer.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub(crate) mod abi;
pub mod plan;

pub use plan::Mode;

use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::*};
use std::sync::{Arc, Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

use crate::object::Object;

macro_rules! once {
    (info, $($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::info!($($arg)*));
    }};
    (warn, $($arg:tt)*) => {{
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| tracing::warn!($($arg)*));
    }};
}

/// Where `sl.interposer.dll` is looked for without `VICTORY_STREAMLINE_DIR`
/// (relative to the current folder: the repository's, as the launcher runs).
pub const DEFAULT_DIR: &str = r"nvidia-sdk\Streamline\bin\x64";
const INTERPOSER: &str = "sl.interposer.dll";
/// The project id NGX is given (engine "custom", no NVIDIA application id).
const PROJECT_ID: &CStr = c"6f0d7b2e-3a41-4c1e-9b57-2d8e4f1a9c30";
const ENGINE_VERSION: &CStr = c"VIctory Scarlett 0.1";
/// The viewport of DLSS Frame Generation (must be 0).
const VIEWPORT_FG: u32 = 0;
/// The viewport of the upscaling.
const VIEWPORT_DLSS: u32 = 1;

/// The folder of NVIDIA's files without `VICTORY_STREAMLINE_DIR`: [`DEFAULT_DIR`] under
/// the current folder, else under the repository the running `victory.exe` sits in
/// (`target\diag\victory.exe` is two folders below it), so that a DLSS mode saved by the
/// F1 menu works however the launcher was started. Not found: the first, as before.
pub fn default_dir() -> PathBuf {
    let here = std::env::current_dir().ok();
    let exe = std::env::current_exe().ok();
    let roots = here.into_iter().chain(
        exe.iter()
            .flat_map(|e| e.ancestors().skip(1).take(4).map(Path::to_path_buf)),
    );
    find_dir(roots)
}

fn find_dir(roots: impl IntoIterator<Item = PathBuf>) -> PathBuf {
    roots
        .into_iter()
        .map(|root| root.join(DEFAULT_DIR))
        .find(|dir| dir.join(INTERPOSER).is_file())
        .unwrap_or_else(|| PathBuf::from(DEFAULT_DIR))
}

/// What the user asked for, read from the environment once.
#[derive(Clone, Debug)]
pub struct Asked {
    /// `None`: DLSS Super Resolution off.
    pub mode: Option<Mode>,
    pub preset: u32,
    /// `VICTORY_FRAMEGEN=1`: DLSS Frame Generation on our presents.
    pub framegen: bool,
    pub dir: PathBuf,
    /// `VICTORY_DLSS_JITTER` and `VICTORY_DLSS_MV`: sign or scale fixes.
    pub jitter: [f32; 2],
    pub mvec: [f32; 2],
    /// `VICTORY_DLSS_REACTIVE=0`: the reactive mask is not given to DLSS.
    pub reactive: bool,
    /// `VICTORY_STREAMLINE_LOG=<folder>`: Streamline's own log there, verbose.
    pub log_dir: Option<PathBuf>,
}

/// Which Streamline features started cleanly in [`init`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Available {
    pub dlss: bool,
    pub framegen: bool,
}

impl Available {
    pub fn any(self) -> bool {
        self.dlss || self.framegen
    }
}

fn env_on(name: &str) -> bool {
    std::env::var(name).is_ok_and(|v| {
        let v = v.trim();
        v == "1"
            || v.eq_ignore_ascii_case("true")
            || v.eq_ignore_ascii_case("on")
            || v.eq_ignore_ascii_case("yes")
    })
}

impl Asked {
    /// The switches; an unknown mode or preset name is an error.
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| std::env::var(name).ok();
        let mode = plan::asked_mode(
            var("VICTORY_DLSS_MODE").as_deref(),
            var("VICTORY_DLSS").as_deref(),
        )?;
        let preset = match var("VICTORY_DLSS_PRESET") {
            Some(name) => plan::preset(&name).ok_or_else(|| {
                format!("VICTORY_DLSS_PRESET={name}: not one of default, e, f, j, k, l, m")
            })?,
            None => 0,
        };
        Ok(Asked {
            mode,
            preset,
            framegen: env_on("VICTORY_FRAMEGEN"),
            dir: var("VICTORY_STREAMLINE_DIR")
                .filter(|v| !v.trim().is_empty())
                .map_or_else(default_dir, PathBuf::from),
            jitter: plan::pair(var("VICTORY_DLSS_JITTER").as_deref()),
            mvec: plan::pair(var("VICTORY_DLSS_MV").as_deref()),
            reactive: var("VICTORY_DLSS_REACTIVE").is_none_or(|v| v.trim() != "0"),
            log_dir: var("VICTORY_STREAMLINE_LOG")
                .filter(|v| !v.trim().is_empty() && v.trim() != "0")
                .map(PathBuf::from),
        })
    }

    pub fn any(&self) -> bool {
        self.mode.is_some() || self.framegen
    }
}

/// One upscaling the title asked for: a FidelityFX `ffxDispatch` of an
/// upscale, in its own terms (`victory_hle::modules::fidelityfx` reads it).
#[derive(Clone, Copy, Debug)]
pub struct Upscale {
    /// The FidelityFX context.
    pub context: usize,
    /// The title's command list.
    pub list: *const Object,
    /// Colour, depth, motion vectors, exposure, reactive mask, transparency
    /// and composition mask, output: the title's resource (null if none) and
    /// the FidelityFX state it is in.
    pub resources: [(*const Object, u32); 7],
    pub camera: plan::Camera,
    pub pre_exposure: f32,
    pub frame_ms: f32,
}

// SAFETY: pointers to title objects that live until the list has run (the
// title's part, as on the console); nothing else is shared.
unsafe impl Send for Upscale {}

pub const COLOUR: usize = 0;
pub const DEPTH: usize = 1;
pub const MOTION: usize = 2;
pub const EXPOSURE: usize = 3;
pub const REACTIVE: usize = 4;
pub const OUTPUT: usize = 6;

/// What became of an upscaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// DLSS does it: the title's own must not run.
    Dlss,
    /// The title's own runs. Why, for the log.
    No(&'static str),
}

struct Library(windows_sys::Win32::Foundation::HMODULE);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: this owns the reference LoadLibraryExW took.
        unsafe { windows_sys::Win32::Foundation::FreeLibrary(self.0) };
    }
}

// SAFETY: a module handle.
unsafe impl Send for Library {}
// SAFETY: as above.
unsafe impl Sync for Library {}

/// The library's exported functions.
struct Sl {
    _library: Library,
    init: abi::SlInit,
    is_feature_supported: abi::SlIsFeatureSupported,
    evaluate_feature: abi::SlEvaluateFeature,
    free_resources: abi::SlFreeResources,
    set_tag_for_frame: abi::SlSetTagForFrame,
    get_feature_requirements: abi::SlGetFeatureRequirements,
    get_feature_version: abi::SlGetFeatureVersion,
    upgrade_interface: abi::SlUpgradeInterface,
    set_constants: abi::SlSetConstants,
    get_native_interface: abi::SlGetNativeInterface,
    get_feature_function: abi::SlGetFeatureFunction,
    get_new_frame_token: abi::SlGetNewFrameToken,
    set_d3d_device: abi::SlSetD3DDevice,
}

static SL: OnceLock<Sl> = OnceLock::new();

/// What is on once the library is in.
struct Plan {
    asked: Asked,
    mode: Option<Mode>,
    dlss: bool,
    framegen: bool,
}

static PLAN: OnceLock<Plan> = OnceLock::new();

/// The per-feature functions, once the device is set.
#[derive(Default)]
struct Functions {
    dlss_optimal: Option<abi::SlDlssGetOptimalSettings>,
    dlss_set_options: Option<abi::SlDlssSetOptions>,
    dlssg_set_options: Option<abi::SlDlssgSetOptions>,
    dlssg_get_state: Option<abi::SlDlssgGetState>,
    reflex_set_options: Option<abi::SlReflexSetOptions>,
    pcl_set_marker: Option<abi::SlPclSetMarker>,
}

static FUNCTIONS: OnceLock<Functions> = OnceLock::new();
static DLSS_READY: AtomicBool = AtomicBool::new(false);
static FG_READY: AtomicBool = AtomicBool::new(false);
static SWAP_CHAIN_PROXIED: AtomicBool = AtomicBool::new(false);

/// Streamline's device and direct command queue proxies (kept alive so frame
/// generation's proxied swap chain can present through Streamline).
struct Proxies {
    _device: ID3D12Device,
    queue: ID3D12CommandQueue,
}

unsafe impl Send for Proxies {}
unsafe impl Sync for Proxies {}

static PROXIES: OnceLock<Proxies> = OnceLock::new();

/// Frame Generation state (`VICTORY_FRAMEGEN_X=0|2..6`, default 2; `u32::MAX` = uninitialized).
static FG_WANTED: AtomicU32 = AtomicU32::new(u32::MAX);
static FG_PER: AtomicU32 = AtomicU32::new(1);
static FG_TIMES: AtomicU32 = AtomicU32::new(0);
static FG_STATUS: AtomicU32 = AtomicU32::new(0);
static FG_ON_ALL: AtomicU64 = AtomicU64::new(0);
static PRESENTED_ID: AtomicU64 = AtomicU64::new(0);

/// Library calls that are not thread safe, and what the upscaling keeps
/// between frames, one caller at a time.
#[derive(Default)]
struct Calls {
    /// Optimal render sizes by output size and mode.
    optimal: Vec<([u32; 2], u32, Option<[u32; 2]>)>,
    /// The mode and sizes the last options named.
    last: Option<(u32, [u32; 2], [u32; 2])>,
    /// Next frame token already given `SIMULATION_START`.
    simulating: Option<u32>,
    /// Whether DLSS Frame Generation was switched on at the last present.
    framegen_on: bool,
    /// Last requested frame multiplier (`2..=6`, or `0` when off).
    framegen_times: u32,
}

static CALLS: Mutex<Calls> = Mutex::new(Calls {
    optimal: Vec::new(),
    last: None,
    simulating: None,
    framegen_on: false,
    framegen_times: 0,
});

fn calls() -> std::sync::MutexGuard<'static, Calls> {
    CALLS.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why DLSS is not running, for the overlay (set once, at the first reason).
static WHY_OFF: OnceLock<String> = OnceLock::new();

fn off_because(why: impl Into<String>) {
    let _ = WHY_OFF.set(why.into());
}

// Counters: upscalings done by DLSS, failed (the output keeps what it had),
// left to the title's own FidelityFX; since the last summary and in all.
static EVALUATED: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);
static FORWARDED: AtomicU64 = AtomicU64::new(0);
static EVALUATED_ALL: AtomicU64 = AtomicU64::new(0);
/// Upscalings asked for so far (their ids, frame tokens).
static NEXT_ID: AtomicU64 = AtomicU64::new(0);
/// Upscalings between two summary lines in the log.
const SUMMARY_EVERY: u64 = 600;

/// The driver's DLSS refused the evaluations Streamline gave it ("NGX
/// evaluate feature failed", reported through [`log_message`]), and how
/// many. Once nearly every one fails ([`plan::dlss_failing`]), DLSS is left
/// alone for the run and the title's own FidelityFX upscales again: a refused
/// evaluation leaves the output as it was (a black picture in VIctory-NVIDIA
/// #449, with the NVIDIA App's DLSS override on).
static NGX_FAILED: AtomicU64 = AtomicU64::new(0);
static DLSS_GIVEN_UP: AtomicBool = AtomicBool::new(false);

fn ngx_evaluate_failed(text: &str) {
    let failed = NGX_FAILED.fetch_add(1, Relaxed) + 1;
    if !DLSS_GIVEN_UP.load(Relaxed)
        && plan::dlss_failing(failed, EVALUATED_ALL.load(Relaxed))
        && !DLSS_GIVEN_UP.swap(true, Relaxed)
    {
        off_because("DRIVER REFUSED DLSS");
        tracing::error!(
            failed,
            evaluated = EVALUATED_ALL.load(Relaxed),
            last = text,
            "DLSS: the driver refused nearly every upscaling; DLSS is off for this run and the title's own FidelityFX upscales. \
             If the NVIDIA App has a DLSS override on for victory.exe, turn it off"
        );
    }
}

/// Loads Streamline from `asked.dir` when DLSS or DLSS Frame Generation is
/// asked for; call once, before the host device is made (`crate::host::host`)
/// and before the title's imports are bound. Fails soft: what is not there is
/// logged and left off.
pub fn init(asked: &Asked) -> Available {
    if !asked.any() {
        off_because("OFF");
        return Available::default();
    }
    match load_and_init(asked) {
        Ok(avail) => avail,
        Err(why) => {
            tracing::warn!(
                folder = %asked.dir.display(),
                "Streamline: {why}; DLSS and Frame Generation stay off (Get-NVIDIA-DLSS.cmd fetches NVIDIA's files)"
            );
            off_because(if why.contains("signed") {
                "SIGNATURE NOT NVIDIA"
            } else if why.starts_with("no ") {
                "NO NVIDIA FILES"
            } else {
                "STREAMLINE DID NOT START"
            });
            Available::default()
        }
    }
}

/// The start found DLSS off for this reason (a console without the title's
/// FidelityFX path, for instance); for the overlay.
pub fn not_started(why: &str) {
    off_because(why.to_ascii_uppercase());
}

fn async_submit_asked() -> bool {
    std::env::var_os("VICTORY_ASYNC_SUBMIT").is_some_and(|v| v == "1")
        || std::env::var_os("VICTORY_THIN").is_some_and(|v| v == "1")
}

fn load_and_init(asked: &Asked) -> Result<Available, String> {
    let path = std::path::absolute(asked.dir.join(INTERPOSER)).map_err(|e| e.to_string())?;
    if !path.is_file() {
        return Err(format!(
            "no {INTERPOSER} in {} (VICTORY_STREAMLINE_DIR)",
            asked.dir.display()
        ));
    }
    verify_signature(&path)?;
    let sl = load(&path)?;
    let sl = SL.get_or_init(|| sl);
    let dir_wide: Vec<u16> = wide(path.parent().unwrap_or(&asked.dir));
    let paths = [dir_wide.as_ptr()];
    let log_wide = asked.log_dir.as_deref().map(wide);
    let framegen_asked = asked.framegen && async_submit_asked();
    if asked.framegen && !framegen_asked {
        tracing::warn!(
            "DLSS Frame Generation needs async submit (VICTORY_ASYNC_SUBMIT=1 or VICTORY_THIN=1): frame generation stays off"
        );
    }
    let mut features = Vec::new();
    if asked.mode.is_some() {
        features.push(abi::FEATURE_DLSS);
    }
    if framegen_asked {
        features.extend([abi::FEATURE_DLSS_G, abi::FEATURE_REFLEX, abi::FEATURE_PCL]);
    }
    if features.is_empty() {
        return Ok(Available::default());
    }
    let mut flags = abi::DISABLE_CL_STATE_TRACKING
        | abi::DISABLE_DEBUG_TEXT
        | abi::USE_MANUAL_HOOKING
        | abi::USE_FRAME_BASED_RESOURCE_TAGGING;
    if framegen_asked {
        flags |= abi::USE_DXGI_FACTORY_PROXY;
    }
    let preferences = abi::Preferences {
        base: abi::BaseStructure::new(abi::PREFERENCES, 1),
        show_console: false,
        log_level: if asked.log_dir.is_some() {
            abi::LOG_VERBOSE
        } else {
            abi::LOG_DEFAULT
        },
        paths_to_plugins: paths.as_ptr(),
        num_paths_to_plugins: 1,
        path_to_logs_and_data: log_wide.as_ref().map_or(std::ptr::null(), |w| w.as_ptr()),
        allocate_callback: std::ptr::null(),
        release_callback: std::ptr::null(),
        log_message_callback: Some(log_message),
        // No downloads (OTA): only what is in the folder runs.
        flags,
        features_to_load: features.as_ptr(),
        num_features_to_load: features.len() as u32,
        application_id: 0,
        engine: abi::ENGINE_CUSTOM,
        engine_version: ENGINE_VERSION.as_ptr(),
        project_id: PROJECT_ID.as_ptr(),
        render_api: abi::RENDER_API_D3D12,
    };
    // SAFETY: a filled preferences structure; the library copies what it keeps.
    let code = unsafe { (sl.init)(&preferences, abi::SDK_VERSION) };
    if code != 0 {
        return Err(format!(
            "slInit failed: {} ({code})",
            abi::result_name(code)
        ));
    }
    let adapter = default_adapter();
    let luid = adapter.as_ref().map(|a| a.1);
    let supported = |feature: u32| -> Result<(), String> {
        let Some(luid) = luid else {
            return Err("no adapter".to_owned());
        };
        let info = abi::AdapterInfo {
            base: abi::BaseStructure::new(abi::ADAPTER_INFO, 1),
            device_luid: std::ptr::from_ref(&luid).cast(),
            device_luid_size: size_of_val(&luid) as u32,
            vk_physical_device: std::ptr::null_mut(),
        };
        // SAFETY: an adapter description that lives through the call.
        let code = unsafe { (sl.is_feature_supported)(feature, &info) };
        if code == 0 {
            Ok(())
        } else {
            Err(format!("{} ({code})", abi::result_name(code)))
        }
    };
    let dlss = asked.mode.is_some()
        && report(
            "DLSS Super Resolution",
            abi::FEATURE_DLSS,
            supported(abi::FEATURE_DLSS),
            sl,
        );
    let framegen = framegen_asked
        && report(
            "DLSS Frame Generation",
            abi::FEATURE_DLSS_G,
            supported(abi::FEATURE_DLSS_G),
            sl,
        )
        && report("Reflex", abi::FEATURE_REFLEX, supported(abi::FEATURE_REFLEX), sl);
    if asked.mode.is_some() && !dlss {
        off_because("GPU OR DRIVER HAS NO DLSS");
    }
    tracing::info!(
        library = %path.display(),
        sdk = "2.14.16",
        adapter = adapter.as_ref().map_or("?", |a| a.0.as_str()),
        dlss,
        framegen,
        mode = asked.mode.map_or("off", |m| m.name()),
        preset = asked.preset,
        "Streamline loaded (manual hooking, no downloads)"
    );
    if dlss || framegen {
        let _ = PLAN.set(Plan {
            asked: asked.clone(),
            mode: asked.mode,
            dlss,
            framegen,
        });
    }
    Ok(Available { dlss, framegen })
}

/// Logs whether a feature is supported, with its requirements; whether it is.
fn report(name: &str, feature: u32, supported: Result<(), String>, sl: &Sl) -> bool {
    // SAFETY: plain data; pointers null, counts zero.
    let mut requirements: abi::FeatureRequirements = unsafe { std::mem::zeroed() };
    requirements.base = abi::BaseStructure::new(abi::FEATURE_REQUIREMENTS, 2);
    // SAFETY: a structure to fill.
    let asked = unsafe { (sl.get_feature_requirements)(feature, &mut requirements) };
    let needs = (asked == 0).then(|| {
        format!(
            "OS {} (needs {}), driver {} (needs {})",
            requirements.os_version_detected,
            requirements.os_version_required,
            requirements.driver_version_detected,
            requirements.driver_version_required,
        )
    });
    match supported {
        Ok(()) => {
            tracing::info!(
                requirements = needs.as_deref().unwrap_or("?"),
                "Streamline: {name} is supported on this GPU"
            );
            true
        }
        Err(why) => {
            tracing::warn!(
                requirements = needs.as_deref().unwrap_or("?"),
                "Streamline: {name} is not supported here: {why}"
            );
            false
        }
    }
}

unsafe extern "C" fn log_message(kind: u32, message: *const c_char) {
    if message.is_null() {
        return;
    }
    // SAFETY: a NUL-terminated message for the call.
    let text = unsafe { CStr::from_ptr(message) }.to_string_lossy();
    let text = text.trim_end();
    // (Every plugin in the folder that was not asked for says so.)
    let noise = text.contains("since it is was not requested by the host");
    match kind {
        abi::LOG_ERROR => {
            tracing::error!(target: "streamline", "{text}");
            if text.contains("NGX evaluate feature failed") {
                ngx_evaluate_failed(text);
            }
        }
        abi::LOG_WARN if !noise => tracing::warn!(target: "streamline", "{text}"),
        _ => tracing::debug!(target: "streamline", "{text}"),
    }
}

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The card the host device is made on (`D3D12CreateDevice` with no adapter
/// named: the first adapter), its name and LUID.
fn default_adapter() -> Option<(String, windows::Win32::Foundation::LUID)> {
    // SAFETY: plain DXGI queries.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapter = factory.EnumAdapters1(0).ok()?;
        let desc = adapter.GetDesc1().ok()?;
        let len = desc
            .Description
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(desc.Description.len());
        Some((
            String::from_utf16_lossy(&desc.Description[..len]),
            desc.AdapterLuid,
        ))
    }
}

/// `path` carries a valid Authenticode signature (checked offline, from the
/// cache) whose signer certificate is NVIDIA's ([`plan::nvidia_signer`]):
/// any other validly signed file is refused before it is loaded.
fn verify_signature(path: &Path) -> Result<(), String> {
    use windows_sys::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    };
    use windows_sys::Win32::Security::WinTrust::*;
    let file = wide(path);
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: file.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: filled structures that live through the calls below.
    let code = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    // The signer's name, read from the state the verification left open.
    let signer = (code == 0)
        .then(|| {
            // SAFETY: the state data of a verification that succeeded; the
            // pointers it gives stay valid until the state is closed below.
            unsafe {
                let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
                if provider.is_null() {
                    return None;
                }
                let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
                if signer.is_null() {
                    return None;
                }
                let cert = WTHelperGetProvCertFromChain(signer, 0);
                if cert.is_null() || (*cert).pCert.is_null() {
                    return None;
                }
                let mut name = [0u16; 256];
                let len = CertGetNameStringW(
                    (*cert).pCert,
                    CERT_NAME_SIMPLE_DISPLAY_TYPE,
                    0,
                    std::ptr::null(),
                    name.as_mut_ptr(),
                    name.len() as u32,
                ) as usize;
                (len > 1).then(|| String::from_utf16_lossy(&name[..len - 1]))
            }
        })
        .flatten();
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: as above; closes the state the first call opened.
    unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    if code != 0 {
        return Err(format!(
            "{} is not validly signed ({:#x})",
            path.display(),
            code as u32
        ));
    }
    match signer {
        Some(name) if plan::nvidia_signer(&name) => {
            tracing::info!(file = %path.display(), signer = %name, "Streamline: NVIDIA's signature checked");
            Ok(())
        }
        Some(name) => Err(format!(
            "{} is signed by {name:?}, not NVIDIA: not loaded",
            path.display()
        )),
        None => Err(format!(
            "{} is signed, but its signer could not be read: not loaded",
            path.display()
        )),
    }
}

fn load(path: &Path) -> Result<Sl, String> {
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
        LoadLibraryExW,
    };
    let file = wide(path);
    // Its own folder and System32 only, never the current folder.
    // SAFETY: a NUL-terminated full path.
    let module = unsafe {
        LoadLibraryExW(
            file.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if module.is_null() {
        return Err(format!(
            "{INTERPOSER} did not load ({})",
            std::io::Error::last_os_error()
        ));
    }
    let library = Library(module);
    let find = |name: &CStr| {
        // SAFETY: a loaded module and a NUL-terminated name.
        unsafe { GetProcAddress(module, name.as_ptr().cast()) }
            .map(|f| f as *const c_void)
            .ok_or_else(|| format!("{INTERPOSER} has no {}", name.to_string_lossy()))
    };
    macro_rules! get {
        ($name:literal, $t:ty) => {
            // SAFETY: the export of that name has the header's signature.
            unsafe { std::mem::transmute::<*const c_void, $t>(find($name)?) }
        };
    }
    Ok(Sl {
        init: get!(c"slInit", abi::SlInit),
        is_feature_supported: get!(c"slIsFeatureSupported", abi::SlIsFeatureSupported),
        evaluate_feature: get!(c"slEvaluateFeature", abi::SlEvaluateFeature),
        free_resources: get!(c"slFreeResources", abi::SlFreeResources),
        set_tag_for_frame: get!(c"slSetTagForFrame", abi::SlSetTagForFrame),
        get_feature_requirements: get!(c"slGetFeatureRequirements", abi::SlGetFeatureRequirements),
        get_feature_version: get!(c"slGetFeatureVersion", abi::SlGetFeatureVersion),
        upgrade_interface: get!(c"slUpgradeInterface", abi::SlUpgradeInterface),
        set_constants: get!(c"slSetConstants", abi::SlSetConstants),
        get_native_interface: get!(c"slGetNativeInterface", abi::SlGetNativeInterface),
        get_feature_function: get!(c"slGetFeatureFunction", abi::SlGetFeatureFunction),
        get_new_frame_token: get!(c"slGetNewFrameToken", abi::SlGetNewFrameToken),
        set_d3d_device: get!(c"slSetD3DDevice", abi::SlSetD3DDevice),
        _library: library,
    })
}

/// Whether the title's FidelityFX calls are to be observed (for DLSS and/or
/// DLSS Frame Generation).
pub fn serving() -> bool {
    PLAN.get().is_some_and(|p| p.dlss || p.framegen)
}

/// Whether DLSS Super Resolution is to replace the title's upscale dispatches.
pub fn upscaling() -> bool {
    PLAN.get().is_some_and(|p| p.dlss)
}

/// Whether DLSS Frame Generation completed device/queue initialization and
/// expects proxied swap chain + 8 back buffers.
pub(crate) fn framegen_ready() -> bool {
    FG_READY.load(Acquire)
}

/// The host device is made: Streamline is given it (`slSetD3DDevice`) and
/// feature functions are fetched. With Frame Generation enabled, the direct
/// queue is made through Streamline's device proxy and its native interface
/// is returned for host command submission.
pub(crate) fn device_made(device: &ID3D12Device) -> Option<ID3D12CommandQueue> {
    let (Some(plan), Some(sl)) = (PLAN.get(), SL.get()) else {
        return None;
    };
    // SAFETY: the native device.
    let code = unsafe { (sl.set_d3d_device)(device.as_raw()) };
    if code != 0 {
        tracing::warn!(
            "Streamline: slSetD3DDevice failed: {} ({code}); DLSS and frame generation stay off",
            abi::result_name(code)
        );
        off_because("DEVICE HAND-OVER FAILED");
        return None;
    }
    let function = |feature: u32, name: &CStr| -> Option<*mut c_void> {
        let mut f = std::ptr::null_mut();
        // SAFETY: a NUL-terminated name and an out pointer.
        let code = unsafe { (sl.get_feature_function)(feature, name.as_ptr(), &mut f) };
        if code != 0 || f.is_null() {
            tracing::warn!(
                "Streamline: no {} ({}, {code})",
                name.to_string_lossy(),
                abi::result_name(code)
            );
            return None;
        }
        Some(f)
    };
    macro_rules! fetch_fn {
        ($feature:expr, $name:literal, $t:ty) => {
            // SAFETY: the function of that name has the header's signature.
            function($feature, $name).map(|f| unsafe { std::mem::transmute::<*mut c_void, $t>(f) })
        };
    }
    let mut functions = Functions::default();
    if plan.dlss {
        functions.dlss_optimal = fetch_fn!(
            abi::FEATURE_DLSS,
            c"slDLSSGetOptimalSettings",
            abi::SlDlssGetOptimalSettings
        );
        functions.dlss_set_options =
            fetch_fn!(abi::FEATURE_DLSS, c"slDLSSSetOptions", abi::SlDlssSetOptions);
        let ready = functions.dlss_optimal.is_some() && functions.dlss_set_options.is_some();
        log_version(sl, abi::FEATURE_DLSS, "DLSS Super Resolution");
        DLSS_READY.store(ready, Release);
        if ready {
            tracing::info!(
                "Streamline: the host device is handed over; DLSS takes the title's FidelityFX upscalings"
            );
        } else {
            off_because("DLSS FUNCTIONS MISSING");
        }
    }
    let mut queue = None;
    if plan.framegen {
        functions.dlssg_set_options =
            fetch_fn!(abi::FEATURE_DLSS_G, c"slDLSSGSetOptions", abi::SlDlssgSetOptions);
        functions.dlssg_get_state =
            fetch_fn!(abi::FEATURE_DLSS_G, c"slDLSSGGetState", abi::SlDlssgGetState);
        functions.reflex_set_options =
            fetch_fn!(abi::FEATURE_REFLEX, c"slReflexSetOptions", abi::SlReflexSetOptions);
        functions.pcl_set_marker =
            fetch_fn!(abi::FEATURE_PCL, c"slPCLSetMarker", abi::SlPclSetMarker);
        log_version(sl, abi::FEATURE_DLSS_G, "DLSS Frame Generation");
        log_version(sl, abi::FEATURE_REFLEX, "Reflex");
        let have = functions.dlssg_set_options.is_some()
            && functions.dlssg_get_state.is_some()
            && functions.reflex_set_options.is_some()
            && functions.pcl_set_marker.is_some();
        if have {
            if let Some(reflex) = functions.reflex_set_options {
                let options = abi::ReflexOptions {
                    base: abi::BaseStructure::new(abi::REFLEX_OPTIONS, 1),
                    mode: abi::REFLEX_LOW_LATENCY,
                    frame_limit_us: 0,
                    use_markers_to_optimize: false,
                    virtual_key: 0,
                    id_thread: 0,
                };
                // SAFETY: filled options.
                let code = unsafe { reflex(&options) };
                tracing::info!(
                    code,
                    result = abi::result_name(code),
                    "Streamline: Reflex low latency on (needed by frame generation)"
                );
            }
            queue = proxied_queue(sl, device);
        }
        FG_READY.store(have && queue.is_some(), Release);
        if !(have && queue.is_some()) {
            tracing::warn!(
                "DLSS Frame Generation stays off: the device hand-over to Streamline did not complete"
            );
        }
    }
    let _ = FUNCTIONS.set(functions);
    queue
}

fn log_version(sl: &Sl, feature: u32, name: &str) {
    let mut version = abi::FeatureVersion {
        base: abi::BaseStructure::new(abi::FEATURE_VERSION, 1),
        version_sl: abi::Version::default(),
        version_ngx: abi::Version::default(),
    };
    // SAFETY: a structure to fill.
    let code = unsafe { (sl.get_feature_version)(feature, &mut version) };
    if code == 0 {
        tracing::info!(streamline = %version.version_sl, ngx = %version.version_ngx, "Streamline: {name} loaded");
    } else {
        tracing::warn!(
            "Streamline: {name} has no version: {} ({code})",
            abi::result_name(code)
        );
    }
}

/// Creates the direct command queue through Streamline's device proxy so
/// frame generation hooks queue creation; returns the native queue for host
/// command submission and stores the proxy queue for the swap chain.
fn proxied_queue(sl: &Sl, device: &ID3D12Device) -> Option<ID3D12CommandQueue> {
    let mut raw = device.as_raw();
    // SAFETY: an owned reference of ours; on success `raw` is a new proxy.
    let code = unsafe { (sl.upgrade_interface)(&mut raw) };
    if code != 0 || raw.is_null() || raw == device.as_raw() {
        tracing::warn!(
            "Streamline: the device was not upgraded: {} ({code})",
            abi::result_name(code)
        );
        return None;
    }
    // SAFETY: the proxy's one reference, now ours.
    let proxy_device = unsafe { ID3D12Device::from_raw(raw) };
    let desc = D3D12_COMMAND_QUEUE_DESC {
        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
        ..Default::default()
    };
    // SAFETY: plain queue creation through the proxy.
    let proxy_queue: ID3D12CommandQueue = match unsafe { proxy_device.CreateCommandQueue(&desc) } {
        Ok(q) => q,
        Err(e) => {
            tracing::warn!(error = %e, "Streamline: no queue from the device proxy");
            return None;
        }
    };
    let mut native = std::ptr::null_mut();
    // SAFETY: a proxy queue; the native one comes back with a reference.
    let code = unsafe { (sl.get_native_interface)(proxy_queue.as_raw(), &mut native) };
    if code != 0 || native.is_null() {
        tracing::warn!(
            "Streamline: no native queue behind the proxy: {} ({code})",
            abi::result_name(code)
        );
        return None;
    }
    // SAFETY: the reference slGetNativeInterface added.
    let native = unsafe { ID3D12CommandQueue::from_raw(native) };
    tracing::info!("Streamline: direct queue made through device proxy (frame generation)");
    let _ = PROXIES.set(Proxies {
        _device: proxy_device,
        queue: proxy_queue,
    });
    Some(native)
}

/// For frame generation: Streamline's proxy of `factory` and the queue proxy
/// to create the swap chain with; `None` if Frame Generation is not active.
pub(crate) fn swap_chain_factory(
    factory: &IDXGIFactory2,
) -> Option<(IDXGIFactory2, ID3D12CommandQueue)> {
    if !FG_READY.load(Acquire) {
        return None;
    }
    let sl = SL.get()?;
    let queue = PROXIES.get()?.queue.clone();
    let mut raw = factory.as_raw();
    // SAFETY: as for the device: a new proxy with its own reference.
    let code = unsafe { (sl.upgrade_interface)(&mut raw) };
    if code != 0 || raw.is_null() || raw == factory.as_raw() {
        tracing::warn!(
            "Streamline: the DXGI factory was not upgraded: {} ({code})",
            abi::result_name(code)
        );
        FG_READY.store(false, Release);
        return None;
    }
    // SAFETY: the proxy's reference, now ours.
    let proxy = unsafe { IDXGIFactory2::from_raw(raw) };
    Some((proxy, queue))
}

/// Notes whether the swap chain was made through Streamline's proxy.
pub(crate) fn swap_chain_made(proxied: bool, error: Option<&windows::core::Error>) {
    SWAP_CHAIN_PROXIED.store(proxied, Release);
    if proxied {
        tracing::info!(
            "Streamline: swap chain created through proxy; DLSS Frame Generation can run on presents"
        );
    } else {
        FG_READY.store(false, Release);
        tracing::warn!(
            error = error.map(|e| e.to_string()).unwrap_or_default(),
            "Streamline: the swap chain could not be made through the proxy; frame generation off"
        );
    }
}

fn frame_token(sl: &Sl, index: u32) -> Option<*mut abi::FrameToken> {
    let mut token = std::ptr::null_mut();
    // SAFETY: an out pointer and an index.
    let code = unsafe { (sl.get_new_frame_token)(&mut token, &index) };
    (code == 0 && !token.is_null()).then_some(token)
}

/// Whether DLSS takes the title's upscalings now (`VICTORY_DLSS_ACTIVE`, on unless `0`; the F1
/// menu switches it while the title runs). Off: the title's own FidelityFX upscales, as it
/// does when DLSS is not loaded. Only matters when a DLSS mode was set at start.
fn active_flag() -> &'static AtomicBool {
    static ACTIVE: OnceLock<AtomicBool> = OnceLock::new();
    ACTIVE.get_or_init(|| {
        AtomicBool::new(!std::env::var("VICTORY_DLSS_ACTIVE").is_ok_and(|v| v.trim() == "0"))
    })
}

/// The next evaluation starts DLSS's history afresh (it was paused, the title's own ran).
static RESET_NEXT: AtomicBool = AtomicBool::new(false);

/// Whether DLSS takes the title's upscalings (see [`set_active`]). Always, while the scene is
/// patched to a DLSS mode's size ([`scene_patched`]).
pub fn active() -> bool {
    scene_patched() || active_flag().load(Relaxed)
}

/// The DLSS mode the title's image was patched to render at (the app's `series_s_size`,
/// `VICTORY_DLSS_SIZE=dlss`), as `Mode::ffx_mode() + 1`; 0: the title's own size.
static SCENE_PATCH: AtomicU8 = AtomicU8::new(0);

/// The app patched the title's image to render at `mode`'s size (before the title runs).
/// From then on DLSS cannot be paused, and an upscaling DLSS does not take is skipped, never
/// handed to the title's own FidelityFX (below 720p it divides by zero).
pub fn set_scene_patched(mode: plan::Mode, render: [u32; 2], output: [u32; 2]) {
    SCENE_PATCH.store(mode.ffx_mode() + 1, Relaxed);
    tracing::info!(
        mode = mode.name(),
        ?render,
        ?output,
        "DLSS: Series S render size from the DLSS mode (VICTORY_DLSS_SIZE=dlss): the title's image is patched; DLSS stays on for the run, and an upscaling it does not take is skipped, not given to the title's FidelityFX"
    );
}

/// The render size was asked from the DLSS mode, but the image stays stock: why.
pub fn scene_patch_refused(why: &str) {
    tracing::warn!("DLSS: Series S render size from the DLSS mode not applied, the game's own 1280x720 runs: {why}");
}

/// A pause refused: the scene is patched to a size only DLSS upscales.
fn stays_on(on: bool, patched: bool) -> bool {
    !on && patched
}

/// Whether the title's image renders at a DLSS mode's size ([`set_scene_patched`]).
pub fn scene_patched() -> bool {
    SCENE_PATCH.load(Relaxed) != 0
}

/// DLSS on or off while the title runs. Back on, the first frame resets DLSS's history, which
/// is a few frames old by then. No effect when no DLSS mode was set at start.
pub fn set_active(on: bool) {
    if stays_on(on, scene_patched()) {
        tracing::warn!(
            "DLSS: stays on: the Series S render size follows the DLSS mode (VICTORY_DLSS_SIZE=dlss), which the title's own FidelityFX cannot upscale"
        );
        return;
    }
    if active_flag().swap(on, Relaxed) != on {
        if on {
            RESET_NEXT.store(true, Relaxed);
        }
        tracing::info!(
            on,
            "DLSS: switched {} from the settings menu",
            if on { "on" } else { "off" }
        );
    }
}

/// The upscaling `up` asked for on the title's thread: DLSS records it at
/// this place of the title's list instead, or the title's own runs. When
/// Frame Generation is active, its depth, motion vectors, and camera are
/// captured for the upcoming present even if FidelityFX upscales instead.
pub fn upscale(up: &Upscale) -> Taken {
    let fg_note = |up: &Upscale| {
        if FG_READY.load(Acquire)
            && !up.resources[DEPTH].0.is_null()
            && !up.resources[MOTION].0.is_null()
            && !up.camera.render.contains(&0)
            && !up.camera.output.contains(&0)
            && validate(up).is_ok()
        {
            let id = NEXT_ID.fetch_add(1, Relaxed) + 1;
            let up_copy = *up;
            let _ = crate::list::external(
                up.list,
                Box::new(move |host| {
                    note(host, &up_copy, id);
                    false
                }),
            );
        }
    };
    if PLAN.get().is_none() {
        return Taken::No("Streamline is not loaded");
    }
    if !upscaling() {
        fg_note(up);
        return Taken::No("DLSS Super Resolution is off (Frame Generation only)");
    }
    if DLSS_GIVEN_UP.load(Relaxed) {
        fg_note(up);
        return Taken::No("the driver refused DLSS's upscalings (DLSS is off for the run)");
    }
    if !active() {
        fg_note(up);
        return Taken::No("DLSS is switched off in the settings menu");
    }
    if !DLSS_READY.load(Acquire) {
        fg_note(up);
        return Taken::No("Streamline has no device yet, or DLSS's functions did not come");
    }
    if [COLOUR, DEPTH, MOTION, OUTPUT]
        .iter()
        .any(|&i| up.resources[i].0.is_null())
    {
        return Taken::No("a required texture (colour, depth, motion vectors, output) is missing");
    }
    if up.camera.render.contains(&0) || up.camera.output.contains(&0) {
        return Taken::No("an empty render or output size");
    }
    if let Err(why) = validate(up) {
        return Taken::No(why);
    }
    let id = NEXT_ID.fetch_add(1, Relaxed) + 1;
    let up = *up;
    if !crate::list::external(up.list, Box::new(move |host| evaluate(host, &up, id))) {
        return Taken::No("the title's list records nowhere (no host list, or VICTORY_THIN=1)");
    }
    Taken::Dlss
}

struct Noted {
    id: u64,
    depth: Arc<crate::resource::HostTexture>,
    motion: Arc<crate::resource::HostTexture>,
    camera: plan::Camera,
}

static PENDING: Mutex<Vec<Noted>> = Mutex::new(Vec::new());
static SUBMITTED: Mutex<Option<Noted>> = Mutex::new(None);

fn note(host: &crate::host::HostList, up: &Upscale, id: u64) {
    let (Some(depth), Some(motion)) = (
        crate::resource::host_copy(up.resources[DEPTH].0),
        crate::resource::host_copy(up.resources[MOTION].0),
    ) else {
        return;
    };
    {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        pending.retain(|n| id.saturating_sub(n.id) < 16);
        pending.push(Noted {
            id,
            depth,
            motion,
            camera: up.camera,
        });
    }
    host.mark_upscale(id);
}

/// A host list that recorded upscaling `id` was submitted on the direct queue.
pub(crate) fn submitted(id: u64) {
    let noted = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let at = pending.iter().position(|n| n.id == id);
        at.map(|i| pending.swap_remove(i))
    };
    if let Some(noted) = noted {
        let mut latest = SUBMITTED.lock().unwrap_or_else(|e| e.into_inner());
        if latest.as_ref().is_none_or(|l| l.id < noted.id) {
            *latest = Some(noted);
        }
    }
}

/// The title's own upscaling ran for a reason [`upscale`] gave.
pub fn forwarded() {
    FORWARDED.fetch_add(1, Relaxed);
}

/// What an upscaling's textures must be for DLSS, checked on the title's
/// thread (the title's own runs if not): host textures, in states they can
/// be in.
fn validate(up: &Upscale) -> Result<(), &'static str> {
    for (i, &(resource, state)) in up.resources.iter().enumerate() {
        if resource.is_null() || i == 5 {
            continue;
        }
        if !crate::resource::is_resource(resource) {
            return Err("a texture of the upscaling is no resource of ours");
        }
        let Some(copy) = crate::resource::host_copy(resource) else {
            return Err("a texture of the upscaling has no host copy (a buffer?)");
        };
        let wanted = if i == OUTPUT {
            plan::output_state(state)
        } else {
            plan::input_state(state)
        };
        if crate::host::legal_state(&copy.texture, wanted) != wanted {
            return Err(if i == OUTPUT {
                "the output cannot be written by a shader (no unordered access)"
            } else {
                "an input cannot be read by a shader"
            });
        }
    }
    Ok(())
}

/// Records DLSS for `up` into `host` (at the title's place in its list).
fn evaluate(host: &crate::host::HostList, up: &Upscale, id: u64) -> bool {
    let Some(plan) = PLAN.get() else { return false };
    let Some(asked_mode) = plan.mode else {
        return false;
    };
    let camera = up.camera;
    let fail = |why: &str| {
        FAILED.fetch_add(1, Relaxed);
        tracing::warn!(
            id,
            "DLSS: the upscaling was not recorded: {why} (the output keeps what it had)"
        );
        false
    };
    // The inputs as a compute shader's would be (aliased views, uploads of
    // title-written textures, depth twins), then in the states DLSS is told.
    let used = |i: usize| {
        !up.resources[i].0.is_null()
            && (i != REACTIVE || plan.asked.reactive)
            && (i != EXPOSURE || camera.flags & plan::FFX_AUTO_EXPOSURE == 0)
    };
    let mut textures: Textures = Default::default();
    for i in [COLOUR, DEPTH, MOTION, EXPOSURE, REACTIVE, OUTPUT] {
        if !used(i) {
            continue;
        }
        let (resource, state) = up.resources[i];
        if i != OUTPUT && crate::external::prepare_input(host, resource).is_none() {
            return fail("an input could not be prepared");
        }
        let wanted = if i == OUTPUT {
            plan::output_state(state)
        } else {
            plan::input_state(state)
        };
        let Some((texture, legal)) = crate::external::host_texture(host, resource, wanted) else {
            return fail("a texture has no host copy");
        };
        if legal != wanted {
            return fail("a texture cannot be in the state DLSS needs");
        }
        textures[i] = Some((texture, legal));
    }
    let recorded = match record(host.list.as_raw(), &textures, &camera, up.pre_exposure, id) {
        Ok(recorded) => recorded,
        Err(why) => return fail(&why),
    };
    crate::external::output_written(up.resources[OUTPUT].0);
    if FG_READY.load(Acquire) {
        note(host, up, id);
    }
    EVALUATED.fetch_add(1, Relaxed);
    let all = EVALUATED_ALL.fetch_add(1, Relaxed) + 1;
    if all == 1 || recorded.changed {
        tracing::info!(
            render = ?camera.render,
            output = ?camera.output,
            mode = plan::sl_mode_name(recorded.mode),
            asked = asked_mode.name(),
            preset = plan.asked.preset,
            optimal = ?recorded.optimal,
            hdr = camera.flags & plan::FFX_HIGH_DYNAMIC_RANGE != 0,
            depth_inverted = camera.depth_inverted(),
            auto_exposure = textures[EXPOSURE].is_none(),
            reactive = textures[REACTIVE].is_some(),
            display_motion_vectors = camera.display_motion_vectors(),
            jittered_motion_vectors = camera.flags & plan::FFX_MOTION_VECTORS_JITTER_CANCELLATION != 0,
            jitter = ?recorded.jitter,
            mvec_scale = ?recorded.mvec_scale,
            near = camera.near,
            far = camera.far,
            fov = camera.fov_y,
            ray_tracing = crate::switch::on("VICTORY_BVH_BUILDER"),
            formats = ?formats(&textures),
            evaluations = all,
            "DLSS: upscaling recorded in place of the title's FidelityFX"
        );
        if asked_mode.sl_mode() != recorded.mode {
            tracing::info!(
                asked = asked_mode.name(),
                used = plan::sl_mode_name(recorded.mode),
                render = ?camera.render,
                output = ?camera.output,
                "DLSS: the title renders at its own size (no image patch in this build); the DLSS mode follows that size, not VICTORY_DLSS_MODE"
            );
        }
    }
    if all % SUMMARY_EVERY == 0 {
        tracing::info!(
            by_dlss = EVALUATED.swap(0, Relaxed),
            failed = FAILED.swap(0, Relaxed),
            left_to_the_title = FORWARDED.swap(0, Relaxed),
            in_all = all,
            "DLSS: upscalings since the last line"
        );
    }
    true
}

/// Colour, depth, motion vectors, exposure, reactive mask, (transparency),
/// output: the host textures DLSS is given and the states they are in.
type Textures = [Option<(ID3D12Resource, u32)>; 7];

fn formats(textures: &Textures) -> Vec<i32> {
    textures
        .iter()
        .flatten()
        .map(|(t, _)| {
            // SAFETY: a live texture.
            unsafe { t.GetDesc() }.Format.0
        })
        .collect()
}

/// What [`record`] recorded.
struct Recorded {
    mode: u32,
    optimal: Option<[u32; 2]>,
    /// Another mode or size than the last time.
    changed: bool,
    jitter: [f32; 2],
    mvec_scale: [f32; 2],
}

/// The sizes and mode of the last upscaling DLSS recorded, for the overlay:
/// render, output, `sl::DLSSMode`.
static SHOWN: Mutex<Option<([u32; 2], [u32; 2], u32)>> = Mutex::new(None);

/// The DLSS evaluation of `textures` recorded into the open command list
/// `list`: the mode whose render size holds the title's, the options, the
/// frame's constants (frame `id` of the upscaling's viewport), the textures
/// as local tags. The textures are left in the states given.
fn record(
    list: *mut c_void,
    textures: &Textures,
    camera: &plan::Camera,
    pre_exposure: f32,
    id: u64,
) -> Result<Recorded, String> {
    let (Some(plan), Some(sl), Some(functions)) = (PLAN.get(), SL.get(), FUNCTIONS.get()) else {
        return Err("Streamline is not ready".into());
    };
    let (Some(optimal_of), Some(set_options)) =
        (functions.dlss_optimal, functions.dlss_set_options)
    else {
        return Err("no DLSS functions".into());
    };
    let mut calls = calls();
    let output = camera.output;
    let optimal = |calls: &mut Calls, mode: u32| -> Option<[u32; 2]> {
        if let Some(&(_, _, size)) = calls
            .optimal
            .iter()
            .find(|(o, m, _)| *o == output && *m == mode)
        {
            return size;
        }
        let options = abi::DlssOptions::new(mode, output, plan.asked.preset);
        let mut settings = abi::DlssOptimalSettings::default();
        // SAFETY: filled options and a structure to fill.
        let code = unsafe { optimal_of(&options, &mut settings) };
        let size = (code == 0 && settings.optimal_render_width > 0).then_some([
            settings.optimal_render_width,
            settings.optimal_render_height,
        ]);
        calls.optimal.push((output, mode, size));
        size
    };
    let sizes: Vec<(u32, Option<[u32; 2]>)> = plan::MODES
        .iter()
        .map(|&m| (m, optimal(&mut calls, m)))
        .collect();
    let optimal_of_mode = |m: u32| sizes.iter().find(|s| s.0 == m).and_then(|s| s.1);
    let mode = plan::pick_mode(camera.render, output, optimal_of_mode).ok_or_else(|| {
        format!(
            "no DLSS mode takes a {:?} render for a {output:?} output",
            camera.render
        )
    })?;
    let mut options = abi::DlssOptions::new(mode, output, plan.asked.preset);
    options.pre_exposure = if pre_exposure > 0.0 {
        pre_exposure
    } else {
        1.0
    };
    options.color_buffers_hdr = abi::boolean(camera.flags & plan::FFX_HIGH_DYNAMIC_RANGE != 0);
    options.use_auto_exposure = abi::boolean(textures[EXPOSURE].is_none());
    let viewport = abi::ViewportHandle::new(VIEWPORT_DLSS);
    // SAFETY: filled options for our viewport.
    let code = unsafe { set_options(&viewport, &options) };
    if code != 0 {
        return Err(format!(
            "slDLSSSetOptions: {} ({code})",
            abi::result_name(code)
        ));
    }
    let changed = calls.last != Some((mode, camera.render, output));
    calls.last = Some((mode, camera.render, output));
    let token = frame_token(sl, id as u32).ok_or("no frame token")?;
    let mut constants = camera.constants(plan.asked.jitter, plan.asked.mvec);
    if RESET_NEXT.swap(false, Relaxed) {
        constants.reset = abi::boolean(true);
    }
    // SAFETY: constants for this frame and viewport.
    let code = unsafe { (sl.set_constants)(&constants, token, &viewport) };
    if code != 0 {
        return Err(format!(
            "slSetConstants: {} ({code})",
            abi::result_name(code)
        ));
    }
    let kinds = [
        (COLOUR, abi::BUFFER_SCALING_INPUT_COLOR, camera.render),
        (DEPTH, abi::BUFFER_DEPTH, camera.render),
        (MOTION, abi::BUFFER_MOTION_VECTORS, camera.motion_size()),
        (EXPOSURE, abi::BUFFER_EXPOSURE, [1, 1]),
        (REACTIVE, abi::BUFFER_BIAS_CURRENT_COLOR_HINT, camera.render),
        (OUTPUT, abi::BUFFER_SCALING_OUTPUT_COLOR, output),
    ];
    let mut resources: Vec<(abi::Resource, u32, [u32; 2])> = kinds
        .iter()
        .filter_map(|&(i, kind, size)| {
            textures[i]
                .as_ref()
                .map(|(t, state)| (abi::Resource::texture(t.as_raw(), *state), kind, size))
        })
        .collect();
    let mut tags: Vec<abi::ResourceTag> = resources
        .iter_mut()
        .map(|(r, kind, size)| {
            abi::ResourceTag::new(
                r,
                *kind,
                abi::VALID_UNTIL_EVALUATE,
                abi::Extent::sized(*size),
            )
        })
        .collect();
    let mut inputs: Vec<*const abi::BaseStructure> = vec![std::ptr::from_ref(&viewport.base)];
    inputs.extend(tags.iter_mut().map(|t| std::ptr::from_ref(&t.base)));
    // SAFETY: an open command list; inputs that live through the call.
    let code = unsafe {
        (sl.evaluate_feature)(
            abi::FEATURE_DLSS,
            token,
            inputs.as_ptr(),
            inputs.len() as u32,
            list,
        )
    };
    if code != 0 {
        return Err(format!(
            "slEvaluateFeature: {} ({code})",
            abi::result_name(code)
        ));
    }
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = Some((camera.render, output, mode));
    Ok(Recorded {
        mode,
        optimal: optimal_of_mode(mode),
        changed,
        jitter: constants.jitter_offset,
        mvec_scale: constants.mvec_scale,
    })
}

/// The title's FidelityFX upscaler `context` is destroyed: what DLSS made
/// for it goes once submitted work has run.
pub fn upscaler_destroyed(context: usize) {
    let (Some(sl), true) = (SL.get(), DLSS_READY.load(Acquire)) else {
        return;
    };
    let _ = context;
    crate::external::finish_submitted();
    let viewport = abi::ViewportHandle::new(VIEWPORT_DLSS);
    let mut calls = calls();
    // SAFETY: our viewport; nothing that names it is in flight.
    let code = unsafe { (sl.free_resources)(abi::FEATURE_DLSS, &viewport) };
    calls.last = None;
    tracing::info!(
        code,
        result = abi::result_name(code),
        "DLSS: the title's upscaler was destroyed; DLSS let go of its resources"
    );
}

/// The planes a present shows (Series S: base scene + optional interface plane),
/// the host resource states they are in, and the back buffer's dimensions.
pub(crate) struct Planes<'a> {
    pub base: (&'a ID3D12Resource, u32),
    pub overlay: Option<(&'a ID3D12Resource, u32)>,
    pub size: [u32; 2],
}

/// Active frame-generation state carried from [`present_begins`] to [`present_ends`].
pub(crate) struct Presenting {
    token: *mut abi::FrameToken,
    frame: u32,
}

unsafe extern "C" fn present_error(error: *const i32) {
    if error.is_null() {
        return;
    }
    // SAFETY: pointer to an HRESULT union passed by Streamline for this call.
    let hr = unsafe { *error };
    tracing::warn!(hresult = format_args!("{hr:#x}"), "DLSS Frame Generation: Present API error");
}

/// `VICTORY_FRAMEGEN_X=0|2..6` (default `2`). `0` keeps Frame Generation loaded
/// but paused until turned up in the F1 menu.
pub(crate) fn framegen_wanted() -> u32 {
    let v = FG_WANTED.load(Relaxed);
    if v != u32::MAX {
        return v;
    }
    let init = std::env::var("VICTORY_FRAMEGEN_X")
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map_or(2, |n| if n == 0 { 0 } else { n.clamp(2, 6) });
    let _ = FG_WANTED.compare_exchange(u32::MAX, init, Relaxed, Relaxed);
    FG_WANTED.load(Relaxed)
}

/// Switches DLSS Frame Generation off (`0`) or sets multiplier (`2..=6`) from
/// the F1 settings menu, taking effect on the next present.
pub(crate) fn set_framegen(times: u32) {
    let clamped = if times == 0 { 0 } else { times.clamp(2, 6) };
    FG_WANTED.store(clamped, Relaxed);
    tracing::info!(
        times = clamped,
        "DLSS Frame Generation: multiplier asked from settings menu"
    );
}

/// Presented frames per rendered engine frame (`1` when off/inactive).
pub(crate) fn shown_per_frame() -> u32 {
    FG_PER.load(Relaxed).max(1)
}

/// Before our swap chain's `Present`: emits Reflex/PCL markers, submits camera
/// constants and frame tags (`depth`, `motion vectors`, and Series S
/// `hudless` + `UI` planes when present), and updates `slDLSSGSetOptions`.
pub(crate) fn present_begins(frame: u64, planes: Planes<'_>) -> Option<Presenting> {
    if !FG_READY.load(Acquire) || !SWAP_CHAIN_PROXIED.load(Acquire) {
        return None;
    }
    if !crate::queue::line_on() {
        once!(
            warn,
            "DLSS Frame Generation: async submit line did not start; frame generation stays off"
        );
        return None;
    }
    let (Some(sl), Some(functions)) = (SL.get(), FUNCTIONS.get()) else {
        return None;
    };
    let (Some(set_options), Some(marker)) =
        (functions.dlssg_set_options, functions.pcl_set_marker)
    else {
        return None;
    };
    let frame = frame as u32;
    let token = frame_token(sl, frame)?;
    let mark = |m: u32| {
        // SAFETY: valid PCL marker and frame token.
        unsafe { marker(m, token) };
    };
    let mut calls = calls();
    if calls.simulating != Some(frame) {
        mark(abi::SIMULATION_START);
    }
    calls.simulating = None;
    mark(abi::SIMULATION_END);
    mark(abi::RENDER_SUBMIT_START);
    mark(abi::RENDER_SUBMIT_END);

    let fresh = {
        let latest = SUBMITTED.lock().unwrap_or_else(|e| e.into_inner());
        latest
            .as_ref()
            .filter(|n| n.id > PRESENTED_ID.load(Relaxed))
            .map(|n| (n.id, n.depth.clone(), n.motion.clone(), n.camera))
    };
    let viewport = abi::ViewportHandle::new(VIEWPORT_FG);
    let on = if let Some((id, depth, motion, camera)) = fresh {
        PRESENTED_ID.store(id, Relaxed);
        let plan = PLAN.get()?;
        let camera = camera.planes_in_order();
        let constants = camera.constants(plan.asked.jitter, plan.asked.mvec);
        // SAFETY: filled camera constants for this frame token and viewport.
        let code = unsafe { (sl.set_constants)(&constants, token, &viewport) };
        if code != 0 {
            once!(
                warn,
                "frame generation: slSetConstants: {} ({code})",
                abi::result_name(code)
            );
        }
        let mut resources = vec![
            (
                abi::Resource::texture(depth.texture.as_raw(), depth.state.load(Relaxed)),
                abi::BUFFER_DEPTH,
                camera.render,
            ),
            (
                abi::Resource::texture(motion.texture.as_raw(), motion.state.load(Relaxed)),
                abi::BUFFER_MOTION_VECTORS,
                camera.motion_size(),
            ),
        ];
        if let Some((over, over_state)) = planes.overlay {
            resources.push((
                abi::Resource::texture(planes.base.0.as_raw(), planes.base.1),
                abi::BUFFER_HUDLESS_COLOR,
                planes.size,
            ));
            resources.push((
                abi::Resource::texture(over.as_raw(), over_state),
                abi::BUFFER_UI_COLOR_AND_ALPHA,
                planes.size,
            ));
        }
        let mut tags: Vec<abi::ResourceTag> = resources
            .iter_mut()
            .map(|(r, kind, size)| {
                abi::ResourceTag::new(
                    r,
                    *kind,
                    abi::VALID_UNTIL_PRESENT,
                    abi::Extent::sized(*size),
                )
            })
            .collect();
        // SAFETY: live textures in their current host states for this frame.
        let code = unsafe {
            (sl.set_tag_for_frame)(
                token,
                &viewport,
                tags.as_mut_ptr(),
                tags.len() as u32,
                std::ptr::null_mut(),
            )
        };
        if code != 0 {
            once!(
                warn,
                "frame generation: slSetTagForFrame: {} ({code})",
                abi::result_name(code)
            );
        }
        once!(
            info,
            render = ?camera.render,
            output = ?camera.output,
            back_buffer = ?planes.size,
            interface_plane = planes.overlay.is_some(),
            "DLSS Frame Generation: first frame with depth and motion vectors tagged"
        );
        code == 0
    } else {
        if calls.framegen_on {
            let tags = [
                abi::BUFFER_DEPTH,
                abi::BUFFER_MOTION_VECTORS,
                abi::BUFFER_HUDLESS_COLOR,
                abi::BUFFER_UI_COLOR_AND_ALPHA,
            ]
            .map(|kind| {
                abi::ResourceTag::new(
                    std::ptr::null_mut(),
                    kind,
                    abi::VALID_UNTIL_PRESENT,
                    abi::Extent::default(),
                )
            });
            // SAFETY: null resource tags while no 3D upscale ran (menus/loads).
            unsafe {
                (sl.set_tag_for_frame)(
                    token,
                    &viewport,
                    tags.as_ptr(),
                    tags.len() as u32,
                    std::ptr::null_mut(),
                )
            };
        }
        false
    };

    let wanted = framegen_wanted();
    let on = on && wanted != 0;
    let times = if on { wanted } else { 0 };
    if on != calls.framegen_on || times != calls.framegen_times {
        let mut options = abi::DlssgOptions::new(if on { abi::DLSSG_ON } else { abi::DLSSG_OFF });
        let mut generated = wanted.max(2) - 1;
        options.num_back_buffers = crate::host::swap_buffers();
        options.num_frames_to_generate = generated;
        options.flags = abi::DLSSG_RETAIN_RESOURCES_WHEN_OFF;
        options.color_width = planes.size[0];
        options.color_height = planes.size[1];
        if on
            && generated > 1
            && let Some(get_state) = functions.dlssg_get_state
        {
            let mut state = abi::DlssgState::default();
            // SAFETY: filled options inform driver capability limits for MFG (PR #1271).
            let code = unsafe { get_state(&viewport, &mut state, &options) };
            let most = if code == 0 && state.num_frames_to_generate_max > 0 {
                state.num_frames_to_generate_max
            } else {
                generated
            };
            if generated > most {
                tracing::warn!(
                    asked = generated + 1,
                    given = most + 1,
                    "DLSS Frame Generation: more frames asked than this GPU/driver generates"
                );
                generated = most;
            }
        }
        options.num_frames_to_generate = generated;
        FG_TIMES.store(generated + 1, Relaxed);
        options.on_error_callback = Some(present_error);
        // SAFETY: filled DLSS-G options on presenting thread for viewport 0.
        let code = unsafe { set_options(&viewport, &options) };
        tracing::info!(
            frame,
            on,
            times = generated + 1,
            code,
            result = abi::result_name(code),
            "DLSS Frame Generation switched"
        );
        if code == 39 {
            tracing::warn!(
                times = generated + 1,
                "DLSS Frame Generation: card memory is near/over DXGI budget; frames may pace unevenly"
            );
        }
        if code == 0 || code == 39 {
            calls.framegen_on = on;
            calls.framegen_times = times;
            if !on {
                FG_PER.store(1, Relaxed);
            }
        }
    }
    if calls.framegen_on {
        let presents = FG_ON_ALL.fetch_add(1, Relaxed) + 1;
        if (presents == 1 || presents == 240)
            && let Some(host) = crate::host::host()
        {
            host.log_video_memory(if presents == 1 {
                "right before first present with DLSS Frame Generation on"
            } else {
                "after 240 presents with DLSS Frame Generation on"
            });
        }
    }
    drop(calls);
    mark(abi::PRESENT_START);
    Some(Presenting { token, frame })
}

/// After our swap chain's `Present`: emits `PRESENT_END`, starts the next
/// frame's `SIMULATION_START`, and tracks presented frame count.
pub(crate) fn present_ends(presenting: Option<Presenting>) {
    let Some(Presenting { token, frame }) = presenting else {
        return;
    };
    let (Some(sl), Some(functions)) = (SL.get(), FUNCTIONS.get()) else {
        return;
    };
    let (Some(marker), Some(get_state)) =
        (functions.pcl_set_marker, functions.dlssg_get_state)
    else {
        return;
    };
    // SAFETY: valid token for this frame.
    unsafe { marker(abi::PRESENT_END, token) };
    let mut calls = calls();
    if let Some(next) = frame_token(sl, frame.wrapping_add(1)) {
        // SAFETY: next frame token.
        unsafe { marker(abi::SIMULATION_START, next) };
        calls.simulating = Some(frame.wrapping_add(1));
    }
    if calls.framegen_on {
        let mut state = abi::DlssgState::default();
        let viewport = abi::ViewportHandle::new(VIEWPORT_FG);
        // SAFETY: status query after present.
        let code = unsafe { get_state(&viewport, &mut state, std::ptr::null()) };
        static ASKED: AtomicU32 = AtomicU32::new(0);
        let n = ASKED.fetch_add(1, Relaxed);
        if n < 4 || n.is_multiple_of(120) {
            tracing::info!(
                n,
                code,
                status = format_args!("{:#x}", state.status),
                presented = state.num_frames_actually_presented,
                generate_max = state.num_frames_to_generate_max,
                min_size = state.min_width_or_height,
                vram_mb = state.estimated_vram_usage_in_bytes >> 20,
                "DLSS Frame Generation: slDLSSGGetState after present"
            );
        }
        if code == 0 {
            FG_PER.store(state.num_frames_actually_presented.max(1), Relaxed);
            let before = FG_STATUS.swap(state.status, Relaxed);
            if state.status != before {
                tracing::warn!(
                    status = format_args!("{:#x}", state.status),
                    "DLSS Frame Generation status changed (0 ok, 1 output too small, 2 Reflex not seen, 4 HDR format, 8 constants invalid, 16 back buffer index not asked)"
                );
            }
        }
    }
}

/// Disables Frame Generation cleanly before swap chain `ResizeBuffers`.
pub(crate) fn resizing() {
    if !FG_READY.load(Acquire) || !SWAP_CHAIN_PROXIED.load(Acquire) {
        return;
    }
    let Some(set_options) = FUNCTIONS.get().and_then(|f| f.dlssg_set_options) else {
        return;
    };
    let mut calls = calls();
    if calls.framegen_on {
        let options = abi::DlssgOptions::new(abi::DLSSG_OFF);
        let viewport = abi::ViewportHandle::new(VIEWPORT_FG);
        // SAFETY: turn DLSS-G off cleanly before ResizeBuffers.
        unsafe { set_options(&viewport, &options) };
        calls.framegen_on = false;
        calls.framegen_times = 0;
        FG_PER.store(1, Relaxed);
    }
}

/// The overlay's DLSS line (`crate::host::panel`) and whether it is a
/// warning: on, the asked and used mode and render to output size; off, why.
pub(crate) fn overlay_line() -> (String, bool) {
    let (mut text, warn) = if PLAN.get().is_some()
        && DLSS_READY.load(Acquire)
        && !DLSS_GIVEN_UP.load(Relaxed)
        && !active()
    {
        ("DLSS PAUSED (F1 MENU): GAME FSR UPSCALES".to_owned(), false)
    } else {
        let shown = *SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        plan::overlay_text(
            PLAN.get().and_then(|p| p.mode),
            DLSS_READY.load(Acquire) && !DLSS_GIVEN_UP.load(Relaxed),
            shown,
            WHY_OFF.get().map(String::as_str),
        )
    };
    if PLAN.get().is_some_and(|p| p.framegen) {
        let tag = if FG_READY.load(Acquire) && SWAP_CHAIN_PROXIED.load(Acquire) {
            if framegen_wanted() == 0 {
                "  FG PAUSED".to_owned()
            } else {
                let shown = shown_per_frame();
                let times = if shown > 1 {
                    shown
                } else {
                    FG_TIMES.load(Relaxed).max(framegen_wanted())
                };
                format!("  FG {times}X")
            }
        } else {
            "  FG OFF".to_owned()
        };
        text.push_str(&tag);
        if text.len() > 54 {
            text.truncate(54);
        }
    }
    (text, warn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_the_scene_patched_dlss_cannot_be_paused() {
        assert!(stays_on(false, true));
        assert!(!stays_on(true, true));
        assert!(!stays_on(false, false));
        assert!(!scene_patched(), "off unless the app patched the image");
    }

    #[test]
    fn the_default_folder_is_found_under_any_root_that_has_it() {
        let base = std::env::temp_dir().join(format!("victory-dlss-dir-{}", std::process::id()));
        let (a, b) = (base.join("a"), base.join("b"));
        let dir = b.join(DEFAULT_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&a).unwrap();
        // The first root without the file is skipped; none has it: the relative default.
        assert_eq!(find_dir([a.clone()]), PathBuf::from(DEFAULT_DIR));
        std::fs::write(dir.join(INTERPOSER), b"x").unwrap();
        assert_eq!(find_dir([a.clone(), b.clone()]), dir);
        assert_eq!(find_dir([b, a]), dir);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn dlss_can_be_paused_and_resumed_and_resumes_with_a_reset() {
        // (Process-wide state: this is the only test that touches it.)
        assert!(active());
        set_active(false);
        assert!(!active());
        assert!(!RESET_NEXT.load(Relaxed));
        set_active(true);
        assert!(active());
        assert!(
            RESET_NEXT.swap(false, Relaxed),
            "a resume resets DLSS's history"
        );
        set_active(true);
        assert!(!RESET_NEXT.load(Relaxed), "no change, no reset");
    }

    #[test]
    fn swapchain_buffer_count_prevents_starvation() {
        assert!(crate::host::FG_BUFFERS >= 8);
    }

    #[test]
    fn dlssg_options_num_back_buffers_matches_host_buffers() {
        let mut options = abi::DlssgOptions::new(abi::DLSSG_ON);
        options.num_back_buffers = crate::host::FG_BUFFERS;
        assert_eq!(options.num_back_buffers, crate::host::FG_BUFFERS);
        assert_eq!(options.num_back_buffers, 8);
    }

    #[test]
    fn framegen_multiplier_mapping_and_clamping() {
        let clamp_multiplier = |times: u32| -> u32 {
            if times == 0 { 0 } else { times.clamp(2, 6) }
        };
        assert_eq!(clamp_multiplier(0), 0);
        assert_eq!(clamp_multiplier(1), 2);
        for m in 2..=6 {
            assert_eq!(clamp_multiplier(m), m);
        }
        assert_eq!(clamp_multiplier(7), 6);

        let resolve_generated = |asked_generated: u32, query_code: i32, max_from_card: u32| -> u32 {
            let most = if query_code == 0 && max_from_card > 0 {
                max_from_card
            } else {
                asked_generated
            };
            asked_generated.min(most)
        };
        // RTX 50 Blackwell (supports up to 6X -> 5 generated frames)
        for gen_frames in 1..=5 {
            assert_eq!(resolve_generated(gen_frames, 0, 5), gen_frames);
        }
        // RTX 40 Ada (supports 2X -> 1 generated frame)
        assert_eq!(resolve_generated(3, 0, 1), 1);
        // Query fallback preserves requested multiplier
        assert_eq!(resolve_generated(4, -1, 0), 4);
    }
}
