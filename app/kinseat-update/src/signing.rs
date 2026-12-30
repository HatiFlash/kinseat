//! Signature Ed25519 des versions publiées (`SHA256SUMS.sig`).
//!
//! La clé privée n'est ni dans le dépôt ni sur GitHub : un compte GitHub détourné ne suffit pas
//! pour faire installer un fichier par l'application.
use ed25519_dalek::{Signature, VerifyingKey};

/// Clé utilisée pour publier, puis clé de secours si la première est perdue ou compromise.
const KEYS: [&str; 2] = [
    "4e358e96b0b7dc71084b4e75c2c2d7308d1521838558c04a744e7937d47061f2",
    "f2d4755281685a27657c5bc02573a4da11033eda08ea00e17605578551fbdf49",
];

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Vrai si `signature` (hexadécimal) couvre cette version et ces octets exacts de `SHA256SUMS`.
/// Le numéro de version est signé : d'anciennes empreintes ne passent pas pour une nouvelle version.
pub fn valid(version: &str, sums: &[u8], signature: &[u8]) -> bool {
    let Some(signature) = std::str::from_utf8(signature)
        .ok()
        .and_then(|s| unhex::<64>(s.trim()))
    else {
        return false;
    };
    let signature = Signature::from_bytes(&signature);
    let mut message = format!("Kinseat update v1\n{version}\n").into_bytes();
    message.extend_from_slice(sums);
    KEYS.iter().any(|key| {
        unhex::<32>(key)
            .and_then(|key| VerifyingKey::from_bytes(&key).ok())
            .is_some_and(|key| key.verify_strict(&message, &signature).is_ok())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Signatures faites par `openssl pkeyutl` avec les vraies clés, pour une version jamais publiée.
    const PRIMARY: &str = "1d21903a2a36de2c60af02824d75965e9bee60f015e816552a478fac9456e53c4e0a46ca8c3928db021e71290f8d5e0b4ab1670f9309bd6f055f2c969a3a1f0d";
    const BACKUP: &str = "a5fdcc076181c801a179e60f7ca85c53b595415daa59fa8403fefa1cbb8a49820107f39c231fd654103af5a98814866ea70cfd43daaf72a52c9281b4671a7e0c";
    fn sums() -> String {
        format!("{}  Kinseat-Host-Setup-0.0.0.exe\n", "0".repeat(64))
    }

    #[test]
    fn both_release_keys_are_accepted() {
        for signature in [PRIMARY, BACKUP] {
            assert!(valid("0.0.0", sums().as_bytes(), signature.as_bytes()));
            assert!(valid(
                "0.0.0",
                sums().as_bytes(),
                format!("{signature}\n").as_bytes()
            ));
        }
    }

    #[test]
    fn anything_else_is_refused() {
        let sums = sums();
        assert!(!valid("0.0.1", sums.as_bytes(), PRIMARY.as_bytes()));
        assert!(!valid(
            "0.0.0",
            sums.replace('0', "1").as_bytes(),
            PRIMARY.as_bytes()
        ));
        assert!(!valid("0.0.0", sums.as_bytes(), b""));
        assert!(!valid("0.0.0", sums.as_bytes(), b"<html>"));
        assert!(!valid("0.0.0", sums.as_bytes(), &[0xff; 128]));
        let other = ed25519_dalek::SigningKey::from_bytes(&[7; 32]);
        let mut message = b"Kinseat update v1\n0.0.0\n".to_vec();
        message.extend_from_slice(sums.as_bytes());
        let mut forged = String::new();
        for byte in ed25519_dalek::Signer::sign(&other, &message).to_bytes() {
            forged.push_str(&format!("{byte:02x}"));
        }
        assert!(!valid("0.0.0", sums.as_bytes(), forged.as_bytes()));
    }
}
