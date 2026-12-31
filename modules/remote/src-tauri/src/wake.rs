//! Wakes a Mac that sleeps, with the packet its network card listens for.

use std::net::{Ipv4Addr, UdpSocket};

use serde::{Deserialize, Serialize};

use crate::{store, Result};

/// Read on the Mac while it was awake.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wake {
    pub card: [u8; 6],
    pub broadcast: Ipv4Addr,
}

impl Wake {
    /// `a4:83:e7:00:11:22 192.168.1.255`
    pub fn parse(text: &str) -> Option<Self> {
        let (card, broadcast) = text.split_once(' ')?;
        let mut bytes = [0; 6];
        let mut parts = card.split(':');
        for byte in &mut bytes {
            *byte = u8::from_str_radix(parts.next()?, 16).ok()?;
        }
        let found = Self {
            card: bytes,
            broadcast: broadcast.parse().ok()?,
        };
        (parts.next().is_none() && found.packet().is_ok()).then_some(found)
    }

    fn packet(&self) -> Result<[u8; 102]> {
        // The address of one card, not of a group.
        if self.card == [0; 6] || self.card[0] & 1 != 0 || !store::is_near(self.broadcast) {
            return Err("wake");
        }
        let mut packet = [0xff; 102];
        for copy in packet[6..].as_chunks_mut::<6>().0 {
            *copy = self.card;
        }
        Ok(packet)
    }

    /// Nothing answers it. Only the next connection tells whether the Mac woke up.
    pub fn send(&self) -> Result<()> {
        let packet = self.packet()?;
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|_| "wake-network")?;
        socket.set_broadcast(true).map_err(|_| "wake-network")?;
        socket
            .send_to(&packet, (self.broadcast, 9))
            .map_err(|_| "wake-network")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packet_repeats_the_card() {
        let wake = Wake::parse("02:ab:0:0:1:2a 192.168.1.255").unwrap();
        let packet = wake.packet().unwrap();
        assert_eq!(packet[..6], [0xff; 6]);
        assert_eq!(packet[6..], [2, 0xab, 0, 0, 1, 0x2a].repeat(16));
    }

    #[test]
    fn only_one_card_of_the_home_network_is_woken() {
        for bad in [
            "",
            "02:ab:00:00:01 192.168.1.255",
            "02:ab:00:00:01:02:03 192.168.1.255",
            "ff:ff:ff:ff:ff:ff 192.168.1.255",
            "00:00:00:00:00:00 192.168.1.255",
            "02:ab:00:00:01:02 8.8.8.8",
            "02:ab:00:00:01:02",
        ] {
            assert_eq!(Wake::parse(bad), None, "{bad}");
        }
    }
}
