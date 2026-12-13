//! Minimal libretro cdylib used to test the native core host.

use std::ffi::{c_char, c_void, CStr};
use std::ptr;

#[repr(C)]
/// Libretro system metadata returned by the mock.
pub struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}
#[repr(C)]
/// Libretro geometry dimensions returned by the mock.
pub struct Geometry {
    base_width: u32,
    base_height: u32,
    max_width: u32,
    max_height: u32,
    aspect_ratio: f32,
}
#[repr(C)]
/// Libretro frame and audio timing values returned by the mock.
pub struct Timing {
    fps: f64,
    sample_rate: f64,
}
#[repr(C)]
/// Combined geometry and timing information returned by the mock.
pub struct AvInfo {
    geometry: Geometry,
    timing: Timing,
}
#[repr(C)]
/// Libretro game-load data supplied to the mock core.
pub struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}
#[repr(C)]
/// C-compatible libretro core variable description.
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

type Environment = unsafe extern "C" fn(u32, *mut c_void) -> bool;
type Video = unsafe extern "C" fn(*const c_void, u32, u32, usize);
type Audio = unsafe extern "C" fn(i16, i16);
type AudioBatch = unsafe extern "C" fn(*const i16, usize) -> usize;
type InputPoll = unsafe extern "C" fn();
type InputState = unsafe extern "C" fn(u32, u32, u32, u32) -> i16;
static mut ENV: Option<Environment> = None;
static mut VIDEO: Option<Video> = None;
static mut AUDIO: Option<Audio> = None;
static mut BATCH: Option<AudioBatch> = None;
static mut POLL: Option<InputPoll> = None;
static mut INPUT: Option<InputState> = None;
static mut RUN_COUNT: u32 = 0;
static mut SRAM: [u8; 4] = [0; 4];
static mut ENHANCED: bool = false;
static mut AUTO_SHUTDOWN_AT: u32 = 1;

/// Reads the active resolution option from the frontend.
unsafe fn enhanced_resolution() -> bool {
    let mut resolution = Variable {
        key: c"pcsx_rearmed_neon_enhancement_enable".as_ptr(),
        value: ptr::null(),
    };
    ENV.unwrap()(15, (&mut resolution as *mut Variable).cast())
        && !resolution.value.is_null()
        && CStr::from_ptr(resolution.value).to_bytes() == b"enabled"
}

#[no_mangle]
/// Reports the libretro API major version implemented by this mock.
pub extern "C" fn retro_api_version() -> u32 {
    1
}
#[no_mangle]
/// Stores the libretro environment callback.
///
/// `cb` is invoked by the mock when it queries frontend capabilities.
pub unsafe extern "C" fn retro_set_environment(cb: Environment) {
    ENV = Some(cb);
}
#[no_mangle]
/// Stores the libretro video callback.
///
/// `cb` receives video frames produced by the mock.
pub unsafe extern "C" fn retro_set_video_refresh(cb: Video) {
    VIDEO = Some(cb);
}
#[no_mangle]
/// Stores the libretro stereo sample callback.
///
/// `cb` receives individual audio samples from the mock.
pub unsafe extern "C" fn retro_set_audio_sample(cb: Audio) {
    AUDIO = Some(cb);
}
#[no_mangle]
/// Stores the libretro audio batch callback.
///
/// `cb` receives interleaved audio samples from the mock.
pub unsafe extern "C" fn retro_set_audio_sample_batch(cb: AudioBatch) {
    BATCH = Some(cb);
}
#[no_mangle]
/// Stores the libretro input polling callback.
///
/// `cb` lets the mock request an input-state refresh.
pub unsafe extern "C" fn retro_set_input_poll(cb: InputPoll) {
    POLL = Some(cb);
}
#[no_mangle]
/// Stores the libretro input-state callback.
///
/// `cb` provides the current state of a requested controller input.
pub unsafe extern "C" fn retro_set_input_state(cb: InputState) {
    INPUT = Some(cb);
}
#[no_mangle]
/// Initializes mock counters and reports a test core option.
pub unsafe extern "C" fn retro_init() {
    RUN_COUNT = 0;
    SRAM = [0; 4];
    let vars = [
        Variable {
            key: c"test_option".as_ptr(),
            value: c"Test; enabled|disabled".as_ptr(),
        },
        Variable {
            key: c"pcsx_rearmed_neon_enhancement_enable".as_ptr(),
            value: c"Resolution; disabled|enabled".as_ptr(),
        },
        Variable {
            key: ptr::null(),
            value: ptr::null(),
        },
    ];
    ENV.unwrap()(16, vars.as_ptr().cast_mut().cast());
    ENHANCED = enhanced_resolution();
    AUTO_SHUTDOWN_AT = if ENHANCED { 2 } else { 1 };
    AUDIO.unwrap()(10, 20);
}
#[no_mangle]
/// Deinitializes the mock core.
pub extern "C" fn retro_deinit() {}
#[no_mangle]
/// Writes mock system metadata to `info`.
///
/// `info` is the output structure supplied by the libretro host.
pub unsafe extern "C" fn retro_get_system_info(info: *mut SystemInfo) {
    *info = SystemInfo {
        name: c"Mock".as_ptr(),
        version: c"1".as_ptr(),
        extensions: c"bin".as_ptr(),
        need_fullpath: false,
        block_extract: false,
    };
}
#[no_mangle]
/// Writes mock geometry and timing information to `info`.
///
/// `info` is the output structure supplied by the libretro host.
pub unsafe extern "C" fn retro_get_system_av_info(info: *mut AvInfo) {
    *info = AvInfo {
        geometry: Geometry {
            base_width: 1,
            base_height: 1,
            max_width: 1,
            max_height: 1,
            aspect_ratio: 1.0,
        },
        timing: Timing {
            fps: 60.0,
            sample_rate: 44100.0,
        },
    };
}
#[no_mangle]
/// Validates the loaded ROM and exercises supported libretro environment commands.
///
/// `game` contains the ROM path and in-memory content supplied by the host.
pub unsafe extern "C" fn retro_load_game(game: *const GameInfo) -> bool {
    let env = ENV.unwrap();
    let mut format: u32 = 1;
    let mut var = Variable {
        key: c"test_option".as_ptr(),
        value: ptr::null(),
    };
    let mut can_dupe = false;
    let mut system: *const c_char = ptr::null();
    let mut saves: *const c_char = ptr::null();
    let samples = [30i16, 40, 50, 60];
    BATCH.unwrap()(samples.as_ptr(), 2) == 2
        && !game.is_null()
        && !(*game).path.is_null()
        && (*game).size >= 3
        && !(*game).data.is_null()
        && std::slice::from_raw_parts((*game).data.cast::<u8>(), 3) == b"rom"
        && env(3, (&mut can_dupe as *mut bool).cast())
        && can_dupe
        && env(9, (&mut system as *mut *const c_char).cast())
        && !system.is_null()
        && *system != 0
        && env(31, (&mut saves as *mut *const c_char).cast())
        && !saves.is_null()
        && *saves != 0
        && !env(999999, ptr::null_mut())
        && env(10, (&mut format as *mut u32).cast())
        && env(15, (&mut var as *mut Variable).cast())
        && !var.value.is_null()
        && CStr::from_ptr(var.value).to_bytes() == b"enabled"
}
#[no_mangle]
/// Unloads the mock game.
pub extern "C" fn retro_unload_game() {}
#[no_mangle]
/// Polls input and publishes one mock video frame and audio batch.
pub unsafe extern "C" fn retro_run() {
    let mut updated = false;
    if ENV.unwrap()(17, (&mut updated as *mut bool).cast()) && updated {
        ENHANCED = enhanced_resolution();
    }
    POLL.unwrap()();
    let input = INPUT.unwrap()(0, 1, 0, 0);
    let foreign = INPUT.unwrap()(1, 1, 0, 0);
    RUN_COUNT += 1;
    SRAM[0] += 1;
    VIDEO.unwrap()(ptr::null(), 1, 1, 4);
    let pixel: u32 = if std::env::var_os("MOCK_INPUT_VIDEO").is_some() && input == 0 {
        0
    } else {
        0xffffff
    };
    let pixels = [pixel; 4];
    let width = if ENHANCED { 2 } else { 1 };
    VIDEO.unwrap()(pixels.as_ptr().cast(), width, width, width as usize * 4);
    let samples = [RUN_COUNT as i16, SRAM[0] as i16 + input + foreign];
    BATCH.unwrap()(samples.as_ptr(), 1);
    if std::env::var_os("MOCK_KEEP_RUNNING").is_none() && RUN_COUNT >= AUTO_SHUTDOWN_AT {
        ENV.unwrap()(7, ptr::null_mut());
    }
}
#[no_mangle]
/// Reports the fixed serialized-state size used by the mock.
pub extern "C" fn retro_serialize_size() -> usize {
    4
}
#[no_mangle]
/// Copies the mock run count into a four-byte serialized-state buffer.
///
/// `data` is the destination buffer, and `size` must equal four bytes.
pub unsafe extern "C" fn retro_serialize(data: *mut c_void, size: usize) -> bool {
    if size != 4 {
        return false;
    }
    ptr::copy_nonoverlapping(ptr::addr_of!(RUN_COUNT).cast::<u8>(), data.cast(), 4);
    true
}
#[no_mangle]
/// Restores the mock run count from a four-byte serialized-state buffer.
///
/// `data` is the serialized input, and `size` must equal four bytes.
pub unsafe extern "C" fn retro_unserialize(data: *const c_void, size: usize) -> bool {
    if size != 4 {
        return false;
    }
    ptr::copy_nonoverlapping(data.cast::<u8>(), ptr::addr_of_mut!(RUN_COUNT).cast(), 4);
    true
}
#[no_mangle]
/// Returns a pointer to mock SRAM for supported memory IDs.
///
/// `id` is the libretro memory region identifier; only save RAM (zero) exists.
pub extern "C" fn retro_get_memory_data(id: u32) -> *mut c_void {
    if id == 0 {
        ptr::addr_of_mut!(SRAM).cast()
    } else {
        ptr::null_mut()
    }
}
#[no_mangle]
/// Reports the mock SRAM size for supported memory IDs.
///
/// `id` is the libretro memory region identifier; unsupported IDs have size zero.
pub extern "C" fn retro_get_memory_size(id: u32) -> usize {
    if id == 0 {
        4
    } else {
        0
    }
}
