//! Runs the native core off the UI thread and publishes only the latest frame.

use crate::display::{Pipeline, Settings};
use crate::input::Buttons;
use crate::libretro::Core;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct Paths {
    pub core: PathBuf,
    pub rom: PathBuf,
    pub system: PathBuf,
    pub saves: PathBuf,
}

#[derive(Default)]
pub struct Update {
    pub frame: Option<Vec<u8>>,
    pub message: Option<String>,
}

pub struct Game {
    pub buttons: Arc<Mutex<Buttons>>,
    updates: Arc<Mutex<Update>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Game {
    pub fn start(paths: Paths) -> Result<Self, String> {
        let buttons = Arc::new(Mutex::new(Buttons::default()));
        let updates = Arc::new(Mutex::new(Update::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_buttons = Arc::clone(&buttons);
        let worker_updates = Arc::clone(&updates);
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("libretro".into())
            .spawn(move || {
                let result = run(paths, &worker_buttons, &worker_updates, &worker_stop);
                if let Err(error) = result {
                    eprintln!("PS1 preview: {error}");
                    match worker_updates.lock() {
                        Ok(mut update) => {
                            update.message = Some(format!("Error: {error}\nBack to exit"))
                        }
                        Err(_) => eprintln!("PS1 preview update state is poisoned"),
                    }
                }
            })
            .map_err(|error| format!("cannot start emulation thread: {error}"))?;
        Ok(Self {
            buttons,
            updates,
            stop,
            worker: Some(worker),
        })
    }

    pub fn take_update(&self) -> Result<Update, String> {
        let mut update = self
            .updates
            .lock()
            .map_err(|_| "preview update state is poisoned")?;
        Ok(std::mem::take(&mut *update))
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            if worker.join().is_err() {
                eprintln!("PS1 preview emulation thread panicked");
            }
        }
    }
}

fn run(
    paths: Paths,
    buttons: &Mutex<Buttons>,
    updates: &Mutex<Update>,
    stop: &AtomicBool,
) -> Result<(), String> {
    let mut core = Core::load(&paths.core, &paths.rom, &paths.system, &paths.saves)?;
    let pipeline = Pipeline::new(Settings::default())?;
    let frame_time = Duration::from_secs_f64(1.0 / core.fps);
    let mut next = Instant::now();
    eprintln!("PS1 preview: audio and frontend saves are disabled");
    while !stop.load(Ordering::Acquire) {
        let input = buttons
            .lock()
            .map_err(|_| "preview input state is poisoned")?
            .consume();
        let result = core.run_frame(input)?;
        if let Some(frame) = result.video {
            let pixels = pipeline.process(&frame)?;
            let mut update = updates
                .lock()
                .map_err(|_| "preview update state is poisoned")?;
            update.frame = Some(pixels);
        }
        if result.shutdown {
            let mut update = updates
                .lock()
                .map_err(|_| "preview update state is poisoned")?;
            update.message = Some("Core stopped\nBack to exit".into());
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
    Ok(())
}
