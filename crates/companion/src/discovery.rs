//! Finds the Apple TVs on the local network.

use std::{
    fmt,
    net::{SocketAddr, SocketAddrV6},
    thread,
};

use mdns_sd::{ResolvedService, ScopedIp, ServiceDaemon, ServiceEvent, instance_name_unescaped};
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};

use crate::error::{Error, Result};

/// The service every Companion Link device advertises.
const SERVICE_TYPE: &str = "_companion-link._tcp.local.";
/// The property that holds the hardware model.
const MODEL_PROPERTY: &str = "rpMd";
/// The property that holds the capabilities.
const FLAGS_PROPERTY: &str = "rpFl";
/// The start of every Apple TV's hardware model.
const APPLE_TV_PREFIX: &str = "AppleTV";
/// The capability of pairing with a code.
const FLAG_CODE_PAIRING: u64 = 0x4000;
/// The restriction to members of the device's home.
const FLAG_HOME_ONLY: u64 = 0x04;

/// The name of an Apple TV, which is unique on its network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct DeviceName(String);

impl From<&str> for DeviceName {
    fn from(name: &str) -> Self {
        Self(name.to_owned())
    }
}

impl fmt::Display for DeviceName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Whether an Apple TV accepts new remotes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingSupport {
    /// The Apple TV pairs with anyone who can read its screen.
    Available,
    /// The Apple TV's settings only let members of its home pair.
    Restricted,
}

/// An Apple TV on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// The name its owner gave it.
    pub name: DeviceName,
    /// The product name of its model.
    pub model: &'static str,
    /// Where to connect to it, in order of preference.
    pub addresses: Vec<SocketAddr>,
    /// Whether it accepts new remotes.
    pub pairing: PairingSupport,
}

impl Device {
    /// Interprets an advertised service, unless it belongs to another kind of device.
    fn from_service(service: &ResolvedService) -> Option<Self> {
        let model = service.get_property_val_str(MODEL_PROPERTY)?;
        if !model.starts_with(APPLE_TV_PREFIX) {
            return None;
        }
        let flags = service
            .get_property_val_str(FLAGS_PROPERTY)
            .and_then(|flags| u64::from_str_radix(flags.trim_start_matches("0x"), 16).ok())
            .unwrap_or(FLAG_CODE_PAIRING);
        let pairing = if flags & FLAG_HOME_ONLY == 0 && flags & FLAG_CODE_PAIRING != 0 {
            PairingSupport::Available
        } else {
            PairingSupport::Restricted
        };
        let mut addresses: Vec<SocketAddr> = service
            .get_addresses()
            .iter()
            .map(|address| socket_address(address, service.get_port()))
            .collect();
        addresses.sort();
        Some(Self {
            name: instance_name_unescaped(service.get_fullname())
                .as_str()
                .into(),
            model: product_name(model),
            addresses,
            pairing,
        })
    }
}

/// Combines an address and a port. IPv6 addresses of the local link need the network interface.
fn socket_address(address: &ScopedIp, port: u16) -> SocketAddr {
    match address {
        ScopedIp::V6(address) => {
            SocketAddrV6::new(*address.addr(), port, 0, address.scope_id().index).into()
        }
        _ => SocketAddr::new(address.to_ip_addr(), port),
    }
}

/// Returns the name a model is sold under.
fn product_name(model: &str) -> &'static str {
    match model {
        "AppleTV5,3" => "Apple TV HD",
        "AppleTV6,2" => "Apple TV 4K",
        "AppleTV11,1" => "Apple TV 4K (2nd generation)",
        "AppleTV14,1" => "Apple TV 4K (3rd generation)",
        _ => "Apple TV",
    }
}

/// A change to the Apple TVs on the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryEvent {
    /// An Apple TV appeared, or its details changed.
    Found(Device),
    /// An Apple TV left the network.
    Lost(DeviceName),
}

/// A search for Apple TVs. It ends when it is dropped.
pub struct Discovery {
    /// Queries the network.
    daemon: ServiceDaemon,
}

impl Discovery {
    /// Starts searching. `on_event` runs on another thread for every change.
    pub fn start(on_event: impl Fn(DiscoveryEvent) + Send + 'static) -> Result<Self> {
        let failed = |error: mdns_sd::Error| Error::Discovery(error.to_string());
        let daemon = ServiceDaemon::new().map_err(failed)?;
        let events = daemon.browse(SERVICE_TYPE).map_err(failed)?;
        thread::spawn(move || {
            for event in events {
                match event {
                    ServiceEvent::ServiceResolved(service) => {
                        if let Some(device) = Device::from_service(&service) {
                            debug!(?device, "found");
                            on_event(DiscoveryEvent::Found(device));
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, name) => {
                        let name = instance_name_unescaped(&name);
                        debug!(name, "lost");
                        on_event(DiscoveryEvent::Lost(name.as_str().into()));
                    }
                    _ => {}
                }
            }
        });
        Ok(Self { daemon })
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        if let Err(error) = self.daemon.shutdown() {
            warn!(%error, "discovery didn't stop");
        }
    }
}

#[cfg(test)]
mod tests {
    use mdns_sd::ServiceInfo;

    use super::*;

    /// Interprets a service with the given model and flags.
    fn device(model: &str, flags: &str) -> Option<Device> {
        let properties = [(MODEL_PROPERTY, model), (FLAGS_PROPERTY, flags)];
        let service = ServiceInfo::new(
            SERVICE_TYPE,
            "Living Room",
            "living-room.local.",
            "192.0.2.7,fe80::1",
            49152,
            &properties[..],
        )
        .unwrap();
        Device::from_service(&service.as_resolved_service())
    }

    #[test]
    fn apple_tvs_are_described() {
        let device = device("AppleTV14,1", "0x36782").unwrap();
        assert_eq!(device.name, "Living Room".into());
        assert_eq!(device.model, "Apple TV 4K (3rd generation)");
        assert_eq!(device.pairing, PairingSupport::Available);
        assert_eq!(device.addresses.len(), 2);
        assert_eq!(device.addresses[0], "192.0.2.7:49152".parse().unwrap());
    }

    #[test]
    fn restricted_apple_tvs_are_marked() {
        for flags in ["0x36786", "0x627B6", "0x62792"] {
            let device = device("AppleTV11,1", flags).unwrap();
            assert_eq!(device.pairing, PairingSupport::Restricted, "{flags}");
        }
    }

    #[test]
    fn other_devices_are_skipped() {
        for model in ["MacBookPro18,1", "AudioAccessory5,1", "iPad13,4"] {
            assert_eq!(device(model, "0x36782"), None, "{model}");
        }
    }
}
