//! Single-instance libretro host. Cores are trusted native code.

use crate::games::save::{self, SavePaths};
use libloading::Library;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::fs;
use std::marker::PhantomData;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_BUFFER: usize = 64 * 1024 * 1024;
const MAX_AUDIO_SAMPLES: usize = 1024 * 1024 / 2;
// Libretro callbacks have no user-data pointer, so one core owns this state
// until its library has been unloaded. Callbacks may arrive on core threads.
static IN_USE: AtomicBool = AtomicBool::new(false);
static CALLBACKS: Mutex<Option<Callbacks>> = Mutex::new(None);

/// Tracks one core's exclusive callback-state reservation.
struct Reservation;

impl Drop for Reservation {
    /// Releases the single-core callback reservation.
    fn drop(&mut self) {
        IN_USE.store(false, Ordering::Release);
    }
}

#[repr(C)]
#[derive(Default)]
/// Libretro system metadata returned to the host.
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
#[derive(Default)]
/// Libretro base and maximum geometry dimensions.
struct Geometry {
    base_width: u32,
    base_height: u32,
    max_width: u32,
    max_height: u32,
    aspect_ratio: f32,
}

#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
/// Frame rate and audio sample rate reported or updated by a core.
pub struct Timing {
    /// Frames produced per second.
    pub fps: f64,
    /// Interleaved audio sample rate in samples per second.
    pub sample_rate: f64,
}

#[repr(C)]
#[derive(Default)]
/// Combined geometry and timing system information.
struct AvInfo {
    geometry: Geometry,
    timing: Timing,
}

#[repr(C)]
/// Libretro game metadata passed to `retro_load_game`.
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
/// Libretro key/value variable used by core options.
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

#[derive(Debug)]
/// One captured video frame copied out of a libretro callback.
pub struct Frame {
    /// Pixel bytes copied from the core callback.
    pub pixels: Vec<u8>,
    /// Visible frame width in pixels.
    pub width: u32,
    /// Visible frame height in pixels.
    pub height: u32,
    /// Byte distance between the starts of consecutive rows.
    pub pitch: usize,
    /// Libretro pixel-format identifier used by the display decoder.
    pub format: u32,
}

#[derive(Debug)]
/// Per-frame video, audio, shutdown, and timing updates.
pub struct FrameResult {
    /// New video frame, if the core produced one.
    pub video: Option<Frame>,
    /// Interleaved stereo PCM samples from this frame.
    pub audio: Vec<i16>,
    /// Whether the core requested host shutdown.
    pub shutdown: bool,
    /// Updated core timing, if it changed.
    pub timing: Option<Timing>,
}

/// Shared callback state owned while a core library is loaded.
struct Callbacks {
    system: CString,
    saves: CString,
    options: HashMap<Vec<u8>, CString>,
    overrides: HashMap<Vec<u8>, CString>,
    defaults: HashMap<Vec<u8>, Vec<u8>>,
    variables_updated: bool,
    format: u32,
    video: Option<Frame>,
    audio: Vec<i16>,
    buttons: u16,
    shutdown: bool,
    timing: Option<Timing>,
    error: Option<String>,
}

/// Runs a callback against shared core state, or returns `fallback` on lock failure.
///
/// `fallback` is the value returned if the lock is poisoned; `f` receives the
/// mutable callback state while the mutex is held.
fn with_callbacks<T>(fallback: T, f: impl FnOnce(&mut Callbacks) -> T) -> T {
    match CALLBACKS.lock() {
        Ok(mut guard) => match guard.as_mut() {
            Some(state) => f(state),
            None => fallback,
        },
        Err(_) => {
            eprintln!("libretro callback state is poisoned");
            fallback
        }
    }
}

/// Handles libretro environment commands and records supported host capabilities.
///
/// `command` selects the requested environment operation, and `data` points to
/// its command-specific input or output structure.
unsafe extern "C" fn environment(command: u32, data: *mut c_void) -> bool {
    with_callbacks(false, |state| match command {
        7 => {
            state.shutdown = true;
            true
        }
        8 | 11 | 35 | 37 => true,
        _ if data.is_null() => false,
        1 => unsafe { *(data as *const u32) == 0 },
        2 => {
            unsafe { *(data as *mut bool) = false };
            true
        }
        17 => {
            unsafe { *(data as *mut bool) = std::mem::take(&mut state.variables_updated) };
            true
        }
        3 => {
            unsafe { *(data as *mut bool) = true };
            true
        }
        6 => {
            #[repr(C)]
            struct Message {
                msg: *const c_char,
                frames: u32,
            }
            let message = unsafe { &*(data as *const Message) };
            if message.msg.is_null() {
                return false;
            }
            eprintln!(
                "[core] {}",
                unsafe { CStr::from_ptr(message.msg) }.to_string_lossy()
            );
            true
        }
        9 | 30 | 31 => {
            let dir = if command == 31 {
                &state.saves
            } else {
                &state.system
            };
            unsafe { *(data as *mut *const c_char) = dir.as_ptr() };
            true
        }
        10 => {
            let format = unsafe { *(data as *const u32) };
            if format > 2 {
                return false;
            }
            state.format = format;
            true
        }
        15 => {
            let var = unsafe { &mut *(data as *mut Variable) };
            if var.key.is_null() {
                return false;
            }
            let key = unsafe { CStr::from_ptr(var.key) }.to_bytes();
            match state.options.get(key) {
                Some(value) => {
                    var.value = value.as_ptr();
                    true
                }
                None => {
                    var.value = std::ptr::null();
                    false
                }
            }
        }
        16 => {
            let mut var = data as *const Variable;
            loop {
                let item = unsafe { &*var };
                if item.key.is_null() {
                    break;
                }
                if !item.value.is_null() {
                    let key = unsafe { CStr::from_ptr(item.key) }.to_bytes().to_vec();
                    let value = unsafe { CStr::from_ptr(item.value) }.to_bytes();
                    if let Some(start) = value.windows(2).position(|w| w == b"; ") {
                        let choices = &value[start + 2..];
                        let first = choices.split(|b| *b == b'|').next().unwrap_or_default();
                        let selected = match state.overrides.get(&key) {
                            Some(value) => {
                                if !choices
                                    .split(|b| *b == b'|')
                                    .any(|choice| choice == value.as_bytes())
                                {
                                    state.error = Some(format!(
                                        "Core option {} does not support value {}",
                                        String::from_utf8_lossy(&key),
                                        value.to_string_lossy(),
                                    ));
                                    return false;
                                }
                                value.as_bytes()
                            }
                            None => first,
                        };
                        if let Ok(value) = CString::new(selected) {
                            if state.overrides.contains_key(&key) {
                                state.defaults.insert(key.clone(), first.to_vec());
                            }
                            state.options.insert(key, value);
                        }
                    }
                }
                var = unsafe { var.add(1) };
            }
            true
        }
        24 => {
            unsafe { *(data as *mut u64) = 1 << 1 };
            true
        }
        32 => {
            let timing = unsafe { (*(data as *const AvInfo)).timing };
            if !valid_timing(timing) {
                state.error = Some("invalid core timing".into());
                return false;
            }
            state.timing = Some(timing);
            true
        }
        39 | 52 => {
            unsafe { *(data as *mut u32) = 0 };
            true
        }
        _ => false,
    })
}

/// Copies a core video buffer into shared callback state.
///
/// `data` points to pixel bytes, `width` and `height` describe the frame, and
/// `pitch` is the byte stride between rows.
unsafe extern "C" fn video(data: *const c_void, width: u32, height: u32, pitch: usize) {
    if data.is_null() {
        return;
    }
    with_callbacks((), |state| {
        let bpp = if state.format == 1 { 4 } else { 2 };
        let valid = data as usize != usize::MAX
            && (width as usize)
                .checked_mul(bpp)
                .is_some_and(|row| row <= pitch)
            && width > 0
            && height > 0;
        let len = pitch.checked_mul(height as usize);
        if !valid || !len.is_some_and(|size| size <= MAX_BUFFER && size <= isize::MAX as usize) {
            state.error = Some("invalid libretro video dimensions or pitch".into());
            return;
        }
        // The core owns this buffer only for the duration of the callback.
        let pixels =
            unsafe { std::slice::from_raw_parts(data.cast::<u8>(), len.unwrap()) }.to_vec();
        state.video = Some(Frame {
            pixels,
            width,
            height,
            pitch,
            format: state.format,
        });
    });
}

/// Forwards one stereo sample pair to shared callback audio state.
///
/// `left` and `right` are the signed 16-bit samples for one audio frame.
unsafe extern "C" fn audio(left: i16, right: i16) {
    let samples = [left, right];
    unsafe { audio_batch(samples.as_ptr(), 1) };
}

/// Appends interleaved i16 stereo frames to shared callback audio state.
///
/// `data` points to `frames` pairs of samples. The return value is the number
/// of frames accepted by the host.
unsafe extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    with_callbacks(0, |state| {
        if frames == 0 {
            return 0;
        }
        let count = frames.checked_mul(2);
        if data.is_null() || count.is_none_or(|n| n > MAX_AUDIO_SAMPLES - state.audio.len()) {
            state.error = Some("invalid or excessive libretro audio buffer".into());
            return 0;
        }
        state
            .audio
            .extend_from_slice(unsafe { std::slice::from_raw_parts(data, count.unwrap()) });
        frames
    })
}

/// No-op libretro input poll callback.
unsafe extern "C" fn input_poll() {}

/// Returns the stored joypad bit for a standard libretro digital controller.
///
/// `port`, `device`, and `index` identify the queried controller input; `id`
/// is the libretro button number. Unsupported inputs return zero.
unsafe extern "C" fn input_state(port: u32, device: u32, index: u32, id: u32) -> i16 {
    with_callbacks(0, |state| {
        if port == 0 && device == 1 && index == 0 && id < 16 && state.buttons & (1 << id) != 0 {
            1
        } else {
            0
        }
    })
}

type SetEnvironment = unsafe extern "C" fn(unsafe extern "C" fn(u32, *mut c_void) -> bool);
type SetVideo = unsafe extern "C" fn(unsafe extern "C" fn(*const c_void, u32, u32, usize));
type SetAudio = unsafe extern "C" fn(unsafe extern "C" fn(i16, i16));
type SetAudioBatch = unsafe extern "C" fn(unsafe extern "C" fn(*const i16, usize) -> usize);
type SetInputPoll = unsafe extern "C" fn(unsafe extern "C" fn());
type SetInputState = unsafe extern "C" fn(unsafe extern "C" fn(u32, u32, u32, u32) -> i16);

/// Dynamically loaded libretro entry points used by `Core`.
struct Functions {
    set_environment: SetEnvironment,
    set_video: SetVideo,
    set_audio: SetAudio,
    set_audio_batch: SetAudioBatch,
    set_input_poll: SetInputPoll,
    set_input_state: SetInputState,
    init: unsafe extern "C" fn(),
    deinit: unsafe extern "C" fn(),
    system_info: unsafe extern "C" fn(*mut SystemInfo),
    av_info: unsafe extern "C" fn(*mut AvInfo),
    load_game: unsafe extern "C" fn(*const GameInfo) -> bool,
    unload_game: unsafe extern "C" fn(),
    run: unsafe extern "C" fn(),
    serialize_size: unsafe extern "C" fn() -> usize,
    serialize: unsafe extern "C" fn(*mut c_void, usize) -> bool,
    unserialize: unsafe extern "C" fn(*const c_void, usize) -> bool,
    memory_data: unsafe extern "C" fn(u32) -> *mut c_void,
    memory_size: unsafe extern "C" fn(u32) -> usize,
}

/// Dynamically loaded libretro core with save and callback state.
pub struct Core {
    functions: Functions,
    _library: Library,
    _content: Vec<u8>,
    _rom: CString,
    initialized: bool,
    loaded: bool,
    /// Current core frame rate.
    pub fps: f64,
    /// Current core audio sample rate.
    pub sample_rate: f64,
    _not_send: PhantomData<Rc<()>>,
    _reservation: Reservation,
}

/// Canonicalizes `path` and converts it to a NUL-free C string.
fn absolute_cstring(path: &Path) -> Result<CString, String> {
    let path = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    CString::new(path.as_os_str().as_bytes()).map_err(|_| "path contains a NUL byte".into())
}

impl Core {
    /// Loads and initializes one libretro core for a ROM and host directories.
    ///
    /// Requires an existing regular ROM and existing system/save directories.
    /// Returns an error for invalid libraries, metadata, or callback setup.
    /// `core` is the shared-library path, `rom` is the game image, `system` is
    /// the BIOS/configuration directory, and `saves` is the save directory.
    /// `options` overrides registered core defaults before initialization;
    /// unsupported keys or values fail explicitly.
    pub fn load(
        core: &Path,
        rom: &Path,
        system: &Path,
        saves: &Path,
        options: &[(String, String)],
    ) -> Result<Self, String> {
        if !rom.is_file() {
            return Err(format!("ROM is not a regular file: {}", rom.display()));
        }
        if !system.is_dir() || !saves.is_dir() {
            return Err("system and save directories must already exist".into());
        }
        let rom_path = absolute_cstring(rom)?;
        let state = Callbacks {
            system: absolute_cstring(system)?,
            saves: absolute_cstring(saves)?,
            options: HashMap::new(),
            overrides: options
                .iter()
                .map(|(key, value)| {
                    CString::new(value.as_str())
                        .map(|value| (key.as_bytes().to_vec(), value))
                        .map_err(|_| format!("Invalid core option value for {key}"))
                })
                .collect::<Result<_, _>>()?,
            defaults: HashMap::new(),
            variables_updated: false,
            format: 0,
            video: None,
            audio: Vec::new(),
            buttons: 0,
            shutdown: false,
            timing: None,
            error: None,
        };
        if IN_USE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("only one libretro core can be active".into());
        }
        let reservation = Reservation;
        // Loading a native library executes trusted code; all symbols are checked before use.
        let library =
            unsafe { Library::new(core) }.map_err(|e| format!("cannot load core: {e}"))?;
        macro_rules! symbol {
            ($name:literal, $ty:ty) => {{
                unsafe {
                    library
                        .get::<$ty>(concat!($name, "\0").as_bytes())
                        .map(|value| *value)
                }
                .map_err(|e| format!("missing core symbol {}: {e}", $name))?
            }};
        }
        let api = symbol!("retro_api_version", unsafe extern "C" fn() -> u32);
        let functions = Functions {
            set_environment: symbol!("retro_set_environment", SetEnvironment),
            set_video: symbol!("retro_set_video_refresh", SetVideo),
            set_audio: symbol!("retro_set_audio_sample", SetAudio),
            set_audio_batch: symbol!("retro_set_audio_sample_batch", SetAudioBatch),
            set_input_poll: symbol!("retro_set_input_poll", SetInputPoll),
            set_input_state: symbol!("retro_set_input_state", SetInputState),
            init: symbol!("retro_init", unsafe extern "C" fn()),
            deinit: symbol!("retro_deinit", unsafe extern "C" fn()),
            system_info: symbol!(
                "retro_get_system_info",
                unsafe extern "C" fn(*mut SystemInfo)
            ),
            av_info: symbol!(
                "retro_get_system_av_info",
                unsafe extern "C" fn(*mut AvInfo)
            ),
            load_game: symbol!(
                "retro_load_game",
                unsafe extern "C" fn(*const GameInfo) -> bool
            ),
            unload_game: symbol!("retro_unload_game", unsafe extern "C" fn()),
            run: symbol!("retro_run", unsafe extern "C" fn()),
            serialize_size: symbol!("retro_serialize_size", unsafe extern "C" fn() -> usize),
            serialize: symbol!(
                "retro_serialize",
                unsafe extern "C" fn(*mut c_void, usize) -> bool
            ),
            unserialize: symbol!(
                "retro_unserialize",
                unsafe extern "C" fn(*const c_void, usize) -> bool
            ),
            memory_data: symbol!(
                "retro_get_memory_data",
                unsafe extern "C" fn(u32) -> *mut c_void
            ),
            memory_size: symbol!("retro_get_memory_size", unsafe extern "C" fn(u32) -> usize),
        };
        if unsafe { api() } != 1 {
            return Err("unsupported libretro API version".into());
        }
        *CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")? = Some(state);
        let mut host = Self {
            functions,
            _library: library,
            _content: Vec::new(),
            _rom: rom_path,
            initialized: false,
            loaded: false,
            fps: 0.0,
            sample_rate: 0.0,
            _not_send: PhantomData,
            _reservation: reservation,
        };
        unsafe {
            (host.functions.set_environment)(environment);
            (host.functions.set_video)(video);
            (host.functions.set_audio)(audio);
            (host.functions.set_audio_batch)(audio_batch);
            (host.functions.set_input_poll)(input_poll);
            (host.functions.set_input_state)(input_state);
            (host.functions.init)();
        }
        host.initialized = true;
        host.check_error()?;
        let mut info = SystemInfo::default();
        unsafe { (host.functions.system_info)(&mut info) };
        if !info.need_fullpath {
            host._content =
                fs::read(rom).map_err(|e| format!("cannot read {}: {e}", rom.display()))?;
        }
        let game = GameInfo {
            path: host._rom.as_ptr(),
            data: if host._content.is_empty() {
                std::ptr::null()
            } else {
                host._content.as_ptr().cast()
            },
            size: host._content.len(),
            meta: std::ptr::null(),
        };
        if !unsafe { (host.functions.load_game)(&game) } {
            host.check_error()?;
            return Err(format!("core rejected game: {}", rom.display()));
        }
        host.loaded = true;
        host.check_error()?;
        {
            let callbacks = CALLBACKS
                .lock()
                .map_err(|_| "libretro callback state is poisoned")?;
            let state = callbacks.as_ref().ok_or("libretro callbacks unavailable")?;
            for key in state.overrides.keys() {
                if !state.options.contains_key(key) {
                    return Err(format!(
                        "Core does not support option {}",
                        String::from_utf8_lossy(key),
                    ));
                }
            }
        }
        let mut av = AvInfo::default();
        unsafe { (host.functions.av_info)(&mut av) };
        host.check_error()?;
        if !valid_timing(av.timing) {
            return Err("invalid core timing".into());
        }
        CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")?
            .as_mut()
            .ok_or("libretro callbacks unavailable")?
            .timing = None;
        host.fps = av.timing.fps;
        host.sample_rate = av.timing.sample_rate;
        Ok(host)
    }

    /// Restores the overrides named in `keys` to their registered defaults.
    ///
    /// Other overrides stay active. The core receives a variable-update
    /// notification on its next frame.
    pub fn restore_options(&mut self, keys: &[&str]) -> Result<(), String> {
        let mut guard = CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")?;
        let state = guard.as_mut().ok_or("libretro callbacks unavailable")?;
        for key in keys {
            let key = key.as_bytes();
            state.overrides.remove(key);
            let Some(value) = state.defaults.remove(key) else {
                continue;
            };
            let value = CString::new(value).map_err(|_| "Invalid core option default")?;
            if state.options.get(key) != Some(&value) {
                state.options.insert(key.to_vec(), value);
                state.variables_updated = true;
            }
        }
        Ok(())
    }

    /// Returns the first pending libretro callback error, if any.
    fn check_error(&self) -> Result<(), String> {
        let guard = CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")?;
        match guard.as_ref().and_then(|state| state.error.as_ref()) {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    /// Executes one core frame and transfers captured video and interleaved stereo audio.
    ///
    /// `buttons` is a libretro joypad bit mask for player one.
    pub fn run_frame(&mut self, buttons: u16) -> Result<FrameResult, String> {
        self.check_error()?;
        {
            let mut guard = CALLBACKS
                .lock()
                .map_err(|_| "libretro callback state is poisoned")?;
            let state = guard.as_mut().ok_or("libretro callbacks unavailable")?;
            if state.shutdown {
                return Err("core requested shutdown".into());
            }
            state.buttons = buttons;
        }
        unsafe { (self.functions.run)() };
        self.check_error()?;
        let mut guard = CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")?;
        let state = guard.as_mut().ok_or("libretro callbacks unavailable")?;
        Ok(FrameResult {
            video: state.video.take(),
            audio: std::mem::take(&mut state.audio),
            shutdown: state.shutdown,
            timing: state.timing.take(),
        })
    }

    /// Restores SRAM and optionally serialized state from validated save files.
    ///
    /// Missing save files leave the corresponding core state unchanged.
    /// `paths` identifies the save files and `restore_state` selects whether to
    /// resume a savestate in addition to loading the game's SRAM.
    pub fn restore(&mut self, paths: &SavePaths, restore_state: bool) -> Result<(), String> {
        let sram_size = unsafe { (self.functions.memory_size)(0) };
        let sram = save::read_optional(&paths.sram, sram_size)?;
        let state = if restore_state {
            let state_size = unsafe { (self.functions.serialize_size)() };
            save::read_optional(&paths.state, state_size)?
        } else {
            None
        };
        if let Some(data) = sram {
            let memory = unsafe { (self.functions.memory_data)(0) };
            if memory.is_null() || data.len() > isize::MAX as usize {
                return Err(format!("invalid save RAM: {}", paths.sram.display()));
            }
            unsafe {
                std::ptr::copy_nonoverlapping(data.as_ptr(), memory.cast::<u8>(), data.len())
            };
        }
        if let Some(data) = state
            && !unsafe { (self.functions.unserialize)(data.as_ptr().cast(), data.len()) }
        {
            return Err(format!("cannot restore state: {}", paths.state.display()));
        }
        self.check_error()
    }

    /// Persists core SRAM and serialized state atomically.
    ///
    /// Save components are omitted when the core reports a zero-size buffer.
    /// `paths` identifies the destination SRAM and serialized-state files.
    pub fn persist(&mut self, paths: &SavePaths) -> Result<(), String> {
        self.check_error()?;
        let sram_size = unsafe { (self.functions.memory_size)(0) };
        let sram = if sram_size > 0 {
            let memory = unsafe { (self.functions.memory_data)(0) };
            if memory.is_null() || sram_size > isize::MAX as usize {
                return Err("core returned invalid save RAM".into());
            }
            Some(unsafe { std::slice::from_raw_parts(memory.cast::<u8>(), sram_size) }.to_vec())
        } else {
            None
        };
        let state_size = unsafe { (self.functions.serialize_size)() };
        let state = if state_size > 0 {
            let mut state = Vec::new();
            state
                .try_reserve_exact(state_size)
                .map_err(|e| format!("cannot allocate save state: {e}"))?;
            state.resize(state_size, 0);
            if !unsafe { (self.functions.serialize)(state.as_mut_ptr().cast(), state.len()) } {
                return Err("core failed to serialize state".into());
            }
            Some(state)
        } else {
            None
        };
        self.check_error()?;
        if let Some(sram) = sram {
            save::write_atomic(&paths.sram, &sram)?;
        }
        if let Some(state) = state {
            save::write_atomic(&paths.state, &state)?;
        }
        Ok(())
    }
}

/// Checks that libretro timing values are finite and within host-supported bounds.
///
/// `timing` is the frame-rate and sample-rate pair reported by the core.
fn valid_timing(timing: Timing) -> bool {
    timing.fps.is_finite()
        && timing.fps > 0.0
        && timing.fps <= 1000.0
        && timing.sample_rate.is_finite()
        && (1000.0..=384_000.0).contains(&timing.sample_rate)
}

impl Drop for Core {
    /// Unloads the game and deinitializes the core, then clears shared callbacks.
    fn drop(&mut self) {
        unsafe {
            if self.loaded {
                (self.functions.unload_game)();
            }
            if self.initialized {
                (self.functions.deinit)();
            }
        }
        match CALLBACKS.lock() {
            Ok(mut guard) => *guard = None,
            Err(_) => eprintln!("libretro callback state is poisoned during cleanup"),
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
/// Exercises core loading, callbacks, frames, and save restoration on Linux.
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// Temporary test directory removed when the fixture is dropped.
    struct Fixture(PathBuf);

    impl Drop for Fixture {
        /// Removes the temporary core-test directory.
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test fixture {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn mock_core_lifecycle_and_callbacks() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let base = root.join("build/rust-libretro-tests");
        fs::create_dir_all(&base).unwrap();
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = base.join(format!("{}-{unique}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let fixture = Fixture(dir);
        let core = fixture.0.join("mock.so");
        let result = Command::new("rustc")
            .arg("--edition=2021")
            .arg("--crate-type=cdylib")
            .arg(root.join("src/test_support/mock_core.rs"))
            .arg("-o")
            .arg(&core)
            .output()
            .expect("cannot start Rust compiler for mock core");
        assert!(
            result.status.success(),
            "mock core compilation failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let rom = fixture.0.join("mock.rom");
        fs::write(&rom, b"rom").unwrap();

        assert!(
            Core::load(
                &fixture.0.join("missing.so"),
                &rom,
                &fixture.0,
                &fixture.0,
                &[]
            )
            .is_err()
        );
        assert!(Core::load(&core, &fixture.0, &fixture.0, &fixture.0, &[]).is_err());
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            assert!(Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).is_err());
            assert_eq!(host.fps, 60.0);
            assert_eq!(host.sample_rate, 44100.0);
            let result = host.run_frame(1).unwrap();
            let frame = result.video.unwrap();
            assert_eq!(
                (frame.width, frame.height, frame.pitch, frame.format),
                (1, 1, 4, 1)
            );
            assert_eq!(frame.pixels, 0x00ff_ffffu32.to_ne_bytes());
            assert_eq!(result.audio, [10, 20, 30, 40, 50, 60, 1, 2]);
            assert!(result.shutdown);
            assert!(host.run_frame(0).is_err());
        }
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            assert!(host.run_frame(0).unwrap().shutdown);
        }
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            unsafe { video(usize::MAX as *const c_void, 1, 1, 4) };
            assert!(host.run_frame(0).unwrap_err().contains("video"));
        }
        let paths = SavePaths::new(&rom, &fixture.0, &fixture.0, true).unwrap();
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            host.restore(&paths, true).unwrap();
            host.run_frame(0).unwrap();
            host.persist(&paths).unwrap();
        }
        assert_eq!(fs::read(&paths.state).unwrap(), 1_u32.to_ne_bytes());
        assert_eq!(fs::read(&paths.sram).unwrap(), [1, 0, 0, 0]);
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            host.restore(&paths, true).unwrap();
            let output = host.run_frame(0).unwrap();
            assert_eq!(&output.audio[output.audio.len() - 2..], &[2, 2]);
            host.persist(&paths).unwrap();
        }
        assert_eq!(fs::read(&paths.state).unwrap(), 2_u32.to_ne_bytes());
        assert_eq!(fs::read(&paths.sram).unwrap(), [2, 0, 0, 0]);
        fs::write(&paths.state, [42]).unwrap();
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            assert!(host.restore(&paths, true).is_err());
        }
        assert_eq!(fs::read(&paths.state).unwrap(), [42]);
        assert_eq!(fs::read(&paths.sram).unwrap(), [2, 0, 0, 0]);
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0, &[]).unwrap();
            host.restore(&paths, false).unwrap();
            let output = host.run_frame(0).unwrap();
            assert_eq!(&output.audio[output.audio.len() - 2..], &[1, 3]);
        }
        let failed_target = fixture.0.join("cannot-replace.state");
        fs::create_dir(&failed_target).unwrap();
        assert!(save::write_atomic(&failed_target, &[1, 2, 3]).is_err());
        assert!(failed_target.is_dir());
        assert!(!fs::read_dir(&fixture.0).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("cannot-replace.state.tmp.")
        }));
        let enhanced_option = "pcsx_rearmed_neon_enhancement_enable";
        {
            let mut host = Core::load(
                &core,
                &rom,
                &fixture.0,
                &fixture.0,
                &[(enhanced_option.into(), "enabled".into())],
            )
            .unwrap();
            let frame = host.run_frame(0).unwrap().video.unwrap();
            assert_eq!((frame.width, frame.height, frame.pitch), (2, 2, 8));
            assert_eq!(frame.pixels.len(), 16);
            host.restore_options(&[enhanced_option]).unwrap();
            let frame = host.run_frame(0).unwrap().video.unwrap();
            assert_eq!((frame.width, frame.height, frame.pitch), (1, 1, 4));
            host.restore_options(&[enhanced_option]).unwrap();
            let mut updated = true;
            assert!(unsafe { environment(17, (&mut updated as *mut bool).cast()) });
            assert!(!updated);
        }
        for (key, value, error) in [
            (enhanced_option, "4x", "does not support value"),
            ("unsupported_option", "enabled", "does not support option"),
        ] {
            let result = Core::load(
                &core,
                &rom,
                &fixture.0,
                &fixture.0,
                &[(key.into(), value.into())],
            );
            assert!(result.err().unwrap().contains(error));
        }
        let previous_env =
            ["SDL_AUDIODRIVER", "MOCK_KEEP_RUNNING"].map(|name| (name, std::env::var_os(name)));
        // SAFETY: only this test reads or writes these variables, and it sets them
        // before starting the game thread that uses them.
        unsafe {
            std::env::set_var("SDL_AUDIODRIVER", "dummy");
            std::env::set_var("MOCK_KEEP_RUNNING", "1");
        }
        {
            use crate::emulation::game::{Game, Paths, Status};
            use crate::web_cast::Capture;
            use std::sync::Arc;
            use std::time::{Duration, Instant};

            let capture = Arc::new(Capture::default());
            capture.active.store(true, Ordering::Release);
            let game = Game::start(Paths {
                core: core.clone(),
                rom: rom.clone(),
                roms: fixture.0.clone(),
                system: fixture.0.clone(),
                saves: fixture.0.clone(),
                save_name_is_unique: true,
                input: Default::default(),
                display: Default::default(),
                resume: false,
                capture: Some(capture.clone()),
                core_options: Vec::new(),
                remote_options: vec![(enhanced_option.into(), "enabled".into())],
                show_fps: false,
            })
            .unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                if let Some(video) = capture.video.pop() {
                    assert_eq!((video.frame.width, video.frame.height), (2, 2));
                    break;
                }
                if let Some(Status::Error(error)) = game.take_update().unwrap().status {
                    panic!("Game startup failed: {error}");
                }
                assert!(Instant::now() < deadline, "Enhanced capture never started");
                std::thread::sleep(Duration::from_millis(5));
            }
            capture.stop();
            let deadline = Instant::now() + Duration::from_secs(3);
            loop {
                let native = with_callbacks(false, |state| {
                    !state.variables_updated
                        && state
                            .options
                            .get(enhanced_option.as_bytes())
                            .is_some_and(|value| value.as_bytes() == b"disabled")
                });
                let update = game.take_update().unwrap();
                if let Some(Status::Error(error)) = update.status {
                    panic!("Game fallback failed: {error}");
                }
                if native && update.frame.is_some() {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "Local fallback kept enhanced rendering"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            game.request_stop();
        }
        for (name, value) in previous_env {
            // SAFETY: the game thread has stopped; no other code uses these variables.
            match value {
                Some(value) => unsafe { std::env::set_var(name, value) },
                None => unsafe { std::env::remove_var(name) },
            }
        }
    }
}
