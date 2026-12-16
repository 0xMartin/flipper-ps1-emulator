//! Validated remote-screen settings and mode selection.

use std::net::Ipv4Addr;

/// Maximum concurrent remote viewers (WebSocket or WebRTC), fixed at build time
/// by `PS1_CAST_MAX_VIEWERS` (1..=8, default 2). An invalid value fails the build.
pub const MAX_VIEWERS: usize = match option_env!("PS1_CAST_MAX_VIEWERS") {
    Some(value) => parse_max_viewers(value),
    None => 2,
};

/// Parses a build-time viewer limit; `value` must be a decimal number in 1..=8.
const fn parse_max_viewers(value: &str) -> usize {
    let bytes = value.as_bytes();
    assert!(!bytes.is_empty(), "PS1_CAST_MAX_VIEWERS must be a number");
    let mut result = 0;
    let mut index = 0;
    while index < bytes.len() {
        assert!(
            bytes[index].is_ascii_digit() && result <= 8,
            "PS1_CAST_MAX_VIEWERS must be a number between 1 and 8"
        );
        result = result * 10 + (bytes[index] - b'0') as usize;
        index += 1;
    }
    assert!(
        result >= 1 && result <= 8,
        "PS1_CAST_MAX_VIEWERS must be between 1 and 8"
    );
    result
}

/// Browser media transport selected on the device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransportMode {
    WebSocket,
    WebRtc,
}

/// Defaults to WebRTC when built in, otherwise to the always-available WebSocket.
impl Default for TransportMode {
    fn default() -> Self {
        if cfg!(feature = "cast-webrtc") {
            Self::WebRtc
        } else {
            Self::WebSocket
        }
    }
}

impl TransportMode {
    /// Returns the menu label for this transport.
    pub fn label(self) -> &'static str {
        match self {
            Self::WebSocket => "WebSocket",
            Self::WebRtc => "WebRTC",
        }
    }
}

/// Network ownership selected on the device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetworkMode {
    #[default]
    Lan,
    HostAp,
}

impl NetworkMode {
    /// Returns the menu label for this network.
    pub fn label(self) -> &'static str {
        match self {
            Self::Lan => "LAN",
            Self::HostAp => "Host AP",
        }
    }
}

/// Remote rendering presets supported by the PS1 frontend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ResolutionPreset {
    #[default]
    Native,
    Enhanced,
}

impl ResolutionPreset {
    /// Returns the setup-menu label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => "Native",
            Self::Enhanced => "2x Enhanced",
        }
    }

    /// Returns the encoding width limit, without upscaling core output.
    fn max_width(self) -> u32 {
        match self {
            Self::Native => 640,
            Self::Enhanced => 1280,
        }
    }
}

/// Per-session bind, advertised address, and encoding limits.
#[derive(Clone, Debug)]
pub struct Config {
    pub transport: TransportMode,
    pub network: NetworkMode,
    pub bind: Ipv4Addr,
    pub advertised: Option<Ipv4Addr>,
    pub port: u16,
    pub udp_port: u16,
    pub width: u32,
    pub fps: u32,
}

impl Config {
    /// Reads overrides for `transport` and `network`, using `resolution` for the width limit.
    pub fn from_env(
        transport: TransportMode,
        network: NetworkMode,
        resolution: ResolutionPreset,
    ) -> Result<Self, String> {
        Self::read(transport, network, resolution, |name| {
            std::env::var(name).ok()
        })
    }

    fn read(
        transport: TransportMode,
        network: NetworkMode,
        resolution: ResolutionPreset,
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let number = |name: &str, default: u32, min: u32, max: u32| {
            let value = match get(name) {
                Some(value) => value
                    .parse::<u32>()
                    .map_err(|_| format!("Invalid {name}"))?,
                None => default,
            };
            if !(min..=max).contains(&value) {
                return Err(format!("{name} must be between {min} and {max}"));
            }
            Ok(value)
        };
        let address = |name: &str| {
            get(name)
                .map(|value| {
                    value
                        .parse::<Ipv4Addr>()
                        .map_err(|_| format!("Invalid {name}"))
                })
                .transpose()
        };
        let advertised = address("PS1_CAST_ADVERTISE_IP")?;
        if advertised
            .is_some_and(|ip| ip.is_unspecified() || ip.is_multicast() || ip.is_broadcast())
        {
            return Err("PS1_CAST_ADVERTISE_IP must be a reachable unicast IPv4 address".into());
        }
        Ok(Self {
            transport,
            network,
            bind: address("PS1_CAST_BIND")?.unwrap_or(Ipv4Addr::UNSPECIFIED),
            advertised,
            port: number("PS1_CAST_PORT", 18900, 1, 65535)? as u16,
            udp_port: number("PS1_CAST_UDP_PORT", 18901, 1, 65535)? as u16,
            width: number("PS1_CAST_WIDTH", resolution.max_width(), 160, 1280)? & !1,
            fps: number("PS1_CAST_FPS", 60, 1, 60)?,
        })
    }
}

/// Formats an IPv4 viewer URL without guessing a routable address.
pub fn viewer_url(ip: Ipv4Addr, port: u16) -> String {
    format!("http://{ip}:{port}/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_defaults_and_overrides_are_explicit() {
        let defaults = Config::read(
            TransportMode::default(),
            NetworkMode::default(),
            ResolutionPreset::Native,
            |_| None,
        )
        .unwrap();
        let expected = if cfg!(feature = "cast-webrtc") {
            TransportMode::WebRtc
        } else {
            TransportMode::WebSocket
        };
        assert_eq!(defaults.transport, expected);
        assert_eq!(defaults.network, NetworkMode::Lan);
        let overrides = Config::read(
            TransportMode::WebRtc,
            NetworkMode::HostAp,
            ResolutionPreset::Enhanced,
            |name| match name {
                "PS1_CAST_PORT" => Some("19000".into()),
                "PS1_CAST_WIDTH" => Some("321".into()),
                "PS1_CAST_ADVERTISE_IP" => Some("192.168.1.8".into()),
                _ => None,
            },
        )
        .unwrap();
        assert_eq!(overrides.port, 19000);
        assert_eq!(overrides.width, 320);
        assert_eq!(overrides.transport, TransportMode::WebRtc);
        assert_eq!(overrides.network, NetworkMode::HostAp);
        assert_eq!(
            viewer_url(overrides.advertised.unwrap(), overrides.port),
            "http://192.168.1.8:19000/"
        );
        for (name, value) in [
            ("PS1_CAST_PORT", "0"),
            ("PS1_CAST_FPS", "61"),
            ("PS1_CAST_BIND", "bad"),
            ("PS1_CAST_ADVERTISE_IP", "0.0.0.0"),
        ] {
            assert!(
                Config::read(
                    TransportMode::default(),
                    NetworkMode::default(),
                    ResolutionPreset::Enhanced,
                    |key| (key == name).then(|| value.into())
                )
                .is_err()
            );
        }
        let enhanced = Config::read(
            TransportMode::WebSocket,
            NetworkMode::Lan,
            ResolutionPreset::Enhanced,
            |_| None,
        )
        .unwrap();
        assert_eq!((defaults.width, enhanced.width), (640, 1280));
    }
}
