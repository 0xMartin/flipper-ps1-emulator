//! Feature-gated H.264/Opus WebRTC with local ICE and one explicitly bound UDP port.

use super::{CastTransport, Config, Pcm, Video};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Semaphore};
use webrtc::api::interceptor_registry::{configure_nack, configure_rtcp_reports};
use webrtc::api::media_engine::{MIME_TYPE_H264, MIME_TYPE_OPUS, MediaEngine};
use webrtc::api::setting_engine::SettingEngine;
use webrtc::api::{API, APIBuilder};
use webrtc::ice::network_type::NetworkType;
use webrtc::ice::udp_mux::{UDPMux, UDPMuxDefault, UDPMuxParams};
use webrtc::ice::udp_network::UDPNetwork;
use webrtc::ice_transport::ice_candidate_type::RTCIceCandidateType;
use webrtc::peer_connection::RTCPeerConnection;
use webrtc::peer_connection::configuration::RTCConfiguration;
use webrtc::peer_connection::peer_connection_state::RTCPeerConnectionState;
use webrtc::peer_connection::sdp::session_description::RTCSessionDescription;
use webrtc::rtcp::payload_feedbacks::picture_loss_indication::PictureLossIndication;
use webrtc::rtp::extension::HeaderExtension;
use webrtc::rtp::extension::playout_delay_extension::PlayoutDelayExtension;
use webrtc::rtp_transceiver::RTCPFeedback;
use webrtc::rtp_transceiver::rtp_codec::{
    RTCRtpCodecCapability, RTCRtpCodecParameters, RTCRtpHeaderExtensionCapability, RTPCodecType,
};
use webrtc::track::track_local::track_local_static_sample::TrackLocalStaticSample;

/// Shared local signaling endpoint and media tracks, limited to `MAX_VIEWERS` peers.
pub(super) struct Rtc {
    api: API,
    pub video: Arc<TrackLocalStaticSample>,
    pub audio: Arc<TrackLocalStaticSample>,
    peers: Mutex<Vec<Arc<RTCPeerConnection>>>,
    slots: Arc<Semaphore>,
    mux: Arc<UDPMuxDefault>,
    keyframe: AtomicBool,
}

impl Rtc {
    /// Constructs host-only ICE with `config`'s fixed UDP bind/advertised address.
    pub async fn new(config: &Config) -> Result<Self, String> {
        let mut media = MediaEngine::default();
        let video_codec = RTCRtpCodecCapability {
            mime_type: MIME_TYPE_H264.into(),
            clock_rate: 90000,
            sdp_fmtp_line: "level-asymmetry-allowed=1;packetization-mode=1;profile-level-id=42e01f"
                .into(),
            rtcp_feedback: vec![RTCPFeedback {
                typ: "nack".into(),
                parameter: "pli".into(),
            }],
            ..Default::default()
        };
        let audio_codec = RTCRtpCodecCapability {
            mime_type: MIME_TYPE_OPUS.into(),
            clock_rate: 48000,
            channels: 2,
            sdp_fmtp_line: "minptime=10;stereo=1;useinbandfec=0".into(),
            ..Default::default()
        };
        media
            .register_codec(
                RTCRtpCodecParameters {
                    capability: video_codec.clone(),
                    payload_type: 102,
                    ..Default::default()
                },
                RTPCodecType::Video,
            )
            .map_err(|error| error.to_string())?;
        media
            .register_header_extension(
                RTCRtpHeaderExtensionCapability {
                    uri: HeaderExtension::PlayoutDelay(PlayoutDelayExtension::default())
                        .uri()
                        .into_owned(),
                },
                RTPCodecType::Video,
                None,
            )
            .map_err(|error| error.to_string())?;
        media
            .register_codec(
                RTCRtpCodecParameters {
                    capability: audio_codec.clone(),
                    payload_type: 111,
                    ..Default::default()
                },
                RTPCodecType::Audio,
            )
            .map_err(|error| error.to_string())?;
        let socket = tokio::net::UdpSocket::bind((config.bind, config.udp_port))
            .await
            .map_err(|error| format!("Cannot bind WebRTC UDP port: {error}"))?;
        let mux = UDPMuxDefault::new(UDPMuxParams::new(socket));
        let mut settings = SettingEngine::default();
        settings.set_udp_network(UDPNetwork::Muxed(mux.clone()));
        settings.set_network_types(vec![NetworkType::Udp4]);
        settings.set_ice_multicast_dns_mode(webrtc::ice::mdns::MulticastDnsMode::Disabled);
        settings.set_ice_timeouts(
            Some(Duration::from_secs(3)),
            Some(Duration::from_secs(5)),
            Some(Duration::from_secs(1)),
        );
        let bind = config.bind;
        settings.set_ip_filter(Box::new(move |ip| match ip {
            std::net::IpAddr::V4(ip) => !ip.is_loopback() && (bind.is_unspecified() || bind == ip),
            _ => false,
        }));
        if let Some(ip) = config.advertised {
            settings.set_nat_1to1_ips(vec![ip.to_string()], RTCIceCandidateType::Host);
        }
        // NACK retransmission lets a receiver repair a lost Wi-Fi packet within
        // one RTT instead of freezing video until the next keyframe.
        let registry = configure_nack(
            configure_rtcp_reports(webrtc::interceptor::registry::Registry::new()),
            &mut media,
        );
        Ok(Self {
            api: APIBuilder::new()
                .with_media_engine(media)
                .with_setting_engine(settings)
                .with_interceptor_registry(registry)
                .build(),
            video: Arc::new(TrackLocalStaticSample::new(
                video_codec,
                "video".into(),
                "ps1".into(),
            )),
            audio: Arc::new(TrackLocalStaticSample::new(
                audio_codec,
                "audio".into(),
                "ps1".into(),
            )),
            peers: Mutex::new(Vec::new()),
            slots: Arc::new(Semaphore::new(super::config::MAX_VIEWERS)),
            mux,
            keyframe: AtomicBool::new(true),
        })
    }

    /// Answers a receive-only browser offer; no data channels or control endpoints are exposed.
    pub async fn offer(
        self: &Arc<Self>,
        offer: RTCSessionDescription,
    ) -> Result<RTCSessionDescription, String> {
        let permit = self
            .slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| "Maximum WebRTC viewers reached")?;
        let peer = Arc::new(
            self.api
                .new_peer_connection(RTCConfiguration::default())
                .await
                .map_err(|error| error.to_string())?,
        );
        let result = tokio::time::timeout(Duration::from_secs(8), async {
            for track in [self.video.clone(), self.audio.clone()] {
                let sender = peer
                    .add_track(track)
                    .await
                    .map_err(|error| error.to_string())?;
                let owner = Arc::downgrade(self);
                tokio::spawn(async move {
                    let mut buffer = [0u8; 1500];
                    while let Ok((packets, _)) = sender.read(&mut buffer).await {
                        if packets
                            .iter()
                            .any(|packet| packet.as_any().is::<PictureLossIndication>())
                            && let Some(owner) = owner.upgrade()
                        {
                            owner.keyframe.store(true, Ordering::Release);
                        }
                    }
                });
            }
            peer.set_remote_description(offer)
                .await
                .map_err(|error| error.to_string())?;
            let answer = peer
                .create_answer(None)
                .await
                .map_err(|error| error.to_string())?;
            let mut gathering = peer.gathering_complete_promise().await;
            peer.set_local_description(answer)
                .await
                .map_err(|error| error.to_string())?;
            gathering.recv().await;
            peer.local_description()
                .await
                .ok_or_else(|| "Missing WebRTC answer".to_string())
        })
        .await;
        let answer = match result {
            Ok(Ok(answer)) => answer,
            error => {
                if let Err(error) = peer.close().await {
                    eprintln!("WebRTC offer cleanup: {error}");
                }
                return Err(match error {
                    Ok(Err(error)) => error,
                    _ => "WebRTC signaling timed out".into(),
                });
            }
        };
        let delay_uri = HeaderExtension::PlayoutDelay(PlayoutDelayExtension::default()).uri();
        let low_delay = answer.sdp.lines().any(|line| {
            line.starts_with("a=extmap:")
                && line.split_whitespace().nth(1) == Some(delay_uri.as_ref())
        });
        eprintln!(
            "WebRTC viewer: RTP playout-delay {}",
            if low_delay {
                "negotiated (request 0 ms)"
            } else {
                "not negotiated; browser may buffer media"
            }
        );
        self.peers.lock().await.push(peer.clone());
        let owner = Arc::downgrade(self);
        tokio::spawn(async move {
            let _permit = permit;
            let started = Instant::now();
            let mut connected = false;
            loop {
                let state = peer.connection_state();
                if state == RTCPeerConnectionState::Connected && !connected {
                    connected = true;
                    if let Some(owner) = owner.upgrade() {
                        owner.keyframe.store(true, Ordering::Release);
                    }
                }
                if matches!(
                    state,
                    RTCPeerConnectionState::Failed
                        | RTCPeerConnectionState::Closed
                        | RTCPeerConnectionState::Disconnected
                ) || (!connected && started.elapsed() > Duration::from_secs(10))
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if let Err(error) = peer.close().await {
                eprintln!("WebRTC peer cleanup: {error}");
            }
            if let Some(owner) = owner.upgrade() {
                owner
                    .peers
                    .lock()
                    .await
                    .retain(|item| !Arc::ptr_eq(item, &peer));
            }
        });
        Ok(answer)
    }

    /// Closes all owned peers and the shared UDP mux.
    pub async fn close(&self) {
        let peers = std::mem::take(&mut *self.peers.lock().await);
        for peer in peers {
            if let Err(error) = peer.close().await {
                eprintln!("WebRTC shutdown: {error}");
            }
        }
        if let Err(error) = self.mux.close().await {
            eprintln!("WebRTC UDP shutdown: {error}");
        }
    }
}

/// Minimum spacing between receiver-requested (PLI) keyframes; browsers may repeat PLIs.
const KEYFRAME_THROTTLE: Duration = Duration::from_millis(250);
/// Safety-net keyframe interval; normal recovery uses NACK retransmission and PLI.
const KEYFRAME_FALLBACK: Duration = Duration::from_secs(60);

/// Low-delay software codecs operating outside the emulation thread.
pub(super) struct Encoder {
    rtc: Arc<Rtc>,
    video: openh264::encoder::Encoder,
    audio: opus::Encoder,
    runtime: tokio::runtime::Handle,
    width: u32,
    fps: u32,
    last_keyframe: Instant,
    previous_video: Option<u64>,
    resampler: Resampler,
}

impl Encoder {
    /// Initializes static H.264/Opus codecs with bounded real-time settings.
    pub fn new(
        rtc: Arc<Rtc>,
        width: u32,
        fps: u32,
        runtime: tokio::runtime::Handle,
    ) -> Result<Self, String> {
        use openh264::encoder::{
            BitRate, Complexity, EncoderConfig, FrameRate, Profile, RateControlMode,
        };
        let config = EncoderConfig::new()
            .bitrate(BitRate::from_bps(if width > 640 {
                8_000_000
            } else {
                2_000_000
            }))
            .max_frame_rate(FrameRate::from_hz(fps as f32))
            .profile(Profile::Baseline)
            .rate_control_mode(RateControlMode::Bitrate)
            .complexity(Complexity::Low)
            // Skipping frames after a large keyframe freezes the picture; let rate
            // control lower quality of the following frames instead.
            .skip_frames(false)
            .num_threads(1);
        let video = openh264::encoder::Encoder::with_api_config(
            openh264::OpenH264API::from_source(),
            config,
        )
        .map_err(|error| format!("H.264 encoder: {error}"))?;
        let mut audio =
            opus::Encoder::new(48000, opus::Channels::Stereo, opus::Application::LowDelay)
                .map_err(|error| format!("Opus encoder: {error}"))?;
        audio
            .set_bitrate(opus::Bitrate::Bits(96_000))
            .map_err(|error| error.to_string())?;
        audio.set_complexity(3).map_err(|error| error.to_string())?;
        Ok(Self {
            rtc,
            video,
            audio,
            runtime,
            width,
            fps,
            last_keyframe: Instant::now(),
            previous_video: None,
            resampler: Resampler::default(),
        })
    }

    /// Writes `bytes` on `track`, accounting for `duration` and `dropped` packets,
    /// with negotiated video playout hints.
    fn write(
        &self,
        track: &TrackLocalStaticSample,
        bytes: Vec<u8>,
        duration: Duration,
        dropped: u16,
    ) -> Result<bool, String> {
        self.runtime.block_on(async {
            match tokio::time::timeout(
                Duration::from_millis(60),
                track.write_sample_with_extensions(
                    &webrtc::media::Sample {
                        data: bytes.into(),
                        duration,
                        prev_dropped_packets: dropped,
                        ..Default::default()
                    },
                    &[HeaderExtension::PlayoutDelay(PlayoutDelayExtension {
                        min_delay: 0,
                        max_delay: 2, // unit is 10 ms -> 2 = 20 ms
                    })],
                ),
            )
            .await
            {
                Ok(Ok(())) => Ok(true),
                Ok(Err(error)) => Err(format!("WebRTC media write: {error}")),
                Err(_) => {
                    eprintln!("WebRTC media deadline exceeded; dropped stale sample");
                    Ok(false)
                }
            }
        })
    }
}

impl Encoder {
    /// Encodes `video` to H.264, returning the bitstream and its RTP duration.
    fn encode_video(&mut self, video: &Video) -> Result<(Vec<u8>, Duration), String> {
        let (pixels, width, height) = super::video::rgb(&video.frame, self.width)?;
        let yuv = openh264::formats::YUVBuffer::from_rgb_source(
            openh264::formats::RgbSliceU8::new(&pixels, (width as usize, height as usize)),
        );
        let requested = self.last_keyframe.elapsed() >= KEYFRAME_THROTTLE
            && self.rtc.keyframe.swap(false, Ordering::AcqRel);
        if requested || self.last_keyframe.elapsed() >= KEYFRAME_FALLBACK {
            self.video.force_intra_frame();
            self.last_keyframe = Instant::now();
        }
        let bytes = self
            .video
            .encode_at(&yuv, openh264::Timestamp::from_millis(video.timestamp))
            .map_err(|error| format!("H.264 encode: {error}"))?
            .to_vec();
        let duration = self
            .previous_video
            .replace(video.timestamp)
            .map(|previous| {
                Duration::from_millis(video.timestamp.saturating_sub(previous).clamp(1, 100))
            })
            .unwrap_or_else(|| Duration::from_secs_f64(1.0 / self.fps as f64));
        Ok((bytes, duration))
    }
}

impl CastTransport for Encoder {
    fn video(&mut self, video: Video) -> Result<(), String> {
        let (bytes, duration) = self.encode_video(&video)?;
        if !bytes.is_empty() && !self.write(&self.rtc.video, bytes, duration, 0)? {
            self.rtc.keyframe.store(true, Ordering::Release);
        }
        Ok(())
    }

    fn audio(&mut self, audio: Pcm) -> Result<(), String> {
        for (samples, dropped) in self.resampler.push(audio)? {
            let encoded = self
                .audio
                .encode_vec(&samples, 4000)
                .map_err(|error| format!("Opus encode: {error}"))?;
            self.write(&self.rtc.audio, encoded, Duration::from_millis(20), dropped)?;
        }
        Ok(())
    }
}

/// Streaming linear resampler retaining less than one 20 ms Opus packet.
#[derive(Default)]
struct Resampler {
    source: Vec<[i16; 2]>,
    position: f64,
    rate: u32,
    pending: Vec<i16>,
    next_index: Option<u64>,
    skipped: u64,
}

impl Resampler {
    fn push(&mut self, audio: Pcm) -> Result<Vec<(Vec<i16>, u16)>, String> {
        if !(1000..=384000).contains(&audio.rate) || !audio.samples.len().is_multiple_of(2) {
            return Err("Invalid WebRTC PCM audio".into());
        }
        if self.rate != audio.rate {
            self.source.clear();
            self.pending.clear();
            self.position = 0.0;
            self.rate = audio.rate;
            self.next_index = None;
        }
        if let Some(expected) = self.next_index {
            let missing = audio
                .sample_index
                .checked_sub(expected)
                .ok_or("WebRTC PCM clock moved backwards")?;
            if missing > 0 {
                let buffered = ((self.source.len() as f64 - self.position).max(0.0) * 48000.0
                    / self.rate as f64)
                    .round() as u64;
                self.skipped = self
                    .skipped
                    .saturating_add(missing.saturating_mul(48000) / self.rate as u64)
                    .saturating_add((self.pending.len() / 2) as u64)
                    .saturating_add(buffered);
                self.source.clear();
                self.pending.clear();
                self.position = 0.0;
            }
        }
        self.next_index = Some(
            audio
                .sample_index
                .checked_add((audio.samples.len() / 2) as u64)
                .ok_or("WebRTC PCM clock overflow")?,
        );
        self.source.extend(
            audio
                .samples
                .chunks_exact(2)
                .map(|sample| [sample[0], sample[1]]),
        );
        let mut packets = Vec::new();
        while self.position + 1.0 < self.source.len() as f64 {
            let index = self.position.floor() as usize;
            let fraction = self.position - index as f64;
            for channel in 0..2 {
                let a = self.source[index][channel] as f64;
                let b = self.source[index + 1][channel] as f64;
                self.pending.push((a + (b - a) * fraction).round() as i16);
            }
            self.position += self.rate as f64 / 48000.0;
            if self.pending.len() == 1920 {
                let dropped = (self.skipped / 960).min(u16::MAX as u64) as u16;
                self.skipped -= dropped as u64 * 960;
                packets.push((std::mem::take(&mut self.pending), dropped));
            }
        }
        let consumed = (self.position.floor() as usize).min(self.source.len().saturating_sub(1));
        self.source.drain(..consumed);
        self.position -= consumed as f64;
        Ok(packets)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn encoded_video_negotiates_and_carries_zero_playout_delay() {
        let config = Config {
            transport: super::super::config::TransportMode::WebRtc,
            network: super::super::config::NetworkMode::Lan,
            bind: std::net::Ipv4Addr::UNSPECIFIED,
            advertised: None,
            port: 0,
            udp_port: 0,
            width: 320,
            fps: 60,
        };
        let rtc = Arc::new(Rtc::new(&config).await.unwrap());
        let mut media = MediaEngine::default();
        media.register_default_codecs().unwrap();
        let uri = HeaderExtension::PlayoutDelay(PlayoutDelayExtension::default()).uri();
        media
            .register_header_extension(
                RTCRtpHeaderExtensionCapability {
                    uri: uri.clone().into_owned(),
                },
                RTPCodecType::Video,
                None,
            )
            .unwrap();
        // The test re-requests a packet it already received; a real lost packet
        // never reaches the receiver's SRTP replay window.
        let mut receiver_settings = SettingEngine::default();
        receiver_settings.disable_srtp_replay_protection(true);
        let receiver = APIBuilder::new()
            .with_media_engine(media)
            .with_setting_engine(receiver_settings)
            .build()
            .new_peer_connection(RTCConfiguration::default())
            .await
            .unwrap();
        for kind in [RTPCodecType::Video, RTPCodecType::Audio] {
            receiver.add_transceiver_from_kind(kind, Some(
                webrtc::rtp_transceiver::RTCRtpTransceiverInit {
                    direction: webrtc::rtp_transceiver::rtp_transceiver_direction::RTCRtpTransceiverDirection::Recvonly,
                    send_encodings: Vec::new(),
                },
            )).await.unwrap();
        }
        let (sender, mut received) = tokio::sync::mpsc::unbounded_channel();
        receiver.on_track(Box::new(move |track, _, _| {
            let sender = sender.clone();
            Box::pin(async move {
                if track.kind() == RTPCodecType::Video {
                    while let Ok((packet, _)) = track.read_rtp().await {
                        if sender.send(packet).is_err() {
                            break;
                        }
                    }
                }
            })
        }));
        let mut gathering = receiver.gathering_complete_promise().await;
        receiver
            .set_local_description(receiver.create_offer(None).await.unwrap())
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), gathering.recv())
            .await
            .unwrap();
        let answer = rtc
            .offer(receiver.local_description().await.unwrap())
            .await
            .unwrap();
        let line = answer
            .sdp
            .lines()
            .find(|line| {
                line.starts_with("a=extmap:")
                    && line.split_whitespace().nth(1) == Some(uri.as_ref())
            })
            .expect("Low-delay extension must be negotiated in the answer");
        let video_pt = answer
            .sdp
            .lines()
            .find_map(|line| line.strip_prefix("m=video "))
            .and_then(|line| line.split_whitespace().nth(2))
            .unwrap();
        assert!(
            answer
                .sdp
                .lines()
                .any(|line| line.trim_end() == format!("a=rtcp-fb:{video_pt} nack")),
            "Generic NACK retransmission must be negotiated for H.264"
        );
        let id = line
            .trim_start_matches("a=extmap:")
            .split([' ', '/'])
            .next()
            .unwrap()
            .parse::<u8>()
            .unwrap();
        receiver.set_remote_description(answer).await.unwrap();
        tokio::time::timeout(Duration::from_secs(5), async {
            while receiver.connection_state() != RTCPeerConnectionState::Connected {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        let encoder_rtc = rtc.clone();
        let handle = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            let mut encoder = Encoder::new(encoder_rtc, 320, 60, handle).unwrap();
            encoder
                .video(Video {
                    frame: crate::emulation::libretro::Frame {
                        pixels: 0xff0000u32.to_ne_bytes().repeat(320 * 240),
                        width: 320,
                        height: 240,
                        pitch: 1280,
                        format: 1,
                    },
                    timestamp: super::super::timestamp(),
                })
                .unwrap();
        })
        .await
        .unwrap();
        let packet = tokio::time::timeout(Duration::from_secs(3), received.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            packet.header.get_extension(id).unwrap().as_ref(),
            &[0, 0, 2]
        );
        let lost = packet.header.sequence_number;
        receiver
            .write_rtcp(&[Box::new(
                webrtc::rtcp::transport_feedbacks::transport_layer_nack::TransportLayerNack {
                    sender_ssrc: 1,
                    media_ssrc: packet.header.ssrc,
                    nacks: vec![
                        webrtc::rtcp::transport_feedbacks::transport_layer_nack::NackPair {
                            packet_id: lost,
                            lost_packets: 0,
                        },
                    ],
                },
            )])
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while received.recv().await.unwrap().header.sequence_number != lost {}
        })
        .await
        .expect("NACKed video packet must be retransmitted");
        receiver.close().await.unwrap();
        rtc.close().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn encoder_never_skips_frames_under_bitrate_pressure() {
        let config = Config {
            transport: super::super::config::TransportMode::WebRtc,
            network: super::super::config::NetworkMode::Lan,
            bind: std::net::Ipv4Addr::UNSPECIFIED,
            advertised: None,
            port: 0,
            udp_port: 0,
            width: 640,
            fps: 60,
        };
        let rtc = Arc::new(Rtc::new(&config).await.unwrap());
        let handle = tokio::runtime::Handle::current();
        let encoder_rtc = rtc.clone();
        let sizes = tokio::task::spawn_blocking(move || {
            let mut encoder = Encoder::new(encoder_rtc, 640, 60, handle).unwrap();
            let mut seed = 0x1234_5678u32;
            (0..40u64)
                .map(|index| {
                    // Full-frame noise far exceeds the 2 Mbit/s per-frame budget.
                    let pixels = (0..640 * 480)
                        .flat_map(|_| {
                            seed ^= seed << 13;
                            seed ^= seed >> 17;
                            seed ^= seed << 5;
                            seed.to_ne_bytes()
                        })
                        .collect();
                    if index == 20 {
                        encoder.rtc.keyframe.store(true, Ordering::Release);
                    }
                    let (bytes, duration) = encoder
                        .encode_video(&Video {
                            frame: crate::emulation::libretro::Frame {
                                pixels,
                                width: 640,
                                height: 480,
                                pitch: 2560,
                                format: 1,
                            },
                            timestamp: 1_000_000 + index * 16,
                        })
                        .unwrap();
                    assert!(index == 0 || duration == Duration::from_millis(16));
                    bytes.len()
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap();
        assert!(
            sizes.iter().all(|&size| size > 0),
            "Encoder skipped frames: {sizes:?}"
        );
        rtc.close().await;
    }

    #[test]
    fn resamples_continuously_and_limits_packet_size() {
        let mut resampler = Resampler::default();
        let mut count = 0;
        for index in 0..60 {
            for (packet, dropped) in resampler
                .push(Pcm {
                    samples: vec![1234; 1470],
                    rate: 44100,
                    timestamp: 0,
                    sample_index: index * 735,
                })
                .unwrap()
            {
                assert_eq!(packet.len(), 1920);
                assert_eq!(dropped, 0);
                assert!(packet.iter().all(|&sample| sample == 1234));
                count += packet.len() / 2;
            }
            assert!(resampler.source.len() <= 2);
            assert!(resampler.pending.len() < 1920);
        }
        assert!((47040..=48000).contains(&count));
    }

    #[test]
    fn dropped_audio_advances_rtp_clock_without_replaying_old_pcm() {
        let mut resampler = Resampler::default();
        resampler
            .push(Pcm {
                samples: vec![111; 960],
                rate: 48000,
                timestamp: 0,
                sample_index: 0,
            })
            .unwrap();
        let packets = resampler
            .push(Pcm {
                samples: vec![222; 3840],
                rate: 48000,
                timestamp: 0,
                sample_index: 2880,
            })
            .unwrap();
        assert_eq!(packets[0].1, 3);
        assert!(packets[0].0.iter().all(|&sample| sample == 222));
        assert!(resampler.skipped < 960);
    }
}
