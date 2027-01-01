//! Wake-on-LAN: the packet, who it goes to, and how a computer learns another's adapters
//! (`protocol/wake.rs` has the messages, docs/MULTI-MACHINE.md the whole of it).

use std::io;
use std::net::{Ipv4Addr, SocketAddrV4};
use std::time::Duration;

use futures_util::StreamExt as _;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use tokio::net::UdpSocket;
use tokio_tungstenite::tungstenite::Message;

use crate::protocol::{
    ClientEnvelope, ClientMessage, MAX_WAKE_ADAPTERS, MAX_WAKE_ROUTES, ServerEnvelope,
    ServerMessage, WakeAdapter, WakePeer,
};

/// The discard port, where Wake-on-LAN packets go by custom: the sleeping adapter reads the
/// packet wherever it's sent, and nothing answers there.
pub const WAKE_PORT: u16 = 9;
/// How often the packet is sent each time (UDP may drop one), and how far apart.
const TIMES: usize = 3;
const APART: Duration = Duration::from_millis(100);
/// How long a computer being met has to answer.
const MEET_WAIT: Duration = Duration::from_secs(3);

/// An adapter's hardware address. Only one that names a single adapter reads as one: not all
/// zeros, nor a multicast or broadcast address, nor what Apple's systems tell an app in place of
/// the real one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Mac(pub [u8; 6]);

impl Mac {
    pub fn parse(text: &str) -> Option<Self> {
        let mut out = [0u8; 6];
        let mut parts = text.trim().split([':', '-']);
        for byte in &mut out {
            let part = parts.next()?;
            if part.is_empty() || part.len() > 2 {
                return None;
            }
            *byte = u8::from_str_radix(part, 16).ok()?;
        }
        if parts.next().is_some() {
            return None;
        }
        Self::new(out)
    }

    pub fn new(bytes: [u8; 6]) -> Option<Self> {
        const HIDDEN: [u8; 6] = [2, 0, 0, 0, 0, 0];
        (bytes != [0; 6] && bytes != HIDDEN && bytes[0] & 1 == 0).then_some(Self(bytes))
    }
}

impl std::fmt::Display for Mac {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b, c, d, e, g] = self.0;
        write!(f, "{a:02x}:{b:02x}:{c:02x}:{d:02x}:{e:02x}:{g:02x}")
    }
}

/// The magic packet: six bytes of FF, then the hardware address sixteen times.
pub fn packet(mac: Mac) -> [u8; 102] {
    let mut out = [0xff; 102];
    for chunk in out[6..].chunks_exact_mut(6) {
        chunk.copy_from_slice(&mac.0);
    }
    out
}

/// This computer's own address on a local network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Here {
    pub ip: Ipv4Addr,
    pub prefix: u8,
}

impl Here {
    /// Whether `ip` is on this network (never for a prefix no local network has).
    pub fn has(&self, ip: Ipv4Addr) -> bool {
        (8..=30).contains(&self.prefix) && (u32::from(ip) ^ u32::from(self.ip)) & self.mask() == 0
    }

    fn mask(&self) -> u32 {
        u32::MAX << (32 - u32::from(self.prefix.clamp(8, 30)))
    }

    fn broadcast(&self) -> Ipv4Addr {
        (u32::from(self.ip) | !self.mask()).into()
    }
}

/// One adapter to wake, from this computer's address on its network.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shot {
    from: Ipv4Addr,
    to: Vec<Ipv4Addr>,
    mac: Mac,
}

/// What to send for `adapters` from `here`: only those on a network this computer is on.
fn shots(adapters: &[WakeAdapter], here: &[Here]) -> Vec<Shot> {
    adapters
        .iter()
        .take(MAX_WAKE_ADAPTERS)
        .filter_map(|a| {
            let mac = Mac::parse(&a.mac)?;
            // The same network as it said, not one that only holds its address.
            let net = here.iter().find(|h| h.has(a.ip) && h.prefix == a.prefix)?;
            Some(Shot {
                from: net.ip,
                // Its own address too: some adapters answer for a computer that's asleep.
                to: vec![net.broadcast(), Ipv4Addr::BROADCAST, a.ip],
                mac,
            })
        })
        .collect()
}

/// Whether a packet sent from `here` can reach any of `adapters`.
pub fn reaches(adapters: &[WakeAdapter], here: &[Here]) -> bool {
    !shots(adapters, here).is_empty()
}

/// Send the packet that wakes each of `adapters` on a network this computer is on. An error when
/// it's on none of them (`AddrNotAvailable`), or when the system let nothing out.
pub async fn send(adapters: &[WakeAdapter], here: &[Here]) -> io::Result<()> {
    send_to_port(adapters, here, WAKE_PORT).await
}

/// [`send`] to another port: a listener that shows what goes out can't have the real one without
/// being root.
pub async fn send_to_port(adapters: &[WakeAdapter], here: &[Here], port: u16) -> io::Result<()> {
    let shots = shots(adapters, here);
    if shots.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "not on its network",
        ));
    }
    let mut sent = false;
    let mut failed = None;
    for round in 0..TIMES {
        if round > 0 {
            tokio::time::sleep(APART).await;
        }
        for shot in &shots {
            let bytes = packet(shot.mac);
            let socket = match UdpSocket::bind(SocketAddrV4::new(shot.from, 0)).await {
                Ok(socket) => socket,
                Err(e) => {
                    failed.get_or_insert(e);
                    continue;
                }
            };
            if let Err(e) = socket.set_broadcast(true) {
                failed.get_or_insert(e);
            }
            for to in &shot.to {
                match socket.send_to(&bytes, SocketAddrV4::new(*to, port)).await {
                    // One sent to the computer's own address alone isn't one it can be counted on
                    // to hear asleep.
                    Ok(_) => sent |= *to != shot.to[2] || shot.to[2].is_loopback(),
                    Err(e) => {
                        failed.get_or_insert(e);
                    }
                }
            }
        }
    }
    match (sent, failed) {
        (true, _) => Ok(()),
        (false, Some(e)) => Err(e),
        (false, None) => Err(io::Error::other("nothing was sent")),
    }
}

/// What shows a computer that its paired device vouches for whoever holds it: made from the hash
/// of the device's token, which the device can work out and the computer has kept, and from which
/// the token can't be had. It opens one thing, `wake_card`, and is worth nothing once the device
/// is unpaired.
pub fn ticket(token_sha256: &str) -> String {
    let digest = Sha256::digest(format!("trek-wake:{token_sha256}").as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether `given` is the ticket of the device whose token hashes to `token_sha256`.
pub fn ticket_is(given: &str, token_sha256: &str) -> bool {
    let right = ticket(token_sha256);
    given.len() == right.len() && bool::from(given.as_bytes().ct_eq(right.as_bytes()))
}

/// The routes of `routes` worth dialling to meet a computer on one of the networks `here`: IPv4
/// addresses on them, on a port no system service has.
fn near(routes: &[String], here: &[Here]) -> Vec<String> {
    routes
        .iter()
        .take(MAX_WAKE_ROUTES)
        .filter(|r| {
            r.parse::<SocketAddrV4>()
                .is_ok_and(|a| a.port() >= 1024 && here.iter().any(|h| h.has(*a.ip())))
        })
        .cloned()
        .collect()
}

/// How meeting a computer went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Met {
    /// What it said its adapters are.
    Adapters(Vec<WakeAdapter>),
    /// It answered, and won't say: it doesn't know the device (any more), or how to be woken.
    Refused,
    /// Nobody answered with its certificate: asleep, off, or elsewhere.
    Away,
}

/// Meet `peer`, which device `device_id` introduced: ask it, over a connection pinned to its
/// certificate on a network this computer is on, what its adapters are.
pub async fn meet(peer: &WakePeer, device_id: &str, here: &[Here]) -> Met {
    if peer.asleep {
        return Met::Away;
    }
    let fingerprint = peer.fingerprint.to_ascii_lowercase();
    for route in near(&peer.routes, here) {
        let asked = tokio::time::timeout(MEET_WAIT, ask(&route, &fingerprint, peer, device_id));
        if let Ok(Some(met)) = asked.await {
            return met;
        }
    }
    Met::Away
}

async fn ask(route: &str, fingerprint: &str, peer: &WakePeer, device_id: &str) -> Option<Met> {
    use futures_util::SinkExt as _;
    let mut ws = crate::client::open_pinned(route, fingerprint).await?;
    let ask = ClientEnvelope {
        msg: ClientMessage::WakeCard {
            device_id: device_id.to_string(),
            ticket: peer.ticket.clone(),
        },
        id: Some("card".into()),
    };
    ws.send(Message::text(serde_json::to_string(&ask).ok()?))
        .await
        .ok()?;
    while let Some(Ok(message)) = ws.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let reply: ServerEnvelope = serde_json::from_str(&text).ok()?;
        return Some(match reply.msg {
            ServerMessage::WakeCard {
                host_id,
                mut adapters,
            } if host_id == peer.id => {
                adapters.truncate(MAX_WAKE_ADAPTERS);
                adapters.retain(|a| Mac::parse(&a.mac).is_some());
                Met::Adapters(adapters)
            }
            _ => Met::Refused,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn adapter(mac: &str, ip: [u8; 4], prefix: u8) -> WakeAdapter {
        WakeAdapter {
            mac: mac.into(),
            ip: ip.into(),
            prefix,
            wired: true,
        }
    }

    fn here(ip: [u8; 4], prefix: u8) -> Here {
        Here {
            ip: ip.into(),
            prefix,
        }
    }

    #[test]
    fn a_hardware_address_reads_only_when_it_names_one_adapter() {
        let mac = Mac([0xa4, 0x83, 0xe7, 0, 0x11, 0x22]);
        assert_eq!(Mac::parse("a4:83:e7:00:11:22"), Some(mac));
        assert_eq!(Mac::parse("A4-83-E7-0-11-22"), Some(mac));
        assert_eq!(mac.to_string(), "a4:83:e7:00:11:22");
        for bad in [
            "",
            "a4:83:e7:00:11",
            "a4:83:e7:00:11:22:33",
            "a4:83:e7:00:11:zz",
            "a4:83:e7:00:11:222",
            "00:00:00:00:00:00",
            "ff:ff:ff:ff:ff:ff",
            "01:00:5e:00:00:01",
        ] {
            assert_eq!(Mac::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_packet_is_six_ff_then_the_address_sixteen_times() {
        let bytes = packet(Mac([2, 2, 3, 4, 5, 6]));
        assert_eq!(bytes.len(), 102);
        assert_eq!(bytes[..6], [0xff; 6]);
        assert_eq!(bytes[6..].chunks(6).count(), 16);
        assert!(bytes[6..].chunks(6).all(|c| c == [2, 2, 3, 4, 5, 6]));
    }

    #[test]
    fn it_goes_only_to_a_network_this_computer_is_on() {
        let b = [adapter("a4:83:e7:00:11:22", [192, 168, 4, 20], 22)];
        let shot = shots(&b, &[here([10, 0, 0, 2], 24), here([192, 168, 5, 9], 22)]);
        assert_eq!(shot.len(), 1);
        assert_eq!(shot[0].from, Ipv4Addr::new(192, 168, 5, 9));
        assert_eq!(
            shot[0].to,
            [
                Ipv4Addr::new(192, 168, 7, 255),
                Ipv4Addr::BROADCAST,
                Ipv4Addr::new(192, 168, 4, 20)
            ]
        );
        assert!(!reaches(&b, &[here([10, 0, 0, 2], 24)]), "elsewhere");
        assert!(!reaches(&b, &[here([192, 168, 5, 9], 16)]), "another size");
        assert!(!reaches(&b, &[]), "on no network");
        // Not an address, nor a network of one or the whole internet.
        assert!(!reaches(
            &[adapter("ff:ff:ff:ff:ff:ff", [192, 168, 4, 20], 22)],
            &[here([192, 168, 5, 9], 22)]
        ));
        for prefix in [0, 7, 31, 32, 200] {
            assert!(!reaches(
                &[adapter("a4:83:e7:00:11:22", [192, 168, 4, 20], prefix)],
                &[here([192, 168, 4, 21], prefix)]
            ));
        }
    }

    #[test]
    fn only_addresses_on_this_computers_networks_are_dialled() {
        let routes: Vec<String> = [
            "192.168.4.20:7420",
            "100.96.1.2:7420",
            "studio.local:7420",
            "192.168.4.20:22",
            "[fe80::1]:7420",
            "8.8.8.8:7420",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            near(&routes, &[here([192, 168, 5, 9], 22)]),
            ["192.168.4.20:7420"]
        );
        let many = vec!["192.168.4.20:7420".to_string(); 40];
        assert_eq!(
            near(&many, &[here([192, 168, 5, 9], 22)]).len(),
            MAX_WAKE_ROUTES
        );
    }

    #[test]
    fn a_ticket_is_one_devices_and_not_its_token() {
        let hash = crate::pairing::hash_token("a token");
        let given = ticket(&hash);
        assert!(ticket_is(&given, &hash));
        assert!(!ticket_is(&given, &crate::pairing::hash_token("another")));
        assert!(!ticket_is("", &hash) && !ticket_is(&hash, &hash));
        assert_ne!(given, hash);
        // The phone apps make the same one: SHA-256 of "trek-wake:" and 64 zeros.
        assert_eq!(
            ticket(&"0".repeat(64)),
            "b2a1207a7e699dc2a1a8720b52792cdf6035d4b31997be6dd3b67df36e45c7fc"
        );
    }

    #[tokio::test]
    async fn a_listener_gets_the_packet_whole_three_times() {
        let listener = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let b = [adapter("a4:83:e7:00:11:22", [127, 0, 0, 1], 8)];
        let sending =
            tokio::spawn(async move { send_to_port(&b, &[here([127, 0, 0, 1], 8)], port).await });
        let want = packet(Mac([0xa4, 0x83, 0xe7, 0, 0x11, 0x22]));
        for _ in 0..TIMES {
            let mut buf = [0u8; 256];
            let (n, _) = tokio::time::timeout(Duration::from_secs(5), listener.recv_from(&mut buf))
                .await
                .expect("a packet")
                .unwrap();
            assert_eq!(buf[..n], want);
        }
        sending.await.unwrap().unwrap();
        let elsewhere = [adapter("a4:83:e7:00:11:22", [10, 1, 1, 1], 24)];
        assert_eq!(
            send_to_port(&elsewhere, &[here([127, 0, 0, 1], 8)], port)
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::AddrNotAvailable
        );
    }
}
