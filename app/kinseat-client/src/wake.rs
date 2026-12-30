//! Démarrage de sa propre place depuis le Client. L'appareil signe un défi à usage unique avec la
//! clé de son appairage : l'Hôte reconnaît ainsi un appareil déjà associé à la place.
use crate::{discovery::Place, engine, join};
use rsa::{
    pkcs1::DecodeRsaPrivateKey, pkcs1v15::SigningKey, pkcs8::DecodePrivateKey, sha2::Sha256,
    signature::SignatureEncoding, signature::Signer, RsaPrivateKey,
};
use std::{
    sync::mpsc::{channel, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(8);
/// Une place met environ 30 s à démarrer ; au-delà, le démarrage a échoué côté Hôte.
const START_LIMIT: Duration = Duration::from_secs(120);
const FAILED: &str = "Ta place n’a pas démarré. Demande à la personne qui gère le PC hôte de regarder ce qui la bloque.";

fn message(server: &str, nonce: &str) -> String {
    format!("Kinseat seat start v1\n{server}\n{nonce}\n")
}

fn sign(key_pem: &str, server: &str, nonce: &str) -> Option<String> {
    let key = RsaPrivateKey::from_pkcs8_pem(key_pem)
        .ok()
        .or_else(|| RsaPrivateKey::from_pkcs1_pem(key_pem).ok())?;
    let signature = SigningKey::<Sha256>::new(key)
        .try_sign(message(server, nonce).as_bytes())
        .ok()?;
    Some(crate::profile::to_hex(&signature.to_bytes()))
}

fn field(body: &str, name: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    Some(value.get(name)?.as_str()?.to_owned())
}

/// Réponse de l'Hôte à la demande de démarrage, en clair pour le joueur.
fn outcome(code: u16, body: &str) -> Result<(), String> {
    if code == 202 {
        return Ok(());
    }
    Err(match (code, field(body, "error").as_deref()) {
        (404, _) => "Le PC hôte a une version trop ancienne pour démarrer ta place d’ici : il faut le mettre à jour.",
        (_, Some("closed_by_host")) => "Ta place a été fermée sur le PC hôte. Seule la personne qui le gère peut la rouvrir.",
        (_, Some("not_allowed")) => "La personne qui gère le PC hôte n’autorise pas le démarrage de ta place depuis ton appareil.",
        (_, Some("stream_stopped")) => "Ta place est ouverte, mais son streaming est arrêté. Demande à la personne qui gère le PC hôte de le relancer.",
        (_, Some("host_full")) => "Le PC hôte n’a plus assez de ressources libres pour ta place. Réessaie quand un autre joueur aura terminé.",
        (_, Some("not_paired")) => "Cet appareil n’est plus associé à ta place. Dans Paramètres, choisis « Oublier ce PC », puis refais une demande d’accès.",
        (429, _) => "Trop d’essais. Attends quelques minutes avant de réessayer.",
        _ => FAILED,
    }
    .into())
}

fn start(address: &str, server: &str) -> Result<(), String> {
    // Même écriture que le Guid .NET côté Hôte, qui signe la forme en minuscules.
    let server = server.to_ascii_lowercase();
    let key = engine::client_key()
        .ok_or("La clé de cet appareil est introuvable : refais une demande d’accès.")?;
    let post = |path: &str, body: serde_json::Value| {
        join::request(
            address,
            join::PORT,
            "POST",
            path,
            None,
            Some(&body.to_string()),
            TIMEOUT,
        )
        .map_err(|_| "Le PC hôte n’a pas répondu. Réessaie dans un instant.".to_owned())
    };
    let (code, body) = post(
        "/kinseat/v1/seat/challenge",
        serde_json::json!({ "server": server }),
    )?;
    let nonce = match field(&body, "nonce") {
        Some(nonce) if code == 200 && nonce.len() == 64 => nonce,
        _ => return outcome(if code == 200 { 500 } else { code }, &body),
    };
    let signature = sign(&key, &server, &nonce)
        .ok_or("La clé de cet appareil est illisible : refais une demande d’accès.")?;
    let (code, body) = post(
        "/kinseat/v1/seat/start",
        serde_json::json!({ "server": server, "nonce": nonce, "signature": signature }),
    )?;
    outcome(code, &body)
}

#[derive(Default)]
pub struct Wake {
    rx: Option<Receiver<Result<(), String>>>,
    since: Option<Instant>,
    pub error: Option<String>,
}

impl Wake {
    pub fn begin(&mut self, place: &Place, server: &str) {
        if self.busy() {
            return;
        }
        let (tx, rx) = channel();
        let (address, server) = (place.address.clone(), server.to_owned());
        thread::spawn(move || {
            let _ = tx.send(start(&address, &server));
        });
        *self = Self {
            rx: Some(rx),
            since: Some(Instant::now()),
            error: None,
        };
    }

    pub fn busy(&self) -> bool {
        self.since.is_some()
    }

    /// `ready` : la place répond de nouveau.
    pub fn poll(&mut self, ready: bool) {
        if ready {
            *self = Self::default();
            return;
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => {}
                Ok(Ok(())) => self.rx = None,
                Ok(Err(error)) => self.fail(error),
                Err(TryRecvError::Disconnected) => self.fail(FAILED.into()),
            }
        }
        if self.since.is_some_and(|at| at.elapsed() > START_LIMIT) {
            self.fail(FAILED.into());
        }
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
    use rsa::{pkcs1v15::VerifyingKey, pkcs8::EncodePrivateKey, signature::Verifier};

    #[test]
    fn signature_made_from_the_moonlight_file_is_valid_for_this_challenge_only() {
        let key = RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap();
        let pem = key.to_pkcs8_pem(Default::default()).unwrap();
        let ini = format!(
            "[General]\ncertificate=@ByteArray(x)\nkey=@ByteArray({})\n[hosts]\nkey=autre\n",
            pem.replace('\n', "\\n")
        );
        let read = engine::client_key_in_ini(&ini).unwrap();
        let signature = sign(&read, "srv", "n1").unwrap();
        let bytes: Vec<u8> = (0..signature.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&signature[i..i + 2], 16).unwrap())
            .collect();
        let signature = rsa::pkcs1v15::Signature::try_from(bytes.as_slice()).unwrap();
        let public = VerifyingKey::<Sha256>::new(key.to_public_key());
        assert!(public
            .verify(message("srv", "n1").as_bytes(), &signature)
            .is_ok());
        assert!(public
            .verify(message("srv", "n2").as_bytes(), &signature)
            .is_err());
        assert_eq!(engine::client_key_in_ini("[hosts]\nkey=x\n"), None);
        assert_eq!(engine::client_key_in_ini("[General]\nkey=\n"), None);
    }

    /// Contre un vrai Hôte : KINSEAT_LIVE_ADDRESS et KINSEAT_LIVE_SERVER, profil Moonlight déjà associé.
    #[test]
    #[ignore = "needs a real host"]
    fn live_start() {
        let env = |name| std::env::var(name).unwrap();
        println!(
            "LIVE {:?}",
            start(&env("KINSEAT_LIVE_ADDRESS"), &env("KINSEAT_LIVE_SERVER"))
        );
    }

    #[test]
    fn a_seat_closed_by_the_host_is_explained() {
        assert_eq!(outcome(202, ""), Ok(()));
        let refused = |code, body| outcome(code, body).unwrap_err();
        assert!(refused(409, r#"{"error":"closed_by_host"}"#).contains("fermée sur le PC hôte"));
        assert!(refused(404, "").contains("mettre à jour"));
        assert_eq!(refused(500, "<html>"), FAILED);
    }

    #[test]
    fn waiting_ends_when_the_seat_answers_or_the_host_refuses() {
        let (tx, rx) = channel();
        let mut wake = Wake {
            rx: Some(rx),
            since: Some(Instant::now()),
            error: None,
        };
        tx.send(Ok(())).unwrap();
        wake.poll(false);
        assert!(wake.busy());
        wake.poll(true);
        assert!(!wake.busy() && wake.error.is_none());
        let (tx, rx) = channel();
        wake.rx = Some(rx);
        wake.since = Some(Instant::now());
        tx.send(Err("non".into())).unwrap();
        wake.poll(false);
        assert!(!wake.busy());
        assert_eq!(wake.error.as_deref(), Some("non"));
    }
}
