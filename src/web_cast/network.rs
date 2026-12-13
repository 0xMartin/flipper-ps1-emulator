//! LAN discovery and exclusively owned NetworkManager hotspot lifecycle.

use super::config::{Config, NetworkMode};
use std::net::Ipv4Addr;
use std::process::Command;

/// An optional hotspot connection that this session alone owns.
pub struct Network {
    connection: Option<String>,
}

impl Network {
    /// Prepares `config.network` without changing existing connection profiles.
    pub fn start(config: &Config) -> Result<Self, String> {
        if config.network == NetworkMode::Lan {
            return Ok(Self { connection: None });
        }
        if !cfg!(target_os = "linux") || std::path::Path::new("/.dockerenv").exists() {
            return Err("Host AP requires a Linux host with Wi-Fi and NetworkManager; unavailable in Docker/preview".into());
        }
        let required = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("Host AP requires {name}"))
        };
        let interface = required("PS1_CAST_AP_INTERFACE")?;
        let ssid = required("PS1_CAST_AP_SSID")?;
        let password = required("PS1_CAST_AP_PASSWORD")?;
        if ssid.len() > 32 || !(8..=63).contains(&password.len()) || !password.is_ascii() {
            return Err(
                "Host AP requires an SSID of 1-32 bytes and an ASCII WPA2 password of 8-63 bytes"
                    .into(),
            );
        }
        let connection = format!("ps1-cast-{}-{}", std::process::id(), super::timestamp());
        let mut network = Self {
            connection: Some(connection.clone()),
        };
        let result = nmcli(&[
            "connection",
            "add",
            "type",
            "wifi",
            "ifname",
            &interface,
            "con-name",
            &connection,
            "ssid",
            &ssid,
            "connection.autoconnect",
            "no",
            "802-11-wireless.mode",
            "ap",
            "ipv4.method",
            "shared",
            "ipv6.method",
            "disabled",
            "802-11-wireless-security.key-mgmt",
            "wpa-psk",
            "802-11-wireless-security.proto",
            "rsn",
            "802-11-wireless-security.psk",
            &password,
        ]);
        if let Err(error) = result {
            if let Err(cleanup) = network.stop() {
                eprintln!("Host AP startup cleanup failed: {cleanup}");
            }
            return Err(error);
        }
        nmcli(&[
            "--wait",
            "15",
            "connection",
            "up",
            "id",
            &connection,
            "ifname",
            &interface,
        ])?;
        Ok(network)
    }

    /// Deletes only the temporary connection created by this session.
    pub fn stop(&mut self) -> Result<(), String> {
        if let Some(connection) = self.connection.as_ref() {
            nmcli(&["--wait", "10", "connection", "delete", connection])?;
            self.connection = None;
        }
        Ok(())
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("Host AP teardown failed: {error}");
        }
    }
}

fn nmcli(args: &[&str]) -> Result<(), String> {
    let result = Command::new("nmcli")
        .args(args)
        .output()
        .map_err(|error| format!("NetworkManager unavailable: {error}"))?;
    if !result.status.success() {
        // Do not echo arguments: the hotspot password is sensitive.
        return Err(format!(
            "Host AP NetworkManager operation failed ({}); check Wi-Fi AP support and NetworkManager authorization",
            result.status
        ));
    }
    Ok(())
}

/// Lists non-loopback unicast IPv4 addresses, respecting a specific bind address.
pub fn lan_addresses(bind: Ipv4Addr) -> Result<Vec<Ipv4Addr>, String> {
    let interfaces = if_addrs::get_if_addrs()
        .map_err(|error| format!("Cannot enumerate LAN interfaces: {error}"))?;
    let mut addresses: Vec<_> = interfaces
        .into_iter()
        .filter_map(|interface| match interface.ip() {
            std::net::IpAddr::V4(ip) if usable(ip) && (bind.is_unspecified() || bind == ip) => {
                Some(ip)
            }
            _ => None,
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    Ok(addresses)
}

fn usable(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_unreachable_advertisements() {
        for ip in [
            Ipv4Addr::LOCALHOST,
            Ipv4Addr::UNSPECIFIED,
            Ipv4Addr::BROADCAST,
            Ipv4Addr::new(224, 0, 0, 1),
        ] {
            assert!(!usable(ip));
        }
        assert!(usable(Ipv4Addr::new(192, 168, 1, 2)));
    }

    #[test]
    fn host_ap_does_not_escalate_privileges_in_preview() {
        if !cfg!(target_os = "linux") || std::path::Path::new("/.dockerenv").exists() {
            let config = Config::from_env(
                super::super::config::TransportMode::WebSocket,
                NetworkMode::HostAp,
                super::super::config::ResolutionPreset::Native,
            )
            .unwrap();
            let error = Network::start(&config).err().unwrap();
            assert!(error.contains("unavailable in Docker/preview"));
        }
    }
}
