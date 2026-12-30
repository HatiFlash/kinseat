//! Surveillance du PC lié, hors flux : place prête, arrêtée, injoignable, ou passée à une autre
//! adresse (bail DHCP renouvelé). Tout se fait hors du fil de l'interface.
use crate::{
    discovery::Place,
    engine,
    join::{self, HostInfo},
    power,
};
use std::{
    sync::mpsc::{channel, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Checking,
    Ready {
        latency_ms: u32,
    },
    /// Le PC répond, pas la place : elle est arrêtée côté Hôte.
    SeatStopped,
    /// Une autre place répond à cette adresse et cet appareil n'y est pas associé.
    Replaced,
    Unreachable,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    /// Identifiant de la place, retenu pour la reconnaître si le PC change d'adresse.
    pub uuid: Option<String>,
    /// Nouvelle adresse de la même place.
    pub moved_to: Option<String>,
    pub host_version: Option<String>,
    /// Carte réseau du PC, tant qu'il répond.
    pub wake: Option<power::Target>,
}

/// Version et carte réseau annoncées par l'Hôte ; vides s'il ne répond pas.
fn told(info: Option<HostInfo>) -> (Option<String>, Option<power::Target>) {
    info.map_or((None, None), |i| (Some(i.version), i.wake))
}

/// `known` : identifiant retenu ("" si jamais vu) ; `candidates` : adresses annoncées sur le réseau.
fn check(
    place: &Place,
    known: &str,
    candidates: &[String],
    uuid_of: impl Fn(&Place) -> Option<String>,
    hello: impl Fn(&str) -> Option<HostInfo>,
    paired: impl Fn(&str) -> bool,
) -> Report {
    let started = Instant::now();
    let here = uuid_of(place);
    let latency_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
    if let Some(uuid) = &here {
        if known.is_empty() || uuid == known || paired(uuid) {
            let (host_version, wake) = told(hello(&place.address));
            return Report {
                state: State::Ready { latency_ms },
                uuid: here,
                moved_to: None,
                host_version,
                wake,
            };
        }
    }
    if !known.is_empty() {
        for address in candidates.iter().filter(|a| **a != place.address) {
            let started = Instant::now();
            let moved = Place {
                address: address.clone(),
                ..place.clone()
            };
            if uuid_of(&moved).as_deref() == Some(known) {
                let latency_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
                let (host_version, wake) = told(hello(address));
                return Report {
                    state: State::Ready { latency_ms },
                    uuid: Some(known.to_owned()),
                    moved_to: Some(address.clone()),
                    host_version,
                    wake,
                };
            }
        }
    }
    let (host_version, wake) = told(hello(&place.address));
    Report {
        state: match (&here, &host_version) {
            (Some(_), _) => State::Replaced,
            (None, Some(_)) => State::SeatStopped,
            (None, None) => State::Unreachable,
        },
        uuid: None,
        moved_to: None,
        host_version,
        // Cette adresse a pu être donnée à un autre PC : sa carte réseau n'est pas la bonne.
        wake: wake.filter(|_| here.is_none()),
    }
}

pub struct Watcher {
    pub state: State,
    pub host_version: Option<String>,
    rx: Option<Receiver<Report>>,
    next: Instant,
}
impl Default for Watcher {
    fn default() -> Self {
        Self {
            state: State::Checking,
            host_version: None,
            rx: None,
            next: Instant::now(),
        }
    }
}
impl Watcher {
    /// Oublie le résultat précédent : place changée ou fin d'un flux.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Relève le dernier résultat et relance une vérification quand elle est due.
    pub fn poll(&mut self, place: &Place, known: &str, candidates: &[String]) -> Option<Report> {
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                result => {
                    self.rx = None;
                    let report = result.ok()?;
                    let wait = if matches!(report.state, State::Ready { .. }) {
                        20
                    } else {
                        5
                    };
                    self.next = Instant::now() + Duration::from_secs(wait);
                    self.state = report.state.clone();
                    self.host_version = report.host_version.clone();
                    return Some(report);
                }
            }
        }
        if Instant::now() >= self.next {
            let (tx, rx) = channel();
            self.rx = Some(rx);
            let (place, known, candidates) = (place.clone(), known.to_owned(), candidates.to_vec());
            thread::spawn(move || {
                let _ = tx.send(check(
                    &place,
                    &known,
                    &candidates,
                    engine::server_uuid,
                    |address| join::hello(address).ok(),
                    |uuid| engine::paired_cert(uuid).is_some(),
                ));
            });
        }
        None
    }

    pub fn label(&self) -> String {
        match &self.state {
            State::Checking => "Vérification…".into(),
            State::Ready { latency_ms } => format!("Prête · {latency_ms} ms"),
            State::SeatStopped => "Arrêtée".into(),
            State::Replaced => "Association perdue".into(),
            State::Unreachable => "PC injoignable".into(),
        }
    }

    pub fn advice(&self) -> Option<&'static str> {
        match self.state {
            State::Checking | State::Ready { .. } => None,
            State::SeatStopped => Some(
                "Le PC hôte est allumé, mais ta place est arrêtée.",
            ),
            State::Replaced => Some(
                "Ta place a été recréée sur le PC hôte. Dans Paramètres, choisis « Oublier ce PC », puis refais une demande d’accès.",
            ),
            State::Unreachable => Some(
                "Vérifie que le PC hôte est allumé et que cet appareil est sur le même réseau.",
            ),
        }
    }
}

fn version(raw: &str) -> Option<(u32, u32, u32)> {
    let mut parts = raw.trim().split('.').map(|p| p.parse().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Numéro du projet d'origine, annoncé à tort par les Hôtes jusqu'à la 0.3.25.
const UPSTREAM_VERSION: &str = "0.6.26";

/// Conseil quand l'Hôte et ce Client n'ont pas la même version.
pub fn version_advice(host: &str, client: &str) -> Option<String> {
    if host == UPSTREAM_VERSION {
        return (version(client)? > (0, 3, 25)).then(|| {
            "Le PC hôte a une version plus ancienne que ce Client : il est à mettre à jour.".into()
        });
    }
    let (h, c) = (version(host)?, version(client)?);
    match h.cmp(&c) {
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(format!(
            "Le PC hôte est en version {host}, ce Client en {client} : mets ce Client à jour."
        )),
        std::cmp::Ordering::Less => Some(format!(
            "Ce Client est en version {client}, le PC hôte en {host} : le PC hôte est à mettre à jour."
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place() -> Place {
        Place {
            name: "Salon".into(),
            address: "10.0.0.2".into(),
            port: 48100,
            session_access: None,
        }
    }
    fn run(known: &str, at: &'static [(&'static str, &'static str)], hosts: &[&str]) -> Report {
        check(
            &place(),
            known,
            &["10.0.0.2".into(), "10.0.0.9".into()],
            |p| {
                at.iter()
                    .find(|(a, _)| *a == p.address)
                    .map(|(_, u)| (*u).to_owned())
            },
            |a| {
                hosts.contains(&a).then(|| HostInfo {
                    name: "SALON".into(),
                    address: a.to_owned(),
                    version: "0.3.25".into(),
                    wake: Some(power::Target {
                        mac: "02:0a:ff:00:01:9c".into(),
                        broadcast: None,
                    }),
                })
            },
            |_| false,
        )
    }

    #[test]
    fn ready_place_is_recognised_and_remembered() {
        let report = run("", &[("10.0.0.2", "A")], &["10.0.0.2"]);
        assert!(matches!(report.state, State::Ready { .. }));
        assert_eq!(report.uuid.as_deref(), Some("A"));
        assert_eq!(report.moved_to, None);
    }

    #[test]
    fn place_is_followed_to_its_new_address() {
        let report = run("A", &[("10.0.0.9", "A")], &["10.0.0.9"]);
        assert_eq!(report.moved_to.as_deref(), Some("10.0.0.9"));
        // L'ancienne adresse a été donnée à un autre PC Kinseat.
        let report = run("A", &[("10.0.0.2", "B"), ("10.0.0.9", "A")], &[]);
        assert_eq!(report.moved_to.as_deref(), Some("10.0.0.9"));
    }

    #[test]
    fn never_follows_a_place_it_does_not_know() {
        assert_eq!(run("", &[("10.0.0.9", "A")], &[]).moved_to, None);
        assert_eq!(run("A", &[("10.0.0.9", "B")], &[]).moved_to, None);
    }

    #[test]
    fn tells_a_stopped_seat_from_a_missing_pc() {
        assert_eq!(run("A", &[], &["10.0.0.2"]).state, State::SeatStopped);
        assert_eq!(run("A", &[], &[]).state, State::Unreachable);
        assert_eq!(run("A", &[("10.0.0.2", "B")], &[]).state, State::Replaced);
    }

    #[test]
    fn network_card_is_learned_only_from_the_linked_pc() {
        assert!(run("A", &[("10.0.0.2", "A")], &["10.0.0.2"]).wake.is_some());
        assert!(run("A", &[], &["10.0.0.2"]).wake.is_some());
        assert!(run("A", &[("10.0.0.9", "A")], &["10.0.0.9"]).wake.is_some());
        assert!(run("A", &[("10.0.0.2", "B")], &["10.0.0.2"]).wake.is_none());
        assert!(run("A", &[], &[]).wake.is_none());
    }

    #[test]
    fn version_gap_names_the_side_to_update() {
        assert_eq!(version_advice("0.3.25", "0.3.25"), None);
        assert_eq!(version_advice("", "0.3.25"), None);
        assert_eq!(version_advice("0.6.26", "0.3.25"), None);
        assert!(version_advice("0.6.26", "0.3.26")
            .unwrap()
            .contains("il est à mettre à jour"));
        assert!(version_advice("0.4.0", "0.3.25")
            .unwrap()
            .contains("ce Client à jour"));
        assert!(version_advice("0.3.9", "0.3.25")
            .unwrap()
            .contains("PC hôte est à mettre"));
    }
}
