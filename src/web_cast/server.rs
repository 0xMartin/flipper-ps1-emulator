//! Embedded HTTP viewer and deadline-bounded, acknowledgement-paced WebSockets.

use super::{Capture, CastTransport, Config, Pcm, Status, TransportMode, Video};
use axum::extract::{
    State, WebSocketUpgrade,
    ws::{Message, WebSocket},
};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{Semaphore, broadcast, watch};

const DEADLINE: Duration = Duration::from_millis(750);
const AUDIO_HISTORY: usize = 16;
const AUDIO_MAX_AGE: u64 = 100;

#[derive(Clone)]
struct Web {
    video: watch::Receiver<Arc<Vec<u8>>>,
    audio: broadcast::Sender<Arc<Pcm>>,
    clients: Arc<Semaphore>,
    mode: TransportMode,
    status: Arc<Mutex<Status>>,
    #[cfg(feature = "cast-webrtc")]
    rtc: Option<Arc<super::rtc::Rtc>>,
}

struct SocketTransport {
    video: watch::Sender<Arc<Vec<u8>>>,
    audio: broadcast::Sender<Arc<Pcm>>,
    width: u32,
}

impl CastTransport for SocketTransport {
    fn video(&mut self, video: Video) -> Result<(), String> {
        let (rgb, width, height) = super::video::rgb(&video.frame, self.width)?;
        let mut packet = vec![1];
        packet.extend_from_slice(&video.timestamp.to_le_bytes());
        jpeg_encoder::Encoder::new(&mut packet, 90)
            .encode(
                &rgb,
                width as u16,
                height as u16,
                jpeg_encoder::ColorType::Rgb,
            )
            .map_err(|error| format!("Cast JPEG encoder: {error}"))?;
        self.video.send_replace(Arc::new(packet));
        Ok(())
    }

    fn audio(&mut self, audio: Pcm) -> Result<(), String> {
        // No subscribers is normal: discard audio rather than buffering for future viewers.
        let _ = self.audio.send(Arc::new(audio));
        Ok(())
    }
}

/// Runs HTTP and encoding on a dedicated runtime, reporting initialization through `ready`.
pub(super) fn run(
    config: Config,
    listener: std::net::TcpListener,
    capture: &Arc<Capture>,
    status: &Arc<Mutex<Status>>,
    stop: &Arc<AtomicBool>,
    ready: std::sync::mpsc::SyncSender<Result<(), String>>,
) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    runtime.block_on(async {
        let (video_tx, video_rx) = watch::channel(Arc::new(Vec::new()));
        let (audio_tx, _) = broadcast::channel(AUDIO_HISTORY);
        #[cfg(feature = "cast-webrtc")]
        let rtc = if config.transport == TransportMode::WebRtc {
            match super::rtc::Rtc::new(&config).await {
                Ok(rtc) => Some(Arc::new(rtc)),
                Err(error) => {
                    let _ = ready.send(Err(error.clone()));
                    return Err(error);
                }
            }
        } else {
            None
        };
        let web = Web {
            video: video_rx,
            audio: audio_tx.clone(),
            clients: Arc::new(Semaphore::new(super::config::MAX_VIEWERS)),
            mode: config.transport,
            status: status.clone(),
            #[cfg(feature = "cast-webrtc")]
            rtc: rtc.clone(),
        };
        let routes = Router::new()
            .route("/", get(|| async { Html(include_str!("viewer.html")) }))
            .route("/status", get(info))
            .route("/info", get(info_page))
            .route("/ws", get(upgrade));
        #[cfg(feature = "cast-webrtc")]
        let routes = if config.transport == TransportMode::WebRtc {
            routes.route("/offer", axum::routing::post(offer))
        } else {
            routes
        };
        let app = routes
            .with_state(web)
            .layer(axum::extract::DefaultBodyLimit::max(64 * 1024));
        let listener =
            tokio::net::TcpListener::from_std(listener).map_err(|error| error.to_string())?;
        let server_stop = stop.clone();
        let server = tokio::spawn(async move {
            let shutdown = server_stop.clone();
            let result = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    while !shutdown.load(Ordering::Acquire) {
                        tokio::time::sleep(Duration::from_millis(20)).await;
                    }
                })
                .await;
            server_stop.store(true, Ordering::Release);
            result
        });
        let transport: Box<dyn CastTransport> = {
            #[cfg(feature = "cast-webrtc")]
            if let Some(rtc) = rtc.clone() {
                match super::rtc::Encoder::new(
                    rtc,
                    config.width,
                    config.fps,
                    runtime.handle().clone(),
                ) {
                    Ok(encoder) => Box::new(encoder),
                    Err(error) => {
                        stop.store(true, Ordering::Release);
                        let _ = ready.send(Err(error.clone()));
                        return Err(error);
                    }
                }
            } else {
                Box::new(SocketTransport {
                    video: video_tx,
                    audio: audio_tx,
                    width: config.width,
                })
            }
            #[cfg(not(feature = "cast-webrtc"))]
            {
                Box::new(SocketTransport {
                    video: video_tx,
                    audio: audio_tx,
                    width: config.width,
                })
            }
        };
        let encoder_capture = capture.clone();
        let encoder_stop = stop.clone();
        let encoder_status = status.clone();
        let encoder = tokio::task::spawn_blocking(move || {
            encode_loop(
                transport,
                &encoder_capture,
                &encoder_status,
                &encoder_stop,
                config.fps,
            )
        });
        ready.send(Ok(())).map_err(|error| error.to_string())?;
        let result = encoder.await.map_err(|error| error.to_string())?;
        stop.store(true, Ordering::Release);
        // Drop all upgraded sockets/peers; graceful HTTP drain must not wait on viewers.
        #[cfg(feature = "cast-webrtc")]
        if let Some(rtc) = rtc {
            rtc.close().await;
        }
        match tokio::time::timeout(Duration::from_millis(300), server).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(error))) => return Err(format!("Cast HTTP server: {error}")),
            Ok(Err(error)) => return Err(format!("Cast HTTP task: {error}")),
            Err(_) => {}
        }
        result
    })
}

/// Enforces the configured stream frame-rate cap without delaying frames that are
/// already within it. Frames due later are held (newer ones replace them), never lost.
struct VideoPacer {
    interval: Duration,
    slack: Duration,
    next_due: Option<Instant>,
}

impl VideoPacer {
    /// Paces to `fps`, tolerating a quarter-interval of source jitter.
    fn new(fps: u32) -> Self {
        let interval = Duration::from_secs_f64(1.0 / fps as f64);
        Self {
            interval,
            slack: interval / 4,
            next_due: None,
        }
    }

    /// Returns whether a frame may be encoded at `now`.
    fn ready(&self, now: Instant) -> bool {
        self.next_due.is_none_or(|due| now + self.slack >= due)
    }

    /// Records an encode at `now`, keeping the average rate at the cap.
    fn mark(&mut self, now: Instant) {
        let grid = self.next_due.unwrap_or(now) + self.interval;
        self.next_due = Some(grid.max(now + self.interval - self.slack));
    }
}

fn encode_loop(
    mut transport: Box<dyn CastTransport>,
    capture: &Capture,
    status: &Mutex<Status>,
    stop: &AtomicBool,
    fps: u32,
) -> Result<(), String> {
    let mut pacer = VideoPacer::new(fps);
    let mut pending = None;
    let mut next_telemetry = Instant::now();
    let mut telemetry = super::telemetry::Telemetry::default();
    while !stop.load(Ordering::Acquire) {
        // Poll every iteration: an interval gate here delays frames by a varying
        // 0..interval, which shows up as judder with a zero-delay receiver.
        if let Some(frame) = capture.video.pop() {
            pending = Some(frame);
        }
        let now = Instant::now();
        if pending.is_some() && pacer.ready(now) {
            let frame: Video = pending.take().unwrap();
            if super::timestamp().saturating_sub(frame.timestamp) <= 100 {
                pacer.mark(now);
                transport.video(frame)?;
            }
        }
        if let Some(audio) = capture.audio.pop()
            && super::timestamp().saturating_sub(audio.timestamp) <= 100
        {
            transport.audio(audio)?;
        }
        if Instant::now() >= next_telemetry {
            let measurements = telemetry.sample();
            let mut status = status
                .lock()
                .map_err(|_| "Cast telemetry state is poisoned")?;
            status.telemetry = measurements;
            status.dropped_video = capture.video.dropped();
            status.dropped_audio = capture.audio.dropped();
            next_telemetry = Instant::now() + Duration::from_secs(1);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    Ok(())
}

/// Returns the stream state and the requesting browser's identification as JSON.
///
/// `web` supplies the shared cast state and `headers` the request's own headers,
/// which are echoed back only to the browser that sent them.
async fn info(
    State(web): State<Web>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, StatusCode> {
    let status = cast_status(&web)?;
    Ok(Json(serde_json::json!({
        "mode": web.mode.label(),
        "time": super::timestamp(),
        "addresses": status.addresses,
        "dropped_video": status.dropped_video,
        "dropped_audio": status.dropped_audio,
        "version": env!("CARGO_PKG_VERSION"),
        "viewers": viewers(&web),
        "max_viewers": super::config::MAX_VIEWERS,
        "user_agent": header(&headers, "user-agent"),
    })))
}

/// Serves a script-light diagnostics page for browsers that cannot run the viewer.
///
/// `web` supplies the cast state and `headers` the requesting browser's headers.
async fn info_page(State(web): State<Web>, headers: HeaderMap) -> Result<Html<String>, StatusCode> {
    let status = cast_status(&web)?;
    let rows = |pairs: &[(&str, String)]| {
        pairs
            .iter()
            .map(|(name, value)| format!("<tr><td>{name}</td><td>{}</td></tr>", escape_html(value)))
            .collect::<String>()
    };
    let server = rows(&[
        ("App version", env!("CARGO_PKG_VERSION").into()),
        ("Transport", web.mode.label().into()),
        ("Stream address", status.addresses.join(", ")),
        (
            "Viewers",
            format!("{} of {}", viewers(&web), super::config::MAX_VIEWERS),
        ),
        ("Dropped video frames", status.dropped_video.to_string()),
        ("Dropped audio packets", status.dropped_audio.to_string()),
    ]);
    let browser = rows(&[
        ("User agent", header(&headers, "user-agent")),
        ("Languages", header(&headers, "accept-language")),
        ("Requested host", header(&headers, "host")),
    ]);
    Ok(Html(
        include_str!("info.html")
            .replace("{{SERVER_ROWS}}", &server)
            .replace("{{BROWSER_ROWS}}", &browser)
            .replace("{{MODE}}", web.mode.label()),
    ))
}

/// Returns a snapshot of the shared cast status, or 500 if its lock is poisoned.
fn cast_status(web: &Web) -> Result<Status, StatusCode> {
    web.status.lock().map(|status| status.clone()).map_err(|_| {
        eprintln!("Cast status state is poisoned");
        StatusCode::INTERNAL_SERVER_ERROR
    })
}

/// Returns the number of WebSocket viewers currently holding a slot.
fn viewers(web: &Web) -> usize {
    super::config::MAX_VIEWERS - web.clients.available_permits()
}

/// Returns a request header as text, or `unknown` when missing or not UTF-8.
fn header(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("unknown")
        .chars()
        .take(512)
        .collect()
}

/// Escapes text for safe insertion into HTML element content.
fn escape_html(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".into(),
            '<' => "&lt;".into(),
            '>' => "&gt;".into(),
            '"' => "&quot;".into(),
            '\'' => "&#39;".into(),
            c => c.to_string(),
        })
        .collect()
}

async fn upgrade(
    State(web): State<Web>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> Response {
    let expected = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .map(|host| format!("http://{host}"));
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if web.mode != TransportMode::WebSocket || origin != expected.as_deref() {
        eprintln!(
            "Cast viewer rejected: transport {}, origin {}, expected {}",
            web.mode.label(),
            origin.unwrap_or("missing"),
            expected.as_deref().unwrap_or("missing"),
        );
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(permit) = web.clients.clone().try_acquire_owned() else {
        eprintln!("Cast viewer rejected: all viewer slots are in use");
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    eprintln!("Cast viewer connected: {}", header(&headers, "user-agent"));
    upgrade
        .max_message_size(64)
        .max_frame_size(64)
        .on_upgrade(move |socket| async move {
            let _permit = permit;
            if let Err(error) = socket_loop(socket, web).await {
                eprintln!("Cast viewer disconnected: {error}");
            }
        })
}

async fn send(socket: &mut WebSocket, packet: Arc<Vec<u8>>) -> Result<(), String> {
    tokio::time::timeout(
        Duration::from_millis(100),
        socket.send(Message::Binary(packet.as_ref().clone().into())),
    )
    .await
    .map_err(|_| "Slow viewer send timeout")?
    .map_err(|error| error.to_string())
}

async fn socket_loop(mut socket: WebSocket, mut web: Web) -> Result<(), String> {
    let mut audio = web.audio.subscribe();
    let mut video_pending = None;
    let mut audio_pending = None;
    let mut deadline = tokio::time::interval(Duration::from_millis(20));
    deadline.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            message = socket.recv() => match message {
                Some(Ok(Message::Text(text))) if text == "v" => video_pending = None,
                Some(Ok(Message::Text(text))) if text == "a" => audio_pending = None,
                Some(Ok(Message::Close(_))) | None => return Ok(()),
                Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                Some(Ok(_)) => return Err("Invalid view-only protocol message".into()),
                Some(Err(error)) => return Err(error.to_string()),
            },
            result = web.video.changed(), if video_pending.is_none() => {
                if result.is_err() { return Ok(()); }
                let packet = web.video.borrow_and_update().clone();
                if fresh(&packet, 100) { send(&mut socket, packet).await?; video_pending = Some(Instant::now()); }
            },
            result = audio.recv(), if audio_pending.is_none() => {
                let first = match result {
                    Ok(chunk) => chunk,
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(broadcast::error::RecvError::Closed) => return Ok(()),
                };
                let mut chunks = vec![first];
                for _ in 1..AUDIO_HISTORY {
                    match audio.try_recv() {
                        Ok(chunk) => chunks.push(chunk),
                        Err(broadcast::error::TryRecvError::Lagged(_)) => continue,
                        Err(broadcast::error::TryRecvError::Empty | broadcast::error::TryRecvError::Closed) => break,
                    }
                }
                if let Some(packet) = audio_packet(chunks)? {
                    send(&mut socket, packet).await?;
                    audio_pending = Some(Instant::now());
                }
            },
            _ = deadline.tick() => {
                if video_pending.into_iter().chain(audio_pending).any(|start: Instant| start.elapsed() > DEADLINE) {
                    return Err("Viewer acknowledgement timeout; stale stream dropped".into());
                }
            }
        }
    }
}

/// Packs the newest contiguous suffix of `chunks`, limited to 100 ms of fresh stereo PCM.
fn audio_packet(
    chunks: impl IntoIterator<Item = Arc<Pcm>>,
) -> Result<Option<Arc<Vec<u8>>>, String> {
    let mut queued: VecDeque<Arc<Pcm>> = VecDeque::new();
    let mut samples = 0;
    for chunk in chunks {
        if super::timestamp().saturating_sub(chunk.timestamp) > AUDIO_MAX_AGE {
            continue;
        }
        let limit = chunk.rate as usize / 10 * 2;
        if chunk.rate == 0
            || chunk.samples.is_empty()
            || chunk.samples.len() % 2 != 0
            || chunk.samples.len() > limit
        {
            return Err("Invalid cast stereo PCM chunk".into());
        }
        if queued.back().is_some_and(|last| {
            last.rate != chunk.rate
                || last
                    .sample_index
                    .checked_add((last.samples.len() / 2) as u64)
                    != Some(chunk.sample_index)
        }) {
            queued.clear();
            samples = 0;
        }
        samples += chunk.samples.len();
        queued.push_back(chunk);
        while samples > limit {
            samples -= queued.pop_front().unwrap().samples.len();
        }
    }
    let Some(first) = queued.front() else {
        return Ok(None);
    };
    let mut packet = Vec::with_capacity(13 + samples * 2);
    packet.push(2);
    packet.extend_from_slice(&first.timestamp.to_le_bytes());
    packet.extend_from_slice(&first.rate.to_le_bytes());
    for chunk in queued {
        for sample in &chunk.samples {
            packet.extend_from_slice(&sample.to_le_bytes());
        }
    }
    Ok(Some(Arc::new(packet)))
}

fn fresh(packet: &[u8], age_limit: u64) -> bool {
    packet.get(1..9).is_some_and(|bytes| {
        super::timestamp().saturating_sub(u64::from_le_bytes(bytes.try_into().unwrap()))
            <= age_limit
    })
}

#[cfg(feature = "cast-webrtc")]
async fn offer(
    State(web): State<Web>,
    Json(offer): Json<webrtc::peer_connection::sdp::session_description::RTCSessionDescription>,
) -> Response {
    let Some(rtc) = web.rtc else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match rtc.offer(offer).await {
        Ok(answer) => Json(answer).into_response(),
        Err(error) => {
            eprintln!("WebRTC signaling failed: {error}");
            (StatusCode::BAD_REQUEST, error).into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::web_cast::Session;
    use crate::web_cast::config::NetworkMode;
    use futures_util::{SinkExt, StreamExt};
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    use tokio_tungstenite::tungstenite::{Message as ClientMessage, client::IntoClientRequest};

    fn config(mode: TransportMode, port: u16) -> Config {
        Config {
            transport: mode,
            network: NetworkMode::Lan,
            bind: Ipv4Addr::LOCALHOST,
            advertised: Some(Ipv4Addr::LOCALHOST),
            port,
            udp_port: 18901,
            width: 320,
            fps: 60,
        }
    }

    #[cfg(not(feature = "cast-webrtc"))]
    #[test]
    fn unsupported_webrtc_does_not_start_a_websocket_fallback() {
        let capture = Arc::new(Capture::default());
        let error = Session::start(config(TransportMode::WebRtc, 0), capture.clone())
            .err()
            .unwrap();
        assert!(error.contains("cast-webrtc"));
        assert!(!capture.active.load(Ordering::Acquire));
    }

    fn frame(capture: &Capture, color: u32) {
        capture.video.push(Video {
            frame: crate::emulation::libretro::Frame {
                pixels: color.to_ne_bytes().repeat(320 * 240),
                width: 320,
                height: 240,
                pitch: 1280,
                format: 1,
            },
            timestamp: super::super::timestamp(),
        });
    }

    #[test]
    fn embedded_http_and_session_stop_release_the_port() {
        let capture = Arc::new(Capture::default());
        let mut session =
            Session::start(config(TransportMode::WebSocket, 0), capture.clone()).unwrap();
        let url = session.status().unwrap().addresses[0].clone();
        let address = url.trim_start_matches("http://").trim_end_matches('/');
        let mut client = TcpStream::connect(address).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        client
            .write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut response = String::new();
        client.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200"));
        assert!(response.contains("Enable audio"));
        assert!(!response.contains("https://"));
        for (path, expected) in [
            ("/info", "<td>Old &lt;TV&gt; &amp; browser</td>"),
            ("/status", "\"user_agent\":\"Old <TV> & browser\""),
        ] {
            let mut client = TcpStream::connect(address).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            write!(
                client,
                "GET {path} HTTP/1.1\r\nHost: localhost\r\nUser-Agent: Old <TV> & browser\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            let mut response = String::new();
            client.read_to_string(&mut response).unwrap();
            assert!(response.starts_with("HTTP/1.1 200"), "{path}: {response}");
            assert!(response.contains(expected), "{path}: {response}");
        }
        capture.audio.push(Pcm {
            samples: vec![0; 1470],
            rate: 44100,
            timestamp: super::super::timestamp(),
            sample_index: 0,
        });
        frame(&capture, 0xff0000);
        let start = Instant::now();
        session.stop().unwrap();
        assert!(start.elapsed() < Duration::from_secs(2));
        assert!(!capture.active.load(Ordering::Acquire));
        assert!(capture.audio.pop().is_none());
        assert!(capture.video.pop().is_none());
        assert!(TcpStream::connect(address).is_err());
    }

    #[test]
    fn slow_websocket_viewer_is_disconnected_instead_of_buffering_frames() {
        let capture = Arc::new(Capture::default());
        let mut session =
            Session::start(config(TransportMode::WebSocket, 0), capture.clone()).unwrap();
        let url = session.status().unwrap().addresses[0].clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
                    let ws_url = url.replacen("http://", "ws://", 1) + "ws";
                    let mut request = ws_url.clone().into_client_request().unwrap();
                    request.headers_mut().insert("Origin", url.trim_end_matches('/').parse().unwrap());
                    let (mut client, _) = tokio_tungstenite::connect_async(request).await.unwrap();
                    frame(&capture, 0xff0000);
                    let first = tokio::time::timeout(Duration::from_secs(2), client.next()).await.unwrap().unwrap().unwrap();
                    assert!(matches!(first, ClientMessage::Binary(ref packet) if packet[0] == 1 && packet[9..11] == [0xff, 0xd8]));
                    client.send(ClientMessage::Text("v".into())).await.unwrap();
                    frame(&capture, 0x00ff00);
                    let second = tokio::time::timeout(Duration::from_secs(2), client.next()).await.unwrap().unwrap().unwrap();
                    assert!(matches!(second, ClientMessage::Binary(_)));
                    let start = Instant::now();
                    for color in 0..20 {
                        frame(&capture, color);
                    }
                    let end = tokio::time::Instant::now() + Duration::from_secs(1);
                    let mut audio_tick = tokio::time::interval(Duration::from_millis(10));
                    let mut sample_index = 0;
                    let response = loop {
                        tokio::select! {
                            _ = audio_tick.tick() => {
                                capture.audio.push(Pcm {
                                    samples: vec![0; 882],
                                    rate: 44100,
                                    timestamp: super::super::timestamp(),
                                    sample_index,
                                });
                                sample_index += 441;
                            }
                            response = tokio::time::timeout_at(end, client.next()) => {
                                let response = response.unwrap();
                                if matches!(response, Some(Ok(ClientMessage::Binary(ref packet))) if packet[0] == 2) {
                                    client.send(ClientMessage::Text("a".into())).await.unwrap();
                                    continue;
                                }
                                break response;
                            }
                        }
                    };
                    assert!(!matches!(response, Some(Ok(ClientMessage::Binary(_)))));
                    assert!(start.elapsed() < Duration::from_secs(1));
                    assert!(capture.video.dropped() > 0);
                    let mut foreign = ws_url.into_client_request().unwrap();
                    foreign.headers_mut().insert("Origin", "http://untrusted.invalid".parse().unwrap());
                    assert!(tokio_tungstenite::connect_async(foreign).await.is_err());
                });
        session.stop().unwrap();
    }

    #[test]
    fn slow_audio_acknowledgements_preserve_pcm_in_short_batches() {
        let capture = Arc::new(Capture::default());
        let mut session =
            Session::start(config(TransportMode::WebSocket, 0), capture.clone()).unwrap();
        let url = session.status().unwrap().addresses[0].clone();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut request = (url.replacen("http://", "ws://", 1) + "ws")
                .into_client_request()
                .unwrap();
            request
                .headers_mut()
                .insert("Origin", url.trim_end_matches('/').parse().unwrap());
            let (mut client, _) = tokio_tungstenite::connect_async(request).await.unwrap();
            client
                .send(ClientMessage::Ping(vec![1].into()))
                .await
                .unwrap();
            let pong = tokio::time::timeout(Duration::from_secs(2), client.next())
                .await
                .unwrap()
                .unwrap()
                .unwrap();
            assert!(matches!(pong, ClientMessage::Pong(_)));
            let producer = tokio::spawn(async move {
                for i in 0..24 {
                    capture.audio.push(Pcm {
                        samples: vec![i as i16; 1470],
                        rate: 44100,
                        timestamp: super::super::timestamp(),
                        sample_index: i * 735,
                    });
                    tokio::time::sleep(Duration::from_millis(16)).await;
                }
            });
            let mut received = 0;
            loop {
                let response =
                    tokio::time::timeout(Duration::from_millis(200), client.next()).await;
                let packet = match response {
                    Ok(Some(Ok(ClientMessage::Binary(packet)))) => packet,
                    Err(_) => {
                        assert!(
                            producer.is_finished(),
                            "Audio stopped while producer was active"
                        );
                        break;
                    }
                    response => panic!("Unexpected audio WebSocket response: {response:?}"),
                };
                assert_eq!(packet[0], 2);
                received += (packet.len() - 13) / 2;
                tokio::time::sleep(Duration::from_millis(40)).await;
                client.send(ClientMessage::Text("a".into())).await.unwrap();
            }
            producer.await.unwrap();
            client.close(None).await.unwrap();
            assert_eq!(received, 24 * 1470, "Delayed ACK lost PCM samples");
        });
        session.stop().unwrap();
    }

    #[test]
    fn audio_batches_keep_only_fresh_bounded_contiguous_samples() {
        let now = super::super::timestamp();
        let chunk = |index, rate, value, timestamp| {
            Arc::new(Pcm {
                samples: vec![value; 160],
                rate,
                timestamp,
                sample_index: index,
            })
        };
        let packet = audio_packet((0..16).map(|i| chunk(i * 80, 8000, i as i16, now)))
            .unwrap()
            .unwrap();
        assert_eq!((packet.len() - 13) / 4, 800); // Exactly 100 ms at 8 kHz.
        assert_eq!(i16::from_le_bytes(packet[13..15].try_into().unwrap()), 6);
        assert_eq!(
            i16::from_le_bytes(packet[packet.len() - 2..].try_into().unwrap()),
            15
        );

        let prefix = [
            chunk(0, 8000, 0, now),
            chunk(80, 8000, 1, now),
            chunk(400, 8000, 2, now),
            chunk(480, 16000, 3, now),
            chunk(560, 16000, 4, now),
        ];
        let packet = audio_packet(prefix.clone()).unwrap().unwrap();
        assert_eq!(u32::from_le_bytes(packet[9..13].try_into().unwrap()), 16000);
        assert_eq!((packet.len() - 13) / 2, 320);
        assert_eq!(i16::from_le_bytes(packet[13..15].try_into().unwrap()), 3);
        let packet = audio_packet(prefix.into_iter().chain([
            chunk(640, 16000, 5, now.saturating_sub(1000)),
            chunk(720, 16000, 6, now),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!((packet.len() - 13) / 2, 160);
        assert_eq!(i16::from_le_bytes(packet[13..15].try_into().unwrap()), 6);
        assert!(
            audio_packet([chunk(0, 8000, 0, now.saturating_sub(1000))])
                .unwrap()
                .is_none()
        );
        assert!(audio_packet([chunk(0, 0, 0, now)]).is_err());
    }

    /// Simulates 1 ms polling of `frames` (arrival ms) and returns encode times.
    fn paced(fps: u32, frames: &[f64], until: u32) -> Vec<f64> {
        let start = Instant::now();
        let mut pacer = VideoPacer::new(fps);
        let (mut pending, mut next, mut encoded) = (None, 0, Vec::new());
        for ms in 0..=until {
            while next < frames.len() && frames[next] <= ms as f64 {
                pending = Some(frames[next]);
                next += 1;
            }
            let now = start + Duration::from_millis(ms.into());
            if pending.is_some() && pacer.ready(now) {
                pacer.mark(now);
                encoded.push(pending.take().unwrap());
            }
        }
        encoded
    }

    #[test]
    fn video_pacer_never_delays_or_loses_frames_within_the_cap() {
        // Jittery 30 FPS source under the default 60 FPS cap: all sent on arrival.
        let jittery = [0.0, 31.0, 66.0, 99.0, 134.0, 165.0];
        assert_eq!(paced(60, &jittery, 200), jittery);
        // A burst followed by silence: the last frame still goes out, within a frame.
        let burst = paced(60, &[0.0, 3.0, 6.0], 40);
        assert_eq!(burst.last(), Some(&6.0));
        // A 30 FPS cap on a 60 Hz source keeps the average rate at the cap.
        let source: Vec<_> = (0..120)
            .map(|i| (i as f64 * 1000.0 / 60.0).ceil())
            .collect();
        let count = paced(30, &source, 2000).len();
        assert!((58..=62).contains(&count), "{count} frames in 2 s");
    }

    #[test]
    fn encoder_picks_up_frames_without_interval_dependent_delay() {
        struct Record(Arc<Mutex<Vec<u64>>>);
        impl CastTransport for Record {
            fn video(&mut self, video: Video) -> Result<(), String> {
                let delay = super::super::timestamp().saturating_sub(video.timestamp);
                self.0.lock().unwrap().push(delay);
                Ok(())
            }
            fn audio(&mut self, _: Pcm) -> Result<(), String> {
                Ok(())
            }
        }
        let capture = Arc::new(Capture::default());
        let delays = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(Status::default()));
        let worker = {
            let (capture, delays, stop) = (capture.clone(), delays.clone(), stop.clone());
            std::thread::spawn(move || {
                encode_loop(Box::new(Record(delays)), &capture, &status, &stop, 60)
            })
        };
        // A 30 FPS game sweeps every phase of a 60 Hz polling interval.
        for _ in 0..40 {
            frame(&capture, 0);
            std::thread::sleep(Duration::from_micros(33_333));
        }
        stop.store(true, Ordering::Release);
        worker.join().unwrap().unwrap();
        let delays = delays.lock().unwrap();
        assert!(delays.len() >= 38, "Frames lost: {}", delays.len());
        let max = *delays.iter().max().unwrap();
        assert!(max <= 8, "Frame pick-up delay up to {max} ms: {delays:?}");
    }

    #[test]
    #[ignore = "120-second live embedded viewer for manual browser validation on TCP 18900"]
    fn browser_websocket_preview() {
        browser_preview(TransportMode::WebSocket);
    }

    #[cfg(feature = "cast-webrtc")]
    #[test]
    #[ignore = "120-second live WebRTC viewer; requires TCP 18900 and UDP 18901 publication"]
    fn browser_webrtc_preview() {
        browser_preview(TransportMode::WebRtc);
    }

    fn browser_preview(mode: TransportMode) {
        let mut config = Config::from_env(
            mode,
            NetworkMode::Lan,
            super::super::config::ResolutionPreset::Native,
        )
        .unwrap();
        config.width = 320;
        let capture = Arc::new(Capture::default());
        let mut session = Session::start(config, capture.clone()).unwrap();
        let start = Instant::now();
        let mut next = start;
        let mut sample_index = 0;
        while start.elapsed() < Duration::from_secs(120) {
            frame(
                &capture,
                if (start.elapsed().as_millis() / 500).is_multiple_of(2) {
                    0xff0000
                } else {
                    0x00ff00
                },
            );
            capture.audio.push(Pcm {
                samples: (0..1470)
                    .map(|i| {
                        ((i / 2) as f64 / 44100.0 * 440.0 * std::f64::consts::TAU)
                            .sin()
                            .mul_add(1000.0, 0.0) as i16
                    })
                    .collect(),
                rate: 44100,
                timestamp: super::super::timestamp(),
                sample_index,
            });
            sample_index += 735;
            next += Duration::from_secs_f64(1.0 / 60.0);
            if let Some(delay) = next.checked_duration_since(Instant::now()) {
                std::thread::sleep(delay);
            }
        }
        assert!(session.status().unwrap().error.is_none());
        session.stop().unwrap();
    }
}
