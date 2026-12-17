//! Runs the native core off the UI thread and publishes only the latest frame.

use super::audio::Audio;
use super::display::{Pipeline, Settings};
use super::input::{Buttons, InputLayout};
use super::libretro::Core;
use crate::games::save::SavePaths;
use crate::web_cast::{self, Capture, Pcm, Video};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Paths and save-layout settings required to start an emulation worker.
pub struct Paths {
    /// Shared library containing the libretro core.
    pub core: PathBuf,
    /// Game image or cue sheet to load.
    pub rom: PathBuf,
    /// Root of the game library, used to derive isolated save paths.
    pub roms: PathBuf,
    /// Directory containing BIOS and core system data.
    pub system: PathBuf,
    /// Directory where save files are stored.
    pub saves: PathBuf,
    /// Whether the ROM stem is unique in the scanned game library.
    pub save_name_is_unique: bool,
    /// Per-game controller layout.
    pub input: InputLayout,
    /// Per-game image pipeline controls.
    pub display: Settings,
    /// Whether a saved serialized state should be restored alongside SRAM.
    pub resume: bool,
    /// Optional raw media capture; inactive sessions do not clone or queue media.
    pub capture: Option<Arc<Capture>>,
    /// Core options from the global settings, applied for the whole session.
    pub core_options: Vec<(String, String)>,
    /// Remote-only core options, restored to defaults once casting stops.
    pub remote_options: Vec<(String, String)>,
    /// Whether the worker publishes its measured frame rate once per second.
    pub show_fps: bool,
}

#[derive(Default)]
/// Latest data and status published by the emulation worker.
pub struct Update {
    /// Most recently rendered 256×144 grayscale frame.
    pub frame: Option<Vec<u8>>,
    /// Most recently published lifecycle or save status.
    pub status: Option<Status>,
    /// Frames rendered per second, measured when `Paths::show_fps` is set.
    pub fps: Option<f32>,
}

/// Lifecycle and save status changes emitted by the emulation worker.
pub enum Status {
    /// The worker stopped because a core or runtime operation failed.
    Error(String),
    /// Saving failed and can be retried or discarded.
    SaveFailed(String),
    /// The worker persisted the current game state.
    Saved,
}

/// Commands for resolving a failed save attempt.
enum Command {
    RetrySave,
    Discard,
}

/// Background libretro host connected to the UI through shared state and channels.
pub struct Game {
    /// Shared input state that the UI updates while the game is running.
    pub buttons: Arc<Mutex<Buttons>>,
    updates: Arc<Mutex<Update>>,
    stop: Arc<AtomicBool>,
    commands: Sender<Command>,
    worker: Option<JoinHandle<()>>,
}

impl Game {
    /// Creates an idle handle for UI input tests without loading a core or SDL.
    #[cfg(test)]
    pub(crate) fn input_test() -> (Self, Arc<AtomicBool>) {
        let stop = Arc::new(AtomicBool::new(false));
        let (commands, _) = mpsc::channel();
        (
            Self {
                buttons: Arc::new(Mutex::new(Buttons::with_layout(InputLayout::default()))),
                updates: Arc::new(Mutex::new(Update::default())),
                stop: stop.clone(),
                commands,
                worker: None,
            },
            stop,
        )
    }

    /// Starts the emulation thread and returns its shared UI handle.
    ///
    /// Loading failures are reported by the worker as status updates or during
    /// startup if the worker thread itself cannot be created.
    /// `paths` supplies the core, game, system, and save locations.
    pub fn start(paths: Paths) -> Result<Self, String> {
        let buttons = Arc::new(Mutex::new(Buttons::with_layout(paths.input)));
        let updates = Arc::new(Mutex::new(Update::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (commands, receiver) = mpsc::channel();
        let worker_buttons = Arc::clone(&buttons);
        let worker_updates = Arc::clone(&updates);
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("libretro".into())
            .spawn(move || {
                let result = run(
                    paths,
                    &worker_buttons,
                    &worker_updates,
                    &worker_stop,
                    &receiver,
                );
                if let Err(error) = result {
                    eprintln!("PS1 preview: {error}");
                    match worker_updates.lock() {
                        Ok(mut update) => update.status = Some(Status::Error(error)),
                        Err(_) => eprintln!("PS1 preview update state is poisoned"),
                    }
                }
            })
            .map_err(|error| format!("cannot start emulation thread: {error}"))?;
        Ok(Self {
            buttons,
            updates,
            stop,
            commands,
            worker: Some(worker),
        })
    }

    /// Atomically removes and returns the latest pending frame and status.
    pub fn take_update(&self) -> Result<Update, String> {
        let mut update = self
            .updates
            .lock()
            .map_err(|_| "preview update state is poisoned")?;
        Ok(std::mem::take(&mut *update))
    }

    /// Requests cooperative shutdown of the emulation loop.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// Asks the worker to retry a failed save.
    pub fn retry_save(&self) -> Result<(), String> {
        self.commands
            .send(Command::RetrySave)
            .map_err(|error| format!("cannot retry save: {error}"))
    }

    /// Asks the worker to exit without saving.
    pub fn discard(&self) -> Result<(), String> {
        self.commands
            .send(Command::Discard)
            .map_err(|error| format!("cannot discard save: {error}"))
    }
}

impl Drop for Game {
    /// Stops the worker and joins it before releasing the handle.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = self.commands.send(Command::Discard);
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            eprintln!("PS1 preview emulation thread panicked");
        }
    }
}

/// Runs the core, audio, display, restore, and save lifecycle in a worker thread.
///
/// `paths` configures the game, `buttons` supplies controller state, `updates`
/// receives frames and status, `stop` requests shutdown, and `commands` carries
/// save retry or discard requests from the UI.
fn run(
    paths: Paths,
    buttons: &Mutex<Buttons>,
    updates: &Mutex<Update>,
    stop: &AtomicBool,
    commands: &Receiver<Command>,
) -> Result<(), String> {
    let options = [paths.core_options.as_slice(), &paths.remote_options].concat();
    let mut core = Core::load(
        &paths.core,
        &paths.rom,
        &paths.system,
        &paths.saves,
        &options,
    )?;
    let saves = SavePaths::new(
        &paths.rom,
        &paths.roms,
        &paths.saves,
        paths.save_name_is_unique,
    )?;
    core.restore(&saves, paths.resume)?;
    let mut audio = Audio::open(core.sample_rate)?;
    let pipeline = Pipeline::new(paths.display)?;
    let mut frame_time = Duration::from_secs_f64(1.0 / core.fps);
    let mut next = Instant::now();
    let mut sample_index = 0_u64;
    let mut restore_remote_options = paths.capture.is_some() && !paths.remote_options.is_empty();
    let mut fps_frames = 0_u32;
    let mut fps_since = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if restore_remote_options
            && paths
                .capture
                .as_ref()
                .is_none_or(|capture| !capture.active.load(Ordering::Acquire))
        {
            let keys = paths
                .remote_options
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>();
            core.restore_options(&keys)?;
            restore_remote_options = false;
        }
        let input = buttons
            .lock()
            .map_err(|_| "preview input state is poisoned")?
            .consume();
        let result = core.run_frame(input)?;
        let captured_at = web_cast::timestamp();
        if let Some(timing) = result.timing {
            if timing.sample_rate.round() != core.sample_rate.round() {
                audio.configure(timing.sample_rate)?;
                sample_index = 0;
            }
            core.sample_rate = timing.sample_rate;
            core.fps = timing.fps;
            frame_time = Duration::from_secs_f64(1.0 / timing.fps);
        }
        let casting = paths
            .capture
            .as_ref()
            .is_some_and(|capture| capture.active.load(Ordering::Acquire));
        audio.set_muted(casting);
        audio.submit(&result.audio)?;
        if casting
            && !result.audio.is_empty()
            && let Some(capture) = &paths.capture
        {
            let limit = core.sample_rate.round() as usize / 20 * 2;
            let start = result.audio.len().saturating_sub(limit) & !1;
            capture.audio.push(Pcm {
                samples: result.audio[start..].to_vec(),
                rate: core.sample_rate.round() as u32,
                timestamp: captured_at,
                sample_index: sample_index
                    .checked_add((start / 2) as u64)
                    .ok_or("Core audio clock overflow")?,
            });
        }
        sample_index = sample_index
            .checked_add((result.audio.len() / 2) as u64)
            .ok_or("Core audio clock overflow")?;
        if let Some(frame) = result.video {
            fps_frames += 1;
            let pixels = pipeline.process(&frame)?;
            let mut update = updates
                .lock()
                .map_err(|_| "preview update state is poisoned")?;
            update.frame = Some(pixels);
            let elapsed = fps_since.elapsed();
            if paths.show_fps && elapsed >= Duration::from_secs(1) {
                update.fps = Some(fps_frames as f32 / elapsed.as_secs_f32());
                fps_frames = 0;
                fps_since = Instant::now();
            }
            drop(update);
            if casting && let Some(capture) = &paths.capture {
                capture.video.push(Video {
                    frame,
                    timestamp: captured_at,
                });
            }
        }
        if result.shutdown {
            break;
        }
        next += frame_time;
        let now = Instant::now();
        if now.saturating_duration_since(next) > Duration::from_millis(100) {
            next = now;
        }
        if let Some(delay) = next.checked_duration_since(Instant::now()) {
            thread::sleep(delay);
        }
    }
    loop {
        match core.persist(&saves) {
            Ok(()) => {
                updates
                    .lock()
                    .map_err(|_| "preview update state is poisoned")?
                    .status = Some(Status::Saved);
                return Ok(());
            }
            Err(error) => {
                eprintln!("PS1 preview save failed: {error}");
                updates
                    .lock()
                    .map_err(|_| "preview update state is poisoned")?
                    .status = Some(Status::SaveFailed(error));
                match commands
                    .recv()
                    .map_err(|error| format!("save retry channel closed: {error}"))?
                {
                    Command::RetrySave => continue,
                    Command::Discard => {
                        eprintln!("PS1 preview: exiting without saving");
                        return Ok(());
                    }
                }
            }
        }
    }
}
