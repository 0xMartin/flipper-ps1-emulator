//! Experimental, single-instance libretro host. Cores are trusted native code.

use libloading::Library;
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::fs;
use std::marker::PhantomData;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const MAX_BUFFER: usize = 64 * 1024 * 1024;
const MAX_AUDIO_SAMPLES: usize = 1024 * 1024 / 2;
// Libretro callbacks have no user-data pointer, so one core owns this state
// until its library has been unloaded. Callbacks may arrive on core threads.
static IN_USE: AtomicBool = AtomicBool::new(false);
static CALLBACKS: Mutex<Option<Callbacks>> = Mutex::new(None);

struct Reservation;

impl Drop for Reservation {
    fn drop(&mut self) {
        IN_USE.store(false, Ordering::Release);
    }
}

#[repr(C)]
#[derive(Default)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
#[derive(Default)]
struct Geometry {
    base_width: u32,
    base_height: u32,
    max_width: u32,
    max_height: u32,
    aspect_ratio: f32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Timing {
    fps: f64,
    sample_rate: f64,
}

#[repr(C)]
#[derive(Default)]
struct AvInfo {
    geometry: Geometry,
    timing: Timing,
}

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

#[derive(Debug)]
pub struct Frame {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub pitch: usize,
    pub format: u32,
}

#[derive(Debug)]
pub struct FrameResult {
    pub video: Option<Frame>,
    pub audio: Vec<i16>,
    pub shutdown: bool,
}

struct Callbacks {
    system: CString,
    saves: CString,
    options: HashMap<Vec<u8>, CString>,
    format: u32,
    video: Option<Frame>,
    audio: Vec<i16>,
    buttons: u16,
    shutdown: bool,
    error: Option<String>,
}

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

unsafe extern "C" fn environment(command: u32, data: *mut c_void) -> bool {
    with_callbacks(false, |state| match command {
        7 => {
            state.shutdown = true;
            true
        }
        8 | 11 | 35 | 37 => true,
        _ if data.is_null() => false,
        1 => unsafe { *(data as *const u32) == 0 },
        2 | 17 => {
            unsafe { *(data as *mut bool) = false };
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
                        if let Ok(value) = CString::new(first) {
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
        39 | 52 => {
            unsafe { *(data as *mut u32) = 0 };
            true
        }
        _ => false,
    })
}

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

unsafe extern "C" fn audio(left: i16, right: i16) {
    let samples = [left, right];
    unsafe { audio_batch(samples.as_ptr(), 1) };
}

unsafe extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    with_callbacks(0, |state| {
        if frames == 0 {
            return 0;
        }
        let count = frames.checked_mul(2);
        if data.is_null() || !count.is_some_and(|n| n <= MAX_AUDIO_SAMPLES - state.audio.len()) {
            state.error = Some("invalid or excessive libretro audio buffer".into());
            return 0;
        }
        state
            .audio
            .extend_from_slice(unsafe { std::slice::from_raw_parts(data, count.unwrap()) });
        frames
    })
}

unsafe extern "C" fn input_poll() {}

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
}

pub struct Core {
    functions: Functions,
    _library: Library,
    _content: Vec<u8>,
    _rom: CString,
    initialized: bool,
    loaded: bool,
    pub fps: f64,
    pub sample_rate: f64,
    _not_send: PhantomData<Rc<()>>,
    _reservation: Reservation,
}

fn absolute_cstring(path: &Path) -> Result<CString, String> {
    let path = fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    CString::new(path.as_os_str().as_bytes()).map_err(|_| "path contains a NUL byte".into())
}

impl Core {
    pub fn load(core: &Path, rom: &Path, system: &Path, saves: &Path) -> Result<Self, String> {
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
            format: 0,
            video: None,
            audio: Vec::new(),
            buttons: 0,
            shutdown: false,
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
        let mut av = AvInfo::default();
        unsafe { (host.functions.av_info)(&mut av) };
        host.check_error()?;
        if !av.timing.fps.is_finite()
            || av.timing.fps <= 0.0
            || av.timing.fps > 1000.0
            || !av.timing.sample_rate.is_finite()
            || av.timing.sample_rate <= 0.0
        {
            return Err("invalid core timing".into());
        }
        host.fps = av.timing.fps;
        host.sample_rate = av.timing.sample_rate;
        Ok(host)
    }

    fn check_error(&self) -> Result<(), String> {
        let guard = CALLBACKS
            .lock()
            .map_err(|_| "libretro callback state is poisoned")?;
        match guard.as_ref().and_then(|state| state.error.as_ref()) {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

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
        })
    }
}

impl Drop for Core {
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
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct Fixture(PathBuf);

    impl Drop for Fixture {
        fn drop(&mut self) {
            if let Err(error) = fs::remove_dir_all(&self.0) {
                eprintln!("cannot remove test fixture {}: {error}", self.0.display());
            }
        }
    }

    #[test]
    fn mock_core_lifecycle_and_callbacks() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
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
        let result = Command::new("c++")
            .arg("-shared")
            .arg("-fPIC")
            .arg("-std=c++20")
            .arg("-I")
            .arg(root.join("src"))
            .arg(root.join("tests/mock_libretro.cpp"))
            .arg("-o")
            .arg(&core)
            .output()
            .expect("cannot start C++ compiler for mock core");
        assert!(
            result.status.success(),
            "mock core compilation failed: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        let rom = root.join("tests/mock.rom");

        assert!(Core::load(&fixture.0.join("missing.so"), &rom, &fixture.0, &fixture.0).is_err());
        assert!(Core::load(&core, &fixture.0, &fixture.0, &fixture.0).is_err());
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0).unwrap();
            assert!(Core::load(&core, &rom, &fixture.0, &fixture.0).is_err());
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
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0).unwrap();
            assert!(host.run_frame(0).unwrap().shutdown);
        }
        {
            let mut host = Core::load(&core, &rom, &fixture.0, &fixture.0).unwrap();
            unsafe { video(usize::MAX as *const c_void, 1, 1, 4) };
            assert!(host.run_frame(0).unwrap_err().contains("video"));
        }
    }
}
