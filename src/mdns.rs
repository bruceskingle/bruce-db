//! Advertising a Node, and finding the Nodes and the machines waiting to join, on the local network, by DNS-SD over
//! mDNS (domains.md Section 2.7), on a computer (the `mdns` feature), with mdns-sd. A device's firmware advertises with
//! its platform's own responder, under the same service type and TXT record.
//!
//! The service is `_bruce-db._tcp`, at the port the Node's HTTP server listens on. Its TXT record says `state=waiting`
//! and `name=<the name it would be known by>` while the machine waits to join, and `state=joined`, `name` and
//! `domain=<Domain ID>` once it has. Nothing in it is trusted: what the Owner checks is the code, made from the public
//! key the machine gives over the connection.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use bruce_graphql::bruce_id::BruceId;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};

/// The DNS-SD service type of a bruce-db Node, waiting to join or joined, as mDNS names it.
pub const SERVICE_TYPE: &str = "_bruce-db._tcp.local.";

/// What a machine advertises of itself.
#[derive(Debug, Clone, PartialEq)]
pub enum Advertised {
    /// Waiting to join a Domain, by the name it would be known by.
    Waiting { name: String },
    /// A Node of the Domain given, by its name.
    Joined { name: String, domain: BruceId },
}

impl Advertised {
    fn properties(&self) -> HashMap<String, String> {
        let mut properties = HashMap::new();
        match self {
            Advertised::Waiting { name } => {
                properties.insert("state".to_string(), "waiting".to_string());
                properties.insert("name".to_string(), name.clone());
            }
            Advertised::Joined { name, domain } => {
                properties.insert("state".to_string(), "joined".to_string());
                properties.insert("name".to_string(), name.clone());
                properties.insert("domain".to_string(), domain.canonical());
            }
        }
        properties
    }
}

/// A machine's advertisement on the local network, which it changes when it joins, and which ends when dropped.
pub struct Advertiser {
    daemon: ServiceDaemon,
    instance: String,
    port: u16,
    fullname: Option<String>,
}

impl Advertiser {
    /// An advertiser for the machine, by an instance name unique on the network, such as its name and a few random
    /// characters, for the port its HTTP server listens on; it advertises nothing until told what.
    pub fn new(instance: &str, port: u16) -> anyhow::Result<Advertiser> {
        let daemon = ServiceDaemon::new().map_err(|error| anyhow!("Unable to start mDNS: {error}"))?;
        Ok(Advertiser {
            daemon,
            instance: instance.to_string(),
            port,
            fullname: None,
        })
    }

    /// Advertises what is given, in place of what was advertised before.
    pub fn advertise(&mut self, what: &Advertised) -> anyhow::Result<()> {
        if let Some(fullname) = self.fullname.take() {
            let _ = self.daemon.unregister(&fullname);
        }
        let host: String = self
            .instance
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let info = ServiceInfo::new(
            SERVICE_TYPE,
            &self.instance,
            &format!("{host}.local."),
            "",
            self.port,
            what.properties(),
        )
        .map_err(|error| anyhow!("Unable to describe the service to advertise: {error}"))?
        .enable_addr_auto();
        self.fullname = Some(info.get_fullname().to_string());
        self.daemon
            .register(info)
            .map_err(|error| anyhow!("Unable to advertise by mDNS: {error}"))
    }
}

impl Drop for Advertiser {
    fn drop(&mut self) {
        if let Some(fullname) = self.fullname.take() {
            let _ = self.daemon.unregister(&fullname);
        }
        let _ = self.daemon.shutdown();
    }
}

/// A machine found on the local network.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    /// Its instance name, unique on the network.
    pub instance: String,
    /// The name it gives.
    pub name: String,
    /// Waiting to join, or a Node of the Domain it names.
    pub domain: Option<BruceId>,
    /// The base of its HTTP address, e.g. `http://192.168.4.84:8080`.
    pub url: String,
}

impl Found {
    /// Whether it is waiting to join a Domain.
    pub fn is_waiting(&self) -> bool {
        self.domain.is_none()
    }
}

/// The bruce-db machines which answer on the local network within the time given, waiting to join or joined, each
/// once, in the order of their names.
pub fn browse(wait: Duration) -> anyhow::Result<Vec<Found>> {
    let daemon = ServiceDaemon::new().map_err(|error| anyhow!("Unable to start mDNS: {error}"))?;
    let events = daemon
        .browse(SERVICE_TYPE)
        .map_err(|error| anyhow!("Unable to browse by mDNS: {error}"))?;
    let deadline = Instant::now() + wait;
    let mut found: HashMap<String, Found> = HashMap::new();
    while let Some(left) = deadline.checked_duration_since(Instant::now()) {
        let Ok(event) = events.recv_timeout(left) else {
            break;
        };
        match event {
            ServiceEvent::ServiceResolved(service) => {
                let Some(address) = service.get_addresses_v4().into_iter().next() else {
                    continue;
                };
                let domain = service
                    .get_property_val_str("domain")
                    .and_then(|domain| BruceId::parse_str(domain).ok());
                let waiting = service.get_property_val_str("state") == Some("waiting");
                if !waiting && domain.is_none() {
                    continue;
                }
                let instance = service
                    .get_fullname()
                    .strip_suffix(&format!(".{SERVICE_TYPE}"))
                    .unwrap_or(service.get_fullname())
                    .replace("\\.", ".");
                found.insert(
                    service.get_fullname().to_string(),
                    Found {
                        name: service.get_property_val_str("name").unwrap_or(&instance).to_string(),
                        instance,
                        domain,
                        url: format!("http://{address}:{}", service.get_port()),
                    },
                );
            }
            ServiceEvent::ServiceRemoved(_, fullname) => {
                found.remove(&fullname);
            }
            _ => {}
        }
    }
    let _ = daemon.shutdown();
    let mut found: Vec<Found> = found.into_values().collect();
    found.sort_by(|a, b| a.name.cmp(&b.name).then(a.url.cmp(&b.url)));
    Ok(found)
}

/// An instance name for a machine: its name and four random characters, so that two machines given one name differ.
pub fn instance_name(name: &str) -> anyhow::Result<String> {
    let mut random = [0u8; 4];
    getrandom::getrandom(&mut random).map_err(|error| anyhow!("Unable to get randomness: {error}"))?;
    let alphabet = crate::owned::CANONICAL;
    let suffix: String = random
        .iter()
        .map(|byte| alphabet[usize::from(byte % 32)] as char)
        .collect();
    Ok(format!("{name} {suffix}"))
}
