//! Signatures for Quiet Type's updates (block 27). Kept in one file with no other mello code,
//! so the small signing tool in `tools/update-key` uses this very file (`#[path]`): what signs
//! and what checks can never drift apart.
//!
//! - The **update key** is an ed25519 key pair. Its public half is built into Quiet Type
//!   (`PUBLIC_KEY` in `update/mod.rs`); its private half stays with the owner, locked by a password.
//! - A **signature** says "the file called NAME, SIZE bytes long, with this SHA-256 fingerprint,
//!   is one the owner published". It is a one-line text file next to the file it is about
//!   (`NAME.sig`). Signing the fingerprint, not the bytes, means a 100 MB installer never has
//!   to be held in memory, and the name and size are covered too.
//!
//! The crypto itself (ed25519, PBKDF2, random numbers) comes from aws-lc-rs, which Quiet Type
//! already uses for its secure connections.

use aws_lc_rs::signature::{ED25519, Ed25519KeyPair, KeyPair, UnparsedPublicKey};
use sha2::{Digest, Sha256};

/// The first word of a signature line.
const SIG_TAG: &str = "quiet-type-signature-1";
/// The first line of a private key file.
const KEY_TAG: &str = "quiet-type-update-key-1";
/// What exactly gets signed: a fixed prefix (so this key's signatures mean nothing anywhere
/// else), then the file's name, size and fingerprint.
const DOMAIN: &str = "Quiet Type update file v1";
/// How many rounds of PBKDF2 turn the password into the key that unlocks the private key.
/// Slow on purpose: about half a second, so guessing passwords is slow too.
pub const ROUNDS: u32 = 600_000;
/// The shortest password the key script accepts.
pub const MIN_PASSWORD: usize = 14;

/// Hex text (lowercase) of some bytes.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Bytes from hex text; `None` if it isn't exactly `len` bytes of hex.
pub fn unhex(text: &str, len: usize) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() != len * 2 || !text.is_ascii() {
        return None;
    }
    (0..len).map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()).collect()
}

/// The SHA-256 fingerprint of some bytes, as hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// A short name for a public key (its fingerprint's first 16 hex characters), written in every
/// signature so a signature made with another key says so plainly.
pub fn key_id(public: &[u8; 32]) -> String {
    sha256_hex(public)[..16].to_string()
}

/// The exact bytes signed for one file.
fn statement(name: &str, size: u64, sha256: &str) -> Vec<u8> {
    format!("{DOMAIN}\nname={name}\nsize={size}\nsha256={sha256}\n").into_bytes()
}

/// An unlocked update key: only ever in memory, only while signing (or in a test).
pub struct SecretKey {
    pair: Ed25519KeyPair,
    seed: [u8; 32],
}

/// Printing a key shows only its public half, so it can never end up in a log by accident.
impl std::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "SecretKey(public {})", hex(&self.public()))
    }
}

impl SecretKey {
    /// A brand-new random key.
    pub fn generate() -> anyhow::Result<SecretKey> {
        let mut seed = [0u8; 32];
        aws_lc_rs::rand::fill(&mut seed).map_err(|_| anyhow::anyhow!("no random numbers from the system"))?;
        Self::from_seed(seed)
    }

    fn from_seed(seed: [u8; 32]) -> anyhow::Result<SecretKey> {
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|e| anyhow::anyhow!("bad key: {e}"))?;
        Ok(SecretKey { pair, seed })
    }

    /// The public half: the part built into Quiet Type.
    pub fn public(&self) -> [u8; 32] {
        let mut out = [0u8; 32];
        out.copy_from_slice(self.pair.public_key().as_ref());
        out
    }

    /// The signature line for a file called `name` with these bytes.
    pub fn sign_file(&self, name: &str, bytes: &[u8]) -> String {
        self.sign_fingerprint(name, bytes.len() as u64, &sha256_hex(bytes))
    }

    /// The signature line for a file described by its name, size and fingerprint.
    pub fn sign_fingerprint(&self, name: &str, size: u64, sha256: &str) -> String {
        let sig = self.pair.sign(&statement(name, size, sha256));
        format!("{SIG_TAG} {} {}\n", key_id(&self.public()), hex(sig.as_ref()))
    }

    /// The private key file's text: the key locked with `password`. Without the password the
    /// file is useless; without the file the password is too.
    pub fn lock(&self, password: &str) -> anyhow::Result<String> {
        let mut salt = [0u8; 16];
        aws_lc_rs::rand::fill(&mut salt).map_err(|_| anyhow::anyhow!("no random numbers from the system"))?;
        let mask = stretch(password, &salt, ROUNDS);
        let locked: Vec<u8> = self.seed.iter().zip(mask).map(|(a, b)| a ^ b).collect();
        Ok(format!(
            "{KEY_TAG}\npublic {}\nsalt {}\nrounds {ROUNDS}\nlocked {}\n",
            hex(&self.public()),
            hex(&salt),
            hex(&locked)
        ))
    }

    /// Opens a private key file's text with its password. A wrong password gives a different
    /// key, whose public half then doesn't match the one written in the file: that's how a
    /// wrong password is caught.
    pub fn unlock(text: &str, password: &str) -> anyhow::Result<SecretKey> {
        let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
        if lines.next() != Some(KEY_TAG) {
            anyhow::bail!("this isn't a Quiet Type update key file");
        }
        let mut field = |name: &str| -> anyhow::Result<String> {
            let line = lines.next().unwrap_or_default();
            line.strip_prefix(name)
                .and_then(|rest| rest.strip_prefix(' '))
                .map(str::to_string)
                .ok_or_else(|| anyhow::anyhow!("the key file is damaged (no {name} line)"))
        };
        let public = unhex(&field("public")?, 32).ok_or_else(|| anyhow::anyhow!("the key file is damaged (public)"))?;
        let salt = unhex(&field("salt")?, 16).ok_or_else(|| anyhow::anyhow!("the key file is damaged (salt)"))?;
        let rounds: u32 = field("rounds")?.parse().map_err(|_| anyhow::anyhow!("the key file is damaged (rounds)"))?;
        if rounds < 100_000 {
            anyhow::bail!("the key file is damaged (too few rounds)");
        }
        let locked = unhex(&field("locked")?, 32).ok_or_else(|| anyhow::anyhow!("the key file is damaged (locked)"))?;
        let mask = stretch(password, &salt, rounds);
        let mut seed = [0u8; 32];
        for i in 0..32 {
            seed[i] = locked[i] ^ mask[i];
        }
        let key = Self::from_seed(seed)?;
        if key.public()[..] != public[..] {
            anyhow::bail!("wrong password for this update key");
        }
        Ok(key)
    }
}

/// PBKDF2-HMAC-SHA256: the password, stretched into 32 bytes.
fn stretch(password: &str, salt: &[u8], rounds: u32) -> [u8; 32] {
    let mut out = [0u8; 32];
    let rounds = std::num::NonZeroU32::new(rounds.max(1)).expect("at least one round");
    aws_lc_rs::pbkdf2::derive(aws_lc_rs::pbkdf2::PBKDF2_HMAC_SHA256, rounds, salt, password.as_bytes(), &mut out);
    out
}

/// Reads a public key written as 64 hex characters.
pub fn public_from_hex(text: &str) -> Option<[u8; 32]> {
    let bytes = unhex(text, 32)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Some(out)
}

/// Reads the list of trusted public keys (`src/update/update-key.pub`): one key per line, as
/// 64 hex characters; lines starting with `#`, blank lines and "none" are skipped. A list with
/// any other line is damaged and trusts nothing (`None`), so a typo can never widen the trust.
pub fn parse_keys(text: &str) -> Option<Vec<[u8; 32]>> {
    let mut keys = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line == "none" {
            continue;
        }
        let key = public_from_hex(line)?;
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    Some(keys)
}

/// Checks a signature line against the file it is about (described by name, size and
/// fingerprint) and the trusted public keys: it must fit one of them. Any doubt is a no.
pub fn verify_fingerprint(keys: &[[u8; 32]], name: &str, size: u64, sha256: &str, signature: &str) -> anyhow::Result<()> {
    let mut parts = signature.split_whitespace();
    let (Some(tag), Some(id), Some(sig), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        anyhow::bail!("the signature of {name} is damaged");
    };
    if tag != SIG_TAG {
        anyhow::bail!("the signature of {name} is in a format this version doesn't know");
    }
    // The signature names its key; that key must be one Quiet Type trusts.
    let Some(public) = keys.iter().find(|k| key_id(k) == id) else {
        anyhow::bail!("{name} was signed with a different key ({id}), not Quiet Type's");
    };
    let sig = unhex(sig, 64).ok_or_else(|| anyhow::anyhow!("the signature of {name} is damaged"))?;
    UnparsedPublicKey::new(&ED25519, public)
        .verify(&statement(name, size, sha256), &sig)
        .map_err(|_| anyhow::anyhow!("the signature of {name} doesn't match: it isn't the file Quiet Type published"))
}

/// `verify_fingerprint` for bytes held in memory.
pub fn verify_file(keys: &[[u8; 32]], name: &str, bytes: &[u8], signature: &str) -> anyhow::Result<()> {
    verify_fingerprint(keys, name, bytes.len() as u64, &sha256_hex(bytes), signature)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signed_file_checks_out() {
        let key = SecretKey::generate().unwrap();
        let sig = key.sign_file("a.exe", b"installer bytes");
        verify_file(&[key.public()], "a.exe", b"installer bytes", &sig).unwrap();
    }

    #[test]
    fn a_changed_file_is_refused() {
        let key = SecretKey::generate().unwrap();
        let sig = key.sign_file("a.exe", b"installer bytes");
        let err = verify_file(&[key.public()], "a.exe", b"installer bytez", &sig).unwrap_err();
        assert!(err.to_string().contains("doesn't match"), "{err}");
    }

    #[test]
    fn a_renamed_file_is_refused() {
        let key = SecretKey::generate().unwrap();
        let sig = key.sign_file("QuietType-1.1.0-x64-setup.exe", b"x");
        assert!(verify_file(&[key.public()], "QuietType-1.1.1-x64-setup.exe", b"x", &sig).is_err());
    }

    #[test]
    fn another_key_is_refused() {
        let ours = SecretKey::generate().unwrap();
        let theirs = SecretKey::generate().unwrap();
        let sig = theirs.sign_file("a.exe", b"x");
        let err = verify_file(&[ours.public()], "a.exe", b"x", &sig).unwrap_err();
        assert!(err.to_string().contains("different key"), "{err}");
        // Even with our key's name written in, their signature doesn't pass.
        let forged = sig.replace(&key_id(&theirs.public()), &key_id(&ours.public()));
        assert!(verify_file(&[ours.public()], "a.exe", b"x", &forged).is_err());
    }

    #[test]
    fn damaged_or_missing_signatures_are_refused() {
        let key = SecretKey::generate().unwrap();
        let sig = key.sign_file("a.exe", b"x");
        for bad in ["", "   ", "quiet-type-signature-1", &sig[..sig.len() - 10], &format!("{sig} extra"), &sig.replace("signature-1", "signature-9")] {
            assert!(verify_file(&[key.public()], "a.exe", b"x", bad).is_err(), "accepted {bad:?}");
        }
        // One flipped character in the signature itself.
        let last = sig.trim_end().chars().last().unwrap();
        let flipped = format!("{}{}", &sig.trim_end()[..sig.trim_end().len() - 1], if last == '0' { '1' } else { '0' });
        assert!(verify_file(&[key.public()], "a.exe", b"x", &flipped).is_err());
    }

    #[test]
    fn the_key_file_opens_only_with_its_password() {
        let key = SecretKey::generate().unwrap();
        let text = key.lock("correct horse battery staple").unwrap();
        assert!(!text.contains(&hex(&key.seed)), "the private key is never written in the clear");
        let back = SecretKey::unlock(&text, "correct horse battery staple").unwrap();
        assert_eq!(back.public(), key.public());
        let err = SecretKey::unlock(&text, "correct horse battery stapler").unwrap_err();
        assert!(err.to_string().contains("wrong password"), "{err}");
        assert!(SecretKey::unlock("not a key", "x").is_err());
        assert!(SecretKey::unlock(&text.replace("rounds 600000", "rounds 10"), "correct horse battery staple").is_err());
    }

    #[test]
    fn a_file_signed_with_the_spare_key_checks_out() {
        let main = SecretKey::generate().unwrap();
        let spare = SecretKey::generate().unwrap();
        let trusted = [main.public(), spare.public()];
        verify_file(&trusted, "a.exe", b"x", &main.sign_file("a.exe", b"x")).unwrap();
        verify_file(&trusted, "a.exe", b"x", &spare.sign_file("a.exe", b"x")).unwrap();
        let stranger = SecretKey::generate().unwrap();
        assert!(verify_file(&trusted, "a.exe", b"x", &stranger.sign_file("a.exe", b"x")).is_err());
        assert!(verify_file(&[], "a.exe", b"x", &main.sign_file("a.exe", b"x")).is_err(), "no keys trusts nothing");
    }

    #[test]
    fn the_key_list_reads_one_key_per_line_and_refuses_damage() {
        let (a, b) = (hex(&[1u8; 32]), hex(&[2u8; 32]));
        assert_eq!(parse_keys("none\n").unwrap(), Vec::<[u8; 32]>::new());
        assert_eq!(parse_keys("").unwrap().len(), 0);
        assert_eq!(parse_keys(&format!("# main\n{a}\n\n# spare\n{b}\n")).unwrap(), vec![[1u8; 32], [2u8; 32]]);
        assert_eq!(parse_keys(&format!("{a}\r\n{a}\r\n")).unwrap().len(), 1, "a repeated key counts once");
        assert!(parse_keys(&format!("{a}\n{}\n", &b[..63])).is_none(), "a damaged line trusts nothing");
        assert!(parse_keys(&format!("{a} {b}\n")).is_none());
    }

    #[test]
    fn hex_round_trips_and_rejects_nonsense() {
        assert_eq!(unhex(&hex(&[0, 1, 254, 255]), 4).unwrap(), vec![0, 1, 254, 255]);
        assert!(unhex("abc", 2).is_none());
        assert!(unhex("zz", 1).is_none());
        assert!(unhex("é1", 1).is_none());
        assert!(public_from_hex(&"0".repeat(64)).is_some());
        assert!(public_from_hex(&"0".repeat(63)).is_none());
    }
}
