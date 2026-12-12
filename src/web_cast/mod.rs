//! Built-in view-only casting, independent of the local display pipeline.

pub mod buffer;
pub mod config;
mod network;
#[cfg(feature = "cast-webrtc")]
mod rtc;
mod server;
pub mod telemetry;
mod video;

use crate::emulation::libretro::Frame;
use buffer::Latest;
use config::{Config, TransportMode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

/// A timestamped raw frame captured before local grayscale conversion.
pub struct Video {
    pub frame: Frame,
    pub timestamp: u64,
}

/// One bounded stereo PCM callback batch.
pub struct Pcm {
    pub samples: Vec<i16>,
    pub rate: u32,
    pub timestamp: u64,
    /// Stereo-frame position in the core's audio clock, including dropped batches.
    pub sample_index: u64,
}

/// Shared non-blocking capture endpoints attached to an active game.
pub struct Capture {
    pub active: AtomicBool,
    pub video: Latest<Video>,
    pub audio: Latest<Pcm>,
}

impl Default for Capture {
    fn default() -> Self {
        Self {
            active: AtomicBool::new(false),
            video: Latest::new(1),
            audio: Latest::new(4),
        }
    }
}

/// Stops capture immediately and discards all queued media.
impl Capture {
    pub fn stop(&self) {
        self.active.store(false, Ordering::Release);
        self.video.clear();
        self.audio.clear();
    }
}

/// Session status shown on the device, never writable by a browser.
#[derive(Default, Clone)]
pub struct Status {
    pub addresses: Vec<String>,
    pub telemetry: String,
    pub error: Option<String>,
    pub dropped_video: u64,
    pub dropped_audio: u64,
}

/// Media encoder interface shared by both network transports.
trait CastTransport: Send {
    /// Encodes the latest `video` for this transport.
    fn video(&mut self, video: Video) -> Result<(), String>;
    /// Encodes a stereo `audio` batch without retaining an unbounded backlog.
    fn audio(&mut self, audio: Pcm) -> Result<(), String>;
}

/// Owns a server, encoder, and optional temporary hotspot.
pub struct Session {
    pub capture: Arc<Capture>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    network: network::Network,
}

impl Session {
    /// Starts the selected transport and network; failures never launch a silent fallback.
    pub fn start(config: Config, capture: Arc<Capture>) -> Result<Self, String> {
        if config.transport == TransportMode::WebRtc && !cfg!(feature = "cast-webrtc") {
            return Err(
                "WebRTC is not built in; rebuild with the cast-webrtc Cargo feature".into(),
            );
        }
        let network = network::Network::start(&config)?;
        let addresses = if let Some(ip) = config.advertised {
            vec![ip]
        } else if config.bind.is_loopback() {
            vec![config.bind]
        } else {
            network::lan_addresses(config.bind)?
        };
        if addresses.is_empty() {
            return Err(
                "No reachable LAN IPv4 address; connect Wi-Fi or configure PS1_CAST_ADVERTISE_IP"
                    .into(),
            );
        }
        let listener = std::net::TcpListener::bind((config.bind, config.port))
            .map_err(|error| format!("Cannot bind cast HTTP port: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| error.to_string())?;
        let actual_port = listener
            .local_addr()
            .map_err(|error| error.to_string())?
            .port();
        let status = Arc::new(Mutex::new(Status {
            addresses: addresses
                .into_iter()
                .map(|ip| config::viewer_url(ip, actual_port))
                .collect(),
            telemetry: telemetry::format_values(None, None, None),
            error: None,
            ..Default::default()
        }));
        let stop = Arc::new(AtomicBool::new(false));
        let worker_capture = capture.clone();
        let worker_status = status.clone();
        let worker_stop = stop.clone();
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("remote-screen".into())
            .spawn(move || {
                let result = server::run(
                    config,
                    listener,
                    &worker_capture,
                    &worker_status,
                    &worker_stop,
                    ready,
                );
                worker_capture.stop();
                if let Err(error) = result {
                    eprintln!("Remote Screen: {error}");
                    if let Ok(mut status) = worker_status.lock() {
                        status.error = Some(error);
                    }
                }
            })
            .map_err(|error| format!("Cannot start cast worker: {error}"))?;
        let mut session = Self {
            capture,
            status,
            stop,
            worker: Some(worker),
            network,
        };
        match started.recv_timeout(std::time::Duration::from_secs(15)) {
            Ok(Ok(())) => {
                session.capture.active.store(true, Ordering::Release);
                Ok(session)
            }
            Ok(Err(error)) => {
                session.stop()?;
                Err(error)
            }
            Err(error) => {
                session.stop()?;
                Err(format!("Cast startup failed: {error}"))
            }
        }
    }

    /// Copies current telemetry and server errors for the UI polling timer.
    pub fn status(&self) -> Result<Status, String> {
        self.status
            .lock()
            .map(|status| status.clone())
            .map_err(|_| "Cast status is poisoned".into())
    }

    /// Disables capture, shuts down sockets, joins workers, and tears down the hotspot.
    pub fn stop(&mut self) -> Result<(), String> {
        self.capture.stop();
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| "Cast server thread panicked")?;
        }
        self.network.stop()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("Remote Screen teardown failed: {error}");
        }
    }
}

/// Returns Unix milliseconds for viewer clock-offset calibration.
pub fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
