//! The WireGuard file that leads home from elsewhere. It is only read: nothing in it is ever run,
//! and Windows gets no new network.

use std::{net::Ipv4Addr, str::FromStr};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::{store, Result};

/// What may be written in the open.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outside {
    /// The box or the server that answers from the Internet.
    pub endpoint: String,
    pub peer: String,
    /// The address of this PC in that network.
    pub address: Ipv4Addr,
    /// The address of the Mac seen from that network.
    pub target: Ipv4Addr,
}

impl Outside {
    pub fn valid(&self) -> bool {
        is_endpoint(&self.endpoint)
            && is_key(&self.peer)
            && store::is_near(self.address)
            && store::is_near(self.target)
            && self.address != self.target
    }
}

/// What must stay in the safe of Windows.
#[derive(Serialize, Deserialize)]
pub struct Keys {
    pub key: String,
    pub psk: String,
}

impl Keys {
    pub fn to_bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        Ok(Zeroizing::new(
            serde_json::to_vec(self).map_err(|_| "vault")?,
        ))
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        serde_json::from_slice(bytes).map_err(|_| "vault")
    }
}

impl Drop for Keys {
    fn drop(&mut self) {
        self.key.zeroize();
        self.psk.zeroize();
    }
}

struct Network(Ipv4Addr, u32);

impl Network {
    fn holds(&self, ip: Ipv4Addr) -> bool {
        (u32::from(self.0) ^ u32::from(ip)).leading_zeros() >= self.1
    }
}

/// A file the user chose, until the address of the Mac is known.
pub struct Config {
    pub endpoint: String,
    peer: String,
    address: Ipv4Addr,
    networks: Vec<Network>,
    keys: Keys,
}

impl Config {
    pub fn parse(text: &str) -> Result<Self> {
        let mut section = "";
        let (mut key, mut psk, mut peer, mut endpoint) = (None, None, None, None);
        let (mut addresses, mut networks) = (Vec::new(), Vec::new());
        for line in text.trim_start_matches('\u{feff}').lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') {
                section = match (section, line) {
                    ("", "[Interface]") => "here",
                    ("here", "[Peer]") => "there",
                    // Several peers: no way to tell which one leads to the Mac.
                    _ => return Err("config"),
                };
                continue;
            }
            let (name, value) = line.split_once('=').ok_or("config")?;
            let value = value.trim();
            match (section, name.trim()) {
                ("here", "Address") => networks_of(value, &mut addresses)?,
                ("there", "AllowedIPs") => networks_of(value, &mut networks)?,
                ("here", "PrivateKey") if key.is_none() => key = Some(value),
                ("there", "PublicKey") if peer.is_none() => peer = Some(value),
                ("there", "PresharedKey") if psk.is_none() => psk = Some(value),
                ("there", "Endpoint") if endpoint.is_none() => endpoint = Some(value),
                ("here", "DNS" | "MTU" | "ListenPort" | "Table" | "SaveConfig" | "FwMark")
                | ("there", "PersistentKeepalive") => {}
                // Among others, the commands `PostUp` and `PostDown`.
                _ => return Err("config"),
            }
        }
        let key = key.filter(|key| is_key(key)).ok_or("config")?;
        let peer = peer.filter(|peer| is_key(peer)).ok_or("config")?;
        let endpoint = endpoint.filter(|e| is_endpoint(e)).ok_or("config")?;
        if psk.is_some_and(|psk| !is_key(psk)) || networks.is_empty() {
            return Err("config");
        }
        let address = addresses
            .iter()
            .map(|network| network.0)
            .find(|ip| store::is_near(*ip))
            .ok_or("config")?;
        Ok(Self {
            endpoint: endpoint.into(),
            peer: peer.into(),
            address,
            networks,
            keys: Keys {
                key: key.into(),
                psk: psk.unwrap_or("").into(),
            },
        })
    }

    /// The Mac when the file leads to a single machine, else the address it has at home when the
    /// file leads there.
    pub fn guess(&self, home: &str) -> Option<Ipv4Addr> {
        if let [Network(ip, 32)] = self.networks[..] {
            return (store::is_near(ip) && ip != self.address).then_some(ip);
        }
        let home = home.parse().ok()?;
        self.leads_to(home).then_some(home)
    }

    fn leads_to(&self, ip: Ipv4Addr) -> bool {
        store::is_near(ip)
            && ip != self.address
            && self.networks.iter().any(|network| network.holds(ip))
    }

    pub fn to(&self, target: &str) -> Result<(Outside, &Keys)> {
        let target = target.trim().parse().map_err(|_| "outside-address")?;
        if !self.leads_to(target) {
            return Err("outside-address");
        }
        let outside = Outside {
            endpoint: self.endpoint.clone(),
            peer: self.peer.clone(),
            address: self.address,
            target,
        };
        Ok((outside, &self.keys))
    }
}

/// The IPv6 ones are left out: the Mac is reached through IPv4.
fn networks_of(value: &str, networks: &mut Vec<Network>) -> Result<()> {
    for part in value.split(',') {
        let part = part.trim();
        let (ip, bits) = part.split_once('/').unwrap_or((part, "32"));
        if ip.contains(':') {
            continue;
        }
        let ip = Ipv4Addr::from_str(ip).map_err(|_| "config")?;
        let bits = bits.parse().ok().filter(|bits| *bits <= 32);
        networks.push(Network(ip, bits.ok_or("config")?));
    }
    Ok(())
}

fn is_key(text: &str) -> bool {
    let bytes = Zeroizing::new(STANDARD.decode(text).unwrap_or_default());
    text.len() == 44 && bytes.len() == 32 && bytes.iter().any(|b| *b != 0)
}

fn is_endpoint(text: &str) -> bool {
    text.rsplit_once(':').is_some_and(|(host, port)| {
        !host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-:[]".contains(&b))
            && port.parse::<u16>().is_ok_and(|port| port != 0)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> String {
        let key = |byte| STANDARD.encode([byte; 32]);
        format!(
            "[Interface]\nAddress = 10.1.0.2/32, fd00::4/128\nPrivateKey = {}\nDNS = 10.1.0.1\n\n\
             [Peer] \nPublicKey = {}\nPresharedKey = {}\nEndpoint = example.org:4123\n\
             AllowedIPs = 10.1.0.0/24, ::/0 # home\n",
            key(3),
            key(4),
            key(5)
        )
    }

    #[test]
    fn a_file_leads_only_where_it_says() {
        let config = Config::parse(&file()).unwrap();
        assert_eq!(config.guess("10.1.0.9"), Some(Ipv4Addr::new(10, 1, 0, 9)));
        assert_eq!(config.guess("192.168.1.20"), None);
        assert_eq!(config.guess("mac.local"), None);
        let (outside, keys) = config.to(" 10.1.0.9 ").unwrap();
        assert!(outside.valid());
        assert_eq!(keys.key, STANDARD.encode([3; 32]));
        assert_eq!(keys.psk, STANDARD.encode([5; 32]));
        for elsewhere in ["10.1.1.9", "10.1.0.2", "", "example.org"] {
            assert!(matches!(config.to(elsewhere), Err("outside-address")));
        }
        let single = file().replace("10.1.0.0/24, ::/0", "10.1.0.7/32");
        let single = Config::parse(&single).unwrap();
        assert_eq!(single.guess("nothing"), Some(Ipv4Addr::new(10, 1, 0, 7)));
    }

    #[test]
    fn what_may_be_shown_has_no_secret() {
        let config = Config::parse(&file()).unwrap();
        let (outside, keys) = config.to("10.1.0.9").unwrap();
        let shown = serde_json::to_string(&outside).unwrap();
        assert!(!shown.contains(&keys.key) && !shown.contains(&keys.psk));
        let kept = Keys::from_bytes(&keys.to_bytes().unwrap()).unwrap();
        assert_eq!((&kept.key, &kept.psk), (&keys.key, &keys.psk));
    }

    #[test]
    fn a_file_with_commands_or_several_peers_is_refused() {
        for bad in [
            file().replace("DNS =", "PostUp ="),
            file() + "[Peer]\n",
            file().replace("PrivateKey", "Nothing"),
            file().replace(":4123", ""),
            file().replace("10.1.0.2/32", "8.8.8.8/32"),
            file().replace("/24", "/33"),
            file().replace("Endpoint", "PublicKey"),
            String::new(),
        ] {
            assert!(Config::parse(&bad).is_err(), "{bad}");
        }
    }
}
