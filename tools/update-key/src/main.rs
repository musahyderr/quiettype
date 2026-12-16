//! update-key: makes Quiet Type's update key and signs a release with it (block 27).
//!
//!   update-key new <key file>         makes a new key, locked with a password read from the
//!                                     first line of input; prints its public half
//!   update-key public <key file>      prints a key's public half (asks for its password)
//!   update-key sign <version> <dir>   writes the release list for the packages in <dir> and a
//!                                     .sig beside every file. The key comes from the
//!                                     QT_UPDATE_KEY variable (its text) or --key <file>; the
//!                                     password from QT_UPDATE_KEY_PASSWORD or the first input line
//!   update-key verify <dir>           checks every signature in <dir> with the key built into
//!                                     Quiet Type (src/update/update-key.pub)
//!
//! It never prints the private key or the password.

#[allow(dead_code)] // the app uses the rest
#[path = "../../../src/update/sign.rs"]
mod sign;
#[allow(dead_code)]
#[path = "../../../src/update/manifest.rs"]
mod manifest;

use std::fs::File;
use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

use anyhow::Context;
use sha2::{Digest, Sha256};

/// The public keys built into Quiet Type: signing with any other key is refused.
const BUILT_IN: &str = include_str!("../../../src/update/update-key.pub");

fn main() {
    if let Err(e) = run() {
        eprintln!("update-key: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).map(String::as_str).ok_or_else(|| anyhow::anyhow!("missing argument; see the top of tools/update-key/src/main.rs"));
    match arg(0)? {
        "new" => {
            let path = PathBuf::from(arg(1)?);
            if path.exists() {
                anyhow::bail!("{} already exists: a key is never overwritten", path.display());
            }
            let password = typed_password()?;
            if password.chars().count() < sign::MIN_PASSWORD {
                anyhow::bail!("the password must be at least {} characters", sign::MIN_PASSWORD);
            }
            let key = sign::SecretKey::generate()?;
            let text = key.lock(&password)?;
            // create_new: never replaces a file that appeared meanwhile.
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
                .with_context(|| format!("writing {}", path.display()))?;
            // Read it back and open it, to be sure the file on disk works with this password.
            let back = sign::SecretKey::unlock(&std::fs::read_to_string(&path)?, &password)?;
            anyhow::ensure!(back.public() == key.public(), "the saved key doesn't read back");
            println!("{}", sign::hex(&key.public()));
        }
        "public" => {
            let key = sign::SecretKey::unlock(&std::fs::read_to_string(arg(1)?)?, &typed_password()?)?;
            println!("{}", sign::hex(&key.public()));
        }
        "sign" => {
            let version = arg(1)?.trim_start_matches('v').to_string();
            let dir = PathBuf::from(arg(2)?);
            let text = match std::env::var("QT_UPDATE_KEY") {
                Ok(t) if !t.trim().is_empty() => t,
                _ => {
                    let at = args.iter().position(|a| a == "--key").ok_or_else(|| anyhow::anyhow!("no key: set QT_UPDATE_KEY or pass --key <file>"))?;
                    std::fs::read_to_string(arg(at + 1)?)?
                }
            };
            let key = sign::SecretKey::unlock(&text, &password()?)?;
            let built_in = built_in()?;
            if !built_in.contains(&key.public()) {
                anyhow::bail!("this key isn't one built into Quiet Type (src/update/update-key.pub); nothing was signed");
            }
            let signed = sign_dir(&key, &version, &dir)?;
            verify_dir(&built_in, &dir)?;
            println!("Signed {signed} files for Quiet Type {version}, and checked them with the built-in key.");
        }
        "verify" => {
            let n = verify_dir(&built_in()?, Path::new(arg(1)?))?;
            println!("All {n} signatures check out.");
        }
        other => anyhow::bail!("unknown command {other:?}; see the top of tools/update-key/src/main.rs"),
    }
    Ok(())
}

fn built_in() -> anyhow::Result<Vec<[u8; 32]>> {
    let keys = sign::parse_keys(BUILT_IN).ok_or_else(|| anyhow::anyhow!("src/update/update-key.pub is damaged"))?;
    anyhow::ensure!(!keys.is_empty(), "Quiet Type has no update key built in yet (src/update/update-key.pub)");
    Ok(keys)
}

/// The password for signing: QT_UPDATE_KEY_PASSWORD (CI), else the first line of input.
/// Never an argument, which other programs on the computer could see.
fn password() -> anyhow::Result<String> {
    if let Ok(p) = std::env::var("QT_UPDATE_KEY_PASSWORD") {
        if !p.is_empty() {
            return Ok(p);
        }
    }
    typed_password()
}

/// The password from the first line of input only. Making a key never takes it from the
/// environment, so a leftover QT_UPDATE_KEY_PASSWORD can't lock a new key with the wrong one.
fn typed_password() -> anyhow::Result<String> {
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    let p = line.trim_end_matches(['\r', '\n']).to_string();
    anyhow::ensure!(!p.is_empty(), "no password given");
    Ok(p)
}

/// The size and SHA-256 fingerprint of a file, read in pieces (installers are big).
fn fingerprint(path: &Path) -> anyhow::Result<(u64, String)> {
    let mut f = File::open(path).with_context(|| format!("reading {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        size += n as u64;
    }
    Ok((size, sign::hex(&hasher.finalize())))
}

/// The files in `dir` to sign or check: plain files, not signatures, sorted by name.
fn files_in(dir: &Path) -> anyhow::Result<Vec<String>> {
    let mut names = Vec::new();
    for e in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let e = e?;
        let name = e.file_name().to_string_lossy().to_string();
        if e.file_type()?.is_file() && !name.ends_with(".sig") {
            anyhow::ensure!(manifest::plain_name(&name), "{name:?}: release file names use only letters, digits and . _ -");
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

/// Writes the release list for the packages in `dir`, then a signature beside every file.
fn sign_dir(key: &sign::SecretKey, version: &str, dir: &Path) -> anyhow::Result<usize> {
    let names: Vec<String> = files_in(dir)?.into_iter().filter(|n| n != manifest::NAME).collect();
    let mut packages = Vec::new();
    for name in names.iter().filter(|n| manifest::platform_of(n).is_some()) {
        // A package from another version must never go into this version's list.
        anyhow::ensure!(name.contains(&format!("-{version}-")) || name.contains(&format!("_{version}_")), "{name} isn't a {version} package");
        let (size, sha) = fingerprint(&dir.join(name))?;
        packages.push((name.clone(), size, sha));
    }
    anyhow::ensure!(!packages.is_empty(), "no Quiet Type packages in {}", dir.display());
    let list = manifest::Manifest::build(version, &packages)?;
    std::fs::write(dir.join(manifest::NAME), list.to_text())?;
    let mut count = 0;
    for name in names.iter().map(String::as_str).chain([manifest::NAME]) {
        let (size, sha) = fingerprint(&dir.join(name))?;
        std::fs::write(dir.join(format!("{name}.sig")), key.sign_fingerprint(name, size, &sha))?;
        println!("  signed {name}");
        count += 1;
    }
    Ok(count)
}

/// Checks every file's signature, and that the release list matches the packages.
fn verify_dir(keys: &[[u8; 32]], dir: &Path) -> anyhow::Result<usize> {
    let names = files_in(dir)?;
    anyhow::ensure!(names.iter().any(|n| n == manifest::NAME), "no release list ({}) in {}", manifest::NAME, dir.display());
    for name in &names {
        let (size, sha) = fingerprint(&dir.join(name))?;
        let sig = std::fs::read_to_string(dir.join(format!("{name}.sig"))).with_context(|| format!("{name} has no signature"))?;
        sign::verify_fingerprint(keys, name, size, &sha, &sig)?;
    }
    let list = manifest::Manifest::parse(&std::fs::read_to_string(dir.join(manifest::NAME))?)?;
    for f in &list.files {
        let (size, sha) = fingerprint(&dir.join(&f.name))?;
        anyhow::ensure!(size == f.size && sha == f.sha256, "{} doesn't match the release list", f.name);
    }
    Ok(names.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(dir: &Path) {
        std::fs::write(dir.join("QuietType-1.1.1-x64-setup.exe"), b"windows").unwrap();
        std::fs::write(dir.join("quiet-type_1.1.1_amd64.deb"), b"linux").unwrap();
        std::fs::write(dir.join("SHA256SUMS.txt"), b"sums").unwrap();
    }

    #[test]
    fn a_signed_release_verifies_and_a_changed_one_does_not() {
        let dir = tempfile::tempdir().unwrap();
        release(dir.path());
        let key = sign::SecretKey::generate().unwrap();
        assert_eq!(sign_dir(&key, "1.1.1", dir.path()).unwrap(), 4);
        assert_eq!(verify_dir(&[key.public()], dir.path()).unwrap(), 4);
        let list = manifest::Manifest::parse(&std::fs::read_to_string(dir.path().join(manifest::NAME)).unwrap()).unwrap();
        assert_eq!(list.version, "1.1.1");
        assert_eq!(list.files.len(), 2);
        // Another key can't vouch for it; a changed file fails.
        assert!(verify_dir(&[sign::SecretKey::generate().unwrap().public()], dir.path()).is_err());
        std::fs::write(dir.path().join("quiet-type_1.1.1_amd64.deb"), b"linuX").unwrap();
        assert!(verify_dir(&[key.public()], dir.path()).is_err());
    }

    #[test]
    fn an_old_package_is_never_signed_into_a_new_list() {
        let dir = tempfile::tempdir().unwrap();
        release(dir.path());
        let key = sign::SecretKey::generate().unwrap();
        assert!(sign_dir(&key, "1.2.0", dir.path()).is_err());
        assert!(!dir.path().join(manifest::NAME).exists());
    }

    #[test]
    fn a_missing_signature_fails_the_check() {
        let dir = tempfile::tempdir().unwrap();
        release(dir.path());
        let key = sign::SecretKey::generate().unwrap();
        sign_dir(&key, "1.1.1", dir.path()).unwrap();
        std::fs::remove_file(dir.path().join("SHA256SUMS.txt.sig")).unwrap();
        assert!(verify_dir(&[key.public()], dir.path()).is_err());
    }
}
