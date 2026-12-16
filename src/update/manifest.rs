//! The release list (block 27): one small file in every release, `quiet-type-update.json`,
//! naming the version and, for each system, the file to install with its size and SHA-256
//! fingerprint. It is signed like every other file, so trusting it means trusting the owner's
//! key, not GitHub's web page. Shared with `tools/update-key` (which writes it), like `sign.rs`.

use serde::{Deserialize, Serialize};

/// The release list's file name in a release.
pub const NAME: &str = "quiet-type-update.json";
/// Written in every list, so a list for some other program is never taken for ours.
const APP: &str = "quiet-type";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub app: String,
    pub version: String,
    pub files: Vec<FileEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Which system it installs on: "windows-x64", "mac-arm64" or "linux-x64-deb".
    pub platform: String,
    pub name: String,
    pub size: u64,
    pub sha256: String,
}

/// The system a release file is for, from its versioned name (as `scripts/` and CI name
/// them). The fixed-name copies the website links to (`QuietType-setup-x64.exe`,
/// `QuietType-mac-arm64.dmg`, ...) are not packages here: updates always use the versioned ones.
pub fn platform_of(name: &str) -> Option<&'static str> {
    // The part between prefix and suffix must be a version: it starts with a digit.
    let versioned = |prefix: &str, suffix: &str| {
        name.strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix(suffix))
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    };
    if versioned("QuietType-", "-x64-setup.exe") {
        Some("windows-x64")
    } else if versioned("QuietType-", "-mac-arm64.dmg") {
        Some("mac-arm64")
    } else if versioned("quiet-type_", "_amd64.deb") {
        Some("linux-x64-deb")
    } else {
        None
    }
}

/// A file name that is plain: letters, digits and . _ - only, so it can't name a folder,
/// another drive, or sneak a new line into what gets signed.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 200
        && !name.starts_with('.')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

impl Manifest {
    /// Makes the list for `version` from (file name, bytes size, fingerprint) of each package.
    pub fn build(version: &str, files: &[(String, u64, String)]) -> anyhow::Result<Manifest> {
        let mut out = Vec::new();
        for (name, size, sha256) in files {
            let platform = platform_of(name).ok_or_else(|| anyhow::anyhow!("{name}: not a Quiet Type package"))?;
            if out.iter().any(|f: &FileEntry| f.platform == platform) {
                anyhow::bail!("two packages for {platform}");
            }
            out.push(FileEntry { platform: platform.into(), name: name.clone(), size: *size, sha256: sha256.clone() });
        }
        let m = Manifest { app: APP.into(), version: version.into(), files: out };
        m.check()?;
        Ok(m)
    }

    /// Reads a list and checks it is well formed.
    pub fn parse(text: &str) -> anyhow::Result<Manifest> {
        let m: Manifest = serde_json::from_str(text).map_err(|e| anyhow::anyhow!("the release list is damaged: {e}"))?;
        m.check()?;
        Ok(m)
    }

    fn check(&self) -> anyhow::Result<()> {
        if self.app != APP {
            anyhow::bail!("the release list is for another program");
        }
        for f in &self.files {
            if !plain_name(&f.name) || platform_of(&f.name) != Some(f.platform.as_str()) {
                anyhow::bail!("the release list names a strange file: {:?}", f.name);
            }
            if f.sha256.len() != 64 || !f.sha256.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f')) {
                anyhow::bail!("the release list has a damaged fingerprint for {}", f.name);
            }
            if f.size == 0 {
                anyhow::bail!("the release list says {} is empty", f.name);
            }
        }
        Ok(())
    }

    /// The file for one system.
    pub fn for_platform(&self, platform: &str) -> Option<&FileEntry> {
        self.files.iter().find(|f| f.platform == platform)
    }

    /// The list as text, ready to write and sign.
    pub fn to_text(&self) -> String {
        serde_json::to_string_pretty(self).expect("a list is always valid JSON") + "\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    #[test]
    fn package_names_map_to_systems() {
        assert_eq!(platform_of("QuietType-1.1.0-x64-setup.exe"), Some("windows-x64"));
        assert_eq!(platform_of("QuietType-1.1.0-mac-arm64.dmg"), Some("mac-arm64"));
        assert_eq!(platform_of("quiet-type_1.1.0_amd64.deb"), Some("linux-x64-deb"));
        assert_eq!(platform_of("SHA256SUMS.txt"), None);
        // The website's fixed-name copies are never taken for packages.
        for fixed in ["QuietType-setup-x64.exe", "QuietType-mac-arm64.dmg", "quiet-type-linux-amd64.deb", "QuietType--mac-arm64.dmg"] {
            assert_eq!(platform_of(fixed), None, "{fixed}");
        }
    }

    #[test]
    fn a_built_list_reads_back() {
        let files = vec![
            ("QuietType-1.1.0-x64-setup.exe".to_string(), 10, SHA.to_string()),
            ("quiet-type_1.1.0_amd64.deb".to_string(), 20, SHA.to_string()),
        ];
        let m = Manifest::build("1.1.0", &files).unwrap();
        let back = Manifest::parse(&m.to_text()).unwrap();
        assert_eq!(back, m);
        assert_eq!(back.for_platform("linux-x64-deb").unwrap().size, 20);
        assert!(back.for_platform("mac-arm64").is_none());
    }

    #[test]
    fn strange_lists_are_refused() {
        let good = Manifest::build("1.1.0", &[("QuietType-1.1.0-x64-setup.exe".into(), 10, SHA.into())]).unwrap();
        let mut other = good.clone();
        other.app = "something-else".into();
        let mut path = good.clone();
        path.files[0].name = "..\\..\\QuietType-1-x64-setup.exe".into();
        let mut wrong_system = good.clone();
        wrong_system.files[0].platform = "mac-arm64".into();
        let mut bad_sha = good.clone();
        bad_sha.files[0].sha256 = "XYZ".into();
        for m in [other, path, wrong_system, bad_sha] {
            assert!(Manifest::parse(&m.to_text()).is_err(), "accepted {m:?}");
        }
        assert!(Manifest::parse("{").is_err());
        assert!(Manifest::build("1.1.0", &[("notes.txt".into(), 1, SHA.into())]).is_err());
    }

    #[test]
    fn plain_names_only() {
        assert!(plain_name("quiet-type_1.1.0_amd64.deb"));
        for bad in ["", ".hidden", "a/b", "a\\b", "a\nb", "C:x", "a b"] {
            assert!(!plain_name(bad), "{bad:?}");
        }
    }
}
