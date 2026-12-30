//! Allumage du PC hôte à distance (Wake-on-LAN). L'adresse de sa carte réseau est apprise quand il
//! répond (`hello`), puis retenue : elle sert quand il est éteint ou en veille.
use serde::{Deserialize, Serialize};
use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket},
    sync::mpsc::{channel, Receiver},
    thread,
    time::{Duration, Instant},
};

/// Démarrage complet de Windows sur un PC lent, service Kinseat compris.
const LIMIT: Duration = Duration::from_secs(240);
/// Un signal perdu ne se voit pas : il est répété pendant toute l'attente.
const REPEAT: Duration = Duration::from_secs(5);
const SILENT: &str = "Le PC hôte n’a pas répondu. Vérifie qu’il est branché en câble réseau, et que l’allumage à distance est préparé dans Kinseat Hôte (Paramètres) et dans son BIOS.";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub mac: String,
    #[serde(default)]
    pub broadcast: Option<String>,
}

impl Target {
    /// Données reçues du réseau : seulement l'adresse d'une carte et une IPv4.
    pub fn checked(self) -> Option<Self> {
        parse_mac(&self.mac)?;
        Some(Self {
            broadcast: self
                .broadcast
                .filter(|b| b.parse::<Ipv4Addr>().is_ok_and(|ip| !ip.is_loopback())),
            ..self
        })
    }
}

fn parse_mac(raw: &str) -> Option<[u8; 6]> {
    let mut mac = [0; 6];
    let mut parts = raw.split(':');
    for byte in &mut mac {
        let part = parts
            .next()
            .filter(|p| p.len() == 2 && p.bytes().all(|b| b.is_ascii_hexdigit()))?;
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    // Ni adresse vide, ni adresse de groupe.
    (parts.next().is_none() && mac != [0; 6] && mac[0] & 1 == 0).then_some(mac)
}

/// « Paquet magique » : six octets FF, puis seize fois l'adresse de la carte.
fn packet(mac: [u8; 6]) -> Vec<u8> {
    let mut packet = vec![0xff; 6];
    packet.extend(mac.repeat(16));
    packet
}

/// Destinations : diffusion du réseau de l'Hôte, diffusion locale, et sa dernière adresse (certains
/// routeurs la joignent encore).
fn destinations(target: &Target, last: &str) -> Vec<Ipv4Addr> {
    let mut all: Vec<Ipv4Addr> = [target.broadcast.as_deref(), Some(last)]
        .into_iter()
        .flatten()
        .filter_map(|a| a.parse().ok())
        .collect();
    all.push(Ipv4Addr::BROADCAST);
    all.dedup();
    all
}

/// Adresse de cet appareil sur le réseau de l'Hôte : avec plusieurs cartes (VPN, machines
/// virtuelles), la diffusion partirait sinon par la mauvaise.
fn local_address(towards: Ipv4Addr) -> Option<IpAddr> {
    let probe = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    probe.set_broadcast(true).ok()?;
    probe.connect((towards, 9)).ok()?;
    probe.local_addr().ok().map(|a| a.ip())
}

fn send(target: &Target, last: &str, port: u16) -> Result<(), String> {
    let packet = packet(parse_mac(&target.mac).ok_or("Adresse du PC hôte illisible.")?);
    let destinations = destinations(target, last);
    let from = destinations
        .iter()
        .find_map(|to| local_address(*to))
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let offline = "Cet appareil n’est pas connecté au réseau.";
    let socket = UdpSocket::bind(SocketAddr::new(from, 0)).map_err(|_| offline)?;
    socket.set_broadcast(true).map_err(|_| offline)?;
    let sent = destinations
        .iter()
        .filter(|to| socket.send_to(&packet, (**to, port)).is_ok())
        .count();
    if sent == 0 {
        return Err(offline.into());
    }
    Ok(())
}

/// Attente du PC après l'envoi du signal.
#[derive(Default)]
pub struct Power {
    request: Option<(Target, String)>,
    since: Option<Instant>,
    sent: Option<Instant>,
    rx: Option<Receiver<Result<(), String>>>,
    pub error: Option<String>,
}

impl Power {
    pub fn begin(&mut self, target: Target, last_address: &str) {
        if self.busy() {
            return;
        }
        *self = Self {
            request: Some((target, last_address.to_owned())),
            since: Some(Instant::now()),
            ..Self::default()
        };
    }

    pub fn busy(&self) -> bool {
        self.since.is_some()
    }

    /// `awake` : le PC répond. Vrai une seule fois, quand il vient de s'allumer.
    pub fn poll(&mut self, awake: bool) -> bool {
        let (Some(since), Some((target, last))) = (self.since, self.request.clone()) else {
            if awake {
                self.error = None;
            }
            return false;
        };
        if awake {
            *self = Self::default();
            return true;
        }
        if let Some(Ok(result)) = self.rx.as_ref().map(Receiver::try_recv) {
            self.rx = None;
            if let Err(error) = result {
                self.fail(error);
                return false;
            }
        }
        if since.elapsed() > LIMIT {
            self.fail(SILENT.into());
        } else if self.sent.is_none_or(|at| at.elapsed() >= REPEAT) {
            self.sent = Some(Instant::now());
            let (tx, rx) = channel();
            self.rx = Some(rx);
            thread::spawn(move || {
                let _ = tx.send(send(&target, &last, 9));
            });
        }
        false
    }

    fn fail(&mut self, error: String) {
        *self = Self {
            error: Some(error),
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> Target {
        Target {
            mac: "02:0a:ff:00:01:9c".into(),
            broadcast: Some("192.168.1.255".into()),
        }
    }

    #[test]
    fn magic_packet_is_exact() {
        let packet = packet(parse_mac("02:0a:ff:00:01:9c").unwrap());
        assert_eq!(packet.len(), 102);
        assert_eq!(packet[..6], [0xff; 6]);
        for copy in packet[6..].chunks(6) {
            assert_eq!(copy, [0x02, 0x0a, 0xff, 0x00, 0x01, 0x9c]);
        }
    }

    #[test]
    fn only_a_real_card_address_is_kept() {
        for bad in [
            "",
            "02:0a:ff:00:01",
            "02:0a:ff:00:01:9c:00",
            "00:00:00:00:00:00",
            "ff:ff:ff:ff:ff:ff",
            "+2:0a:ff:00:01:9c",
            "é:0a:ff:00:01:9c",
        ] {
            assert_eq!(parse_mac(bad), None, "{bad}");
        }
        let odd = Target {
            broadcast: Some("evil.example".into()),
            ..target()
        };
        assert_eq!(odd.checked().unwrap().broadcast, None);
        assert_eq!(target().checked(), Some(target()));
    }

    #[test]
    fn the_signal_goes_to_the_whole_network() {
        assert_eq!(
            destinations(&target(), "192.168.1.20"),
            [
                Ipv4Addr::new(192, 168, 1, 255),
                Ipv4Addr::new(192, 168, 1, 20),
                Ipv4Addr::BROADCAST
            ]
        );
        let bare = Target {
            broadcast: None,
            ..target()
        };
        assert_eq!(destinations(&bare, "fd00::2"), [Ipv4Addr::BROADCAST]);
    }

    #[test]
    fn a_listener_receives_the_signal() {
        let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let bare = Target {
            broadcast: None,
            ..target()
        };
        send(&bare, "127.0.0.1", listener.local_addr().unwrap().port()).unwrap();
        let mut buffer = [0; 200];
        assert_eq!(listener.recv(&mut buffer).unwrap(), 102);
    }

    #[test]
    fn waiting_ends_when_the_pc_answers() {
        let mut power = Power {
            // Déjà envoyé : ce test n'émet rien sur le réseau.
            sent: Some(Instant::now()),
            since: Some(Instant::now()),
            request: Some((target(), "192.168.1.20".into())),
            ..Power::default()
        };
        assert!(!power.poll(false) && power.busy());
        assert!(power.poll(true));
        assert!(!power.busy() && !power.poll(true));
        power.fail(SILENT.into());
        assert!(!power.poll(false) && power.error.is_some());
        power.poll(true);
        assert!(power.error.is_none());
    }
}
