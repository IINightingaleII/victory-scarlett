//! NVIDIA DLSS Super Resolution through NVIDIA Streamline, loaded at run time
//! from a folder of the user's; off by default.
//!
//! - `VICTORY_DLSS_MODE` (`dlaa`, `quality`, `balanced`, `performance`,
//!   `ultraperformance`; unset, `off` or `0`: off): the title's FidelityFX
//!   upscaling (its `ffxDispatch`, served by `victory_hle::modules::fidelityfx`)
//!   is done by DLSS instead, from the same colour, depth, motion vectors,
//!   exposure and reactive mask into the same output, at the same place of
//!   the title's command list. The title picks its own render size (no image
//!   patch here): the DLSS mode used is the one whose render size holds the
//!   title's, and the asked mode is reported beside it.
//! - `VICTORY_DLSS_PRESET` (`default`, `e`, `f`, `j`, `k`, `l`, `m`) picks the model.
//! - `VICTORY_STREAMLINE_DIR`: the folder of `sl.interposer.dll`, its plugins
//!   and NGX's DLLs (default [`DEFAULT_DIR`], what `Get-NVIDIA-DLSS.cmd` fills).
//! - `VICTORY_DLSS_JITTER`, `VICTORY_DLSS_MV` (`x,y` multipliers),
//!   `VICTORY_DLSS_REACTIVE=0`, `VICTORY_STREAMLINE_LOG=<folder>`.
//!
//! Super Resolution only: no frame generation, no Reflex, no swap chain or
//! queue proxy. Streamline gets the device (`slSetD3DDevice`) and records into
//! our host lists; nothing of D3D12 or DXGI is hooked. All of these switches
//! are read here and in `victory-hle` at run time; none is read by the shader
//! translator, so none is part of the shader cache key.
//!
//! Anything missing (the folder, an NVIDIA signature, the feature on this GPU,
//! the device hand-over) leaves the title's own FidelityFX upscaling as it
//! was, with the reason in the log and the overlay.
//!
//! Ported from trustno1-coder/VIctory-NVIDIA (`crates/victory-gpu/src/streamline.rs`,
//! readmet3xt-lab/foxhound `fc8b9ca`, `4fcaebd`, `c1cbdc9`; GPL-3.0-or-later),
//! with frame generation, the swap chain proxy and AMD FSR 3 left out, and the
//! Authenticode check narrowed to NVIDIA's signer.

#![allow(clippy::not_unsafe_ptr_arg_deref)]

pub(crate) mod abi;
pub mod plan;

pub use plan::Mode;

use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*};
use std::sync::{Mutex, OnceLock};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::Interface;

use crate::object::Object;

/// Where `sl.interposer.dll` is looked for without `VICTORY_STREAMLINE_DIR`
/// (relative to the current folder: the repository's, as the launcher runs).
pub const DEFAULT_DIR: &str = r"nvidia-sdk\Streamline\bin\x64";
const INTERPOSER: &str = "sl.interposer.dll";
/// The project id NGX is given (engine "custom", no NVIDIA application id).
const PROJECT_ID: &CStr = c"6f0d7b2e-3a41-4c1e-9b57-2d8e4f1a9c30";
const ENGINE_VERSION: &CStr = c"VIctory Scarlett 0.1";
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
    /// `None`: DLSS off.
    pub mode: Option<Mode>,
    pub preset: u32,
    pub dir: PathBuf,
    /// `VICTORY_DLSS_JITTER` and `VICTORY_DLSS_MV`: sign or scale fixes.
    pub jitter: [f32; 2],
    pub mvec: [f32; 2],
    /// `VICTORY_DLSS_REACTIVE=0`: the reactive mask is not given to DLSS.
    pub reactive: bool,
    /// `VICTORY_STREAMLINE_LOG=<folder>`: Streamline's own log there, verbose.
    pub log_dir: Option<PathBuf>,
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
        self.mode.is_some()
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
    get_feature_requirements: abi::SlGetFeatureRequirements,
    get_feature_version: abi::SlGetFeatureVersion,
    set_constants: abi::SlSetConstants,
    get_feature_function: abi::SlGetFeatureFunction,
    get_new_frame_token: abi::SlGetNewFrameToken,
    set_d3d_device: abi::SlSetD3DDevice,
}

static SL: OnceLock<Sl> = OnceLock::new();

/// What is on once the library is in.
struct Plan {
    asked: Asked,
    mode: Mode,
}

static PLAN: OnceLock<Plan> = OnceLock::new();

/// The per-feature functions, once the device is set.
#[derive(Default)]
struct Functions {
    dlss_optimal: Option<abi::SlDlssGetOptimalSettings>,
    dlss_set_options: Option<abi::SlDlssSetOptions>,
}

static FUNCTIONS: OnceLock<Functions> = OnceLock::new();
static DLSS_READY: AtomicBool = AtomicBool::new(false);

/// Library calls that are not thread safe, and what the upscaling keeps
/// between frames, one caller at a time.
#[derive(Default)]
struct Calls {
    /// Optimal render sizes by output size and mode.
    optimal: Vec<([u32; 2], u32, Option<[u32; 2]>)>,
    /// The mode and sizes the last options named.
    last: Option<(u32, [u32; 2], [u32; 2])>,
}

static CALLS: Mutex<Calls> = Mutex::new(Calls {
    optimal: Vec::new(),
    last: None,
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

/// Loads Streamline from `asked.dir` when DLSS is asked for; call once,
/// before the host device is made (`crate::host::host`) and before the
/// title's imports are bound. Fails soft: what is not there is logged and
/// left off. Whether DLSS may take the title's upscalings.
pub fn init(asked: &Asked) -> bool {
    let Some(mode) = asked.mode else {
        off_because("OFF");
        return false;
    };
    match load_and_init(asked, mode) {
        Ok(on) => on,
        Err(why) => {
            tracing::warn!(
                folder = %asked.dir.display(),
                "Streamline: {why}; DLSS stays off and the title's own FidelityFX upscales (Get-NVIDIA-DLSS.cmd fetches NVIDIA's files)"
            );
            off_because(if why.contains("signed") {
                "SIGNATURE NOT NVIDIA"
            } else if why.starts_with("no ") {
                "NO NVIDIA FILES"
            } else {
                "STREAMLINE DID NOT START"
            });
            false
        }
    }
}

/// The start found DLSS off for this reason (a console without the title's
/// FidelityFX path, for instance); for the overlay.
pub fn not_started(why: &str) {
    off_because(why.to_ascii_uppercase());
}

fn load_and_init(asked: &Asked, mode: Mode) -> Result<bool, String> {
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
    let features = [abi::FEATURE_DLSS];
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
        // No downloads (OTA): only what is in the folder runs. Manual hooking:
        // nothing of D3D12 or DXGI is hooked; no proxies are asked for.
        flags: abi::DISABLE_CL_STATE_TRACKING
            | abi::DISABLE_DEBUG_TEXT
            | abi::USE_MANUAL_HOOKING
            | abi::USE_FRAME_BASED_RESOURCE_TAGGING,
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
    let supported = match adapter.as_ref() {
        None => Err("no adapter".to_owned()),
        Some((_, luid)) => {
            let info = abi::AdapterInfo {
                base: abi::BaseStructure::new(abi::ADAPTER_INFO, 1),
                device_luid: std::ptr::from_ref(luid).cast(),
                device_luid_size: size_of_val(luid) as u32,
                vk_physical_device: std::ptr::null_mut(),
            };
            // SAFETY: an adapter description that lives through the call.
            let code = unsafe { (sl.is_feature_supported)(abi::FEATURE_DLSS, &info) };
            if code == 0 {
                Ok(())
            } else {
                Err(format!("{} ({code})", abi::result_name(code)))
            }
        }
    };
    let dlss = report(supported, sl);
    if !dlss {
        off_because("GPU OR DRIVER HAS NO DLSS");
    }
    tracing::info!(
        library = %path.display(),
        sdk = "2.14.16",
        adapter = adapter.as_ref().map_or("?", |a| a.0.as_str()),
        dlss,
        mode = mode.name(),
        preset = asked.preset,
        "Streamline loaded for DLSS Super Resolution (manual hooking, no downloads, no frame generation)"
    );
    if dlss {
        let _ = PLAN.set(Plan {
            asked: asked.clone(),
            mode,
        });
    }
    Ok(dlss)
}

/// Logs whether DLSS is supported, with its requirements; whether it is.
fn report(supported: Result<(), String>, sl: &Sl) -> bool {
    // SAFETY: plain data; pointers null, counts zero.
    let mut requirements: abi::FeatureRequirements = unsafe { std::mem::zeroed() };
    requirements.base = abi::BaseStructure::new(abi::FEATURE_REQUIREMENTS, 2);
    // SAFETY: a structure to fill.
    let asked = unsafe { (sl.get_feature_requirements)(abi::FEATURE_DLSS, &mut requirements) };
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
                "Streamline: DLSS Super Resolution is supported on this GPU"
            );
            true
        }
        Err(why) => {
            tracing::warn!(
                requirements = needs.as_deref().unwrap_or("?"),
                "Streamline: DLSS Super Resolution is not supported here: {why}"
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
        get_feature_requirements: get!(c"slGetFeatureRequirements", abi::SlGetFeatureRequirements),
        get_feature_version: get!(c"slGetFeatureVersion", abi::SlGetFeatureVersion),
        set_constants: get!(c"slSetConstants", abi::SlSetConstants),
        get_feature_function: get!(c"slGetFeatureFunction", abi::SlGetFeatureFunction),
        get_new_frame_token: get!(c"slGetNewFrameToken", abi::SlGetNewFrameToken),
        set_d3d_device: get!(c"slSetD3DDevice", abi::SlSetD3DDevice),
        _library: library,
    })
}

/// Whether the title's FidelityFX calls are to be served (DLSS loaded):
/// `victory_hle` then puts its own in front of them.
pub fn serving() -> bool {
    PLAN.get().is_some()
}

/// Whether DLSS is to take the title's upscale dispatches.
pub fn upscaling() -> bool {
    PLAN.get().is_some()
}

/// The host device is made: Streamline is given it (`slSetD3DDevice`) and
/// DLSS's functions are fetched. Nothing else changes: the device, its queue
/// and our swap chain stay ours.
pub(crate) fn device_made(device: &ID3D12Device) {
    let (Some(_), Some(sl)) = (PLAN.get(), SL.get()) else {
        return;
    };
    // SAFETY: the native device.
    let code = unsafe { (sl.set_d3d_device)(device.as_raw()) };
    if code != 0 {
        tracing::warn!(
            "Streamline: slSetD3DDevice failed: {} ({code}); DLSS stays off",
            abi::result_name(code)
        );
        off_because("DEVICE HAND-OVER FAILED");
        return;
    }
    let function = |name: &CStr| -> Option<*mut c_void> {
        let mut f = std::ptr::null_mut();
        // SAFETY: a NUL-terminated name and an out pointer.
        let code = unsafe { (sl.get_feature_function)(abi::FEATURE_DLSS, name.as_ptr(), &mut f) };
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
    let functions = Functions {
        // SAFETY: the functions of those names have the header's signatures.
        dlss_optimal: function(c"slDLSSGetOptimalSettings").map(|f| unsafe {
            std::mem::transmute::<*mut c_void, abi::SlDlssGetOptimalSettings>(f)
        }),
        // SAFETY: as above.
        dlss_set_options: function(c"slDLSSSetOptions")
            .map(|f| unsafe { std::mem::transmute::<*mut c_void, abi::SlDlssSetOptions>(f) }),
    };
    let ready = functions.dlss_optimal.is_some() && functions.dlss_set_options.is_some();
    log_version(sl);
    let _ = FUNCTIONS.set(functions);
    DLSS_READY.store(ready, Release);
    if ready {
        tracing::info!(
            "Streamline: the host device is handed over; DLSS takes the title's FidelityFX upscalings"
        );
    } else {
        off_because("DLSS FUNCTIONS MISSING");
    }
}

fn log_version(sl: &Sl) {
    let mut version = abi::FeatureVersion {
        base: abi::BaseStructure::new(abi::FEATURE_VERSION, 1),
        version_sl: abi::Version::default(),
        version_ngx: abi::Version::default(),
    };
    // SAFETY: a structure to fill.
    let code = unsafe { (sl.get_feature_version)(abi::FEATURE_DLSS, &mut version) };
    if code == 0 {
        tracing::info!(streamline = %version.version_sl, ngx = %version.version_ngx, "Streamline: DLSS Super Resolution loaded");
    } else {
        tracing::warn!(
            "Streamline: DLSS Super Resolution has no version: {} ({code})",
            abi::result_name(code)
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
/// this place of the title's list instead, or the title's own runs.
pub fn upscale(up: &Upscale) -> Taken {
    if DLSS_GIVEN_UP.load(Relaxed) {
        return Taken::No("the driver refused DLSS's upscalings (DLSS is off for the run)");
    }
    if PLAN.get().is_none() {
        return Taken::No("Streamline is not loaded");
    }
    if !active() {
        return Taken::No("DLSS is switched off in the settings menu");
    }
    if !DLSS_READY.load(Acquire) {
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
    EVALUATED.fetch_add(1, Relaxed);
    let all = EVALUATED_ALL.fetch_add(1, Relaxed) + 1;
    if all == 1 || recorded.changed {
        tracing::info!(
            render = ?camera.render,
            output = ?camera.output,
            mode = plan::sl_mode_name(recorded.mode),
            asked = plan.mode.name(),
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
        if plan.mode.sl_mode() != recorded.mode {
            tracing::info!(
                asked = plan.mode.name(),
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

/// The overlay's DLSS line (`crate::host::panel`) and whether it is a
/// warning: on, the asked and used mode and render to output size; off, why.
pub(crate) fn overlay_line() -> (String, bool) {
    if PLAN.get().is_some() && DLSS_READY.load(Acquire) && !DLSS_GIVEN_UP.load(Relaxed) && !active()
    {
        return ("DLSS PAUSED (F1 MENU): GAME FSR UPSCALES".to_owned(), false);
    }
    let shown = *SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    plan::overlay_text(
        PLAN.get().map(|p| p.mode),
        DLSS_READY.load(Acquire) && !DLSS_GIVEN_UP.load(Relaxed),
        shown,
        WHY_OFF.get().map(String::as_str),
    )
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
}
