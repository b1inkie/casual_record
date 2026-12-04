use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const CONFIG: &str = include_str!("../../update-config.json");
pub const MAX_ARTIFACT: u64 = 128 * 1024 * 1024;
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    pub repository: String,
    pub public_key: String,
}
pub fn config() -> Config {
    serde_json::from_str(CONFIG).expect("Invalid built-in update config")
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub version: String,
    pub notes: String,
    pub published_at: String,
    pub platform: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}
#[derive(Clone)]
pub struct SignedManifest {
    pub raw: Vec<u8>,
    pub signature: String,
    pub manifest: Manifest,
}
impl SignedManifest {
    pub fn parse(
        raw: Vec<u8>,
        signature: String,
        public_key: &str,
        repository: &str,
    ) -> Result<Self, String> {
        if raw.len() > 256 * 1024 {
            return Err("更新清单过大。".into());
        }
        let key: [u8; 32] = STANDARD
            .decode(public_key)
            .map_err(|_| "更新公钥无效。")?
            .try_into()
            .map_err(|_| "更新公钥长度无效。")?;
        let sig = STANDARD
            .decode(signature.trim())
            .map_err(|_| "更新签名格式无效。")?;
        let sig = Signature::from_slice(&sig).map_err(|_| "更新签名长度无效。")?;
        VerifyingKey::from_bytes(&key)
            .map_err(|_| "更新公钥无效。")?
            .verify_strict(&raw, &sig)
            .map_err(|_| "更新签名校验失败，已拒绝此更新。")?;
        let manifest: Manifest =
            serde_json::from_slice(&raw).map_err(|e| format!("更新清单无效：{e}"))?;
        let version = Version::parse(&manifest.version).map_err(|_| "更新版本号无效。")?;
        if !version.pre.is_empty()
            || manifest.platform != "windows-x86_64"
            || manifest.size < 1024
            || manifest.size > MAX_ARTIFACT
            || manifest.notes.len() > 32 * 1024
            || manifest.sha256.len() != 64
            || !manifest.sha256.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err("更新平台、大小或摘要不符合要求。".into());
        }
        let url = reqwest::Url::parse(&manifest.url).map_err(|_| "更新下载地址无效。")?;
        let prefix = format!("/{repository}/releases/download/v{}/", manifest.version);
        if url.scheme() != "https"
            || url.host_str() != Some("github.com")
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || !url.path().starts_with(&prefix)
            || url.query().is_some()
            || url.fragment().is_some()
            || url
                .path()
                .strip_prefix(&prefix)
                .is_none_or(|name| name != "CasualRecord-windows-x64.exe")
        {
            return Err("更新必须来自指定仓库的正式 Release。".into());
        }
        Ok(Self {
            raw,
            signature,
            manifest,
        })
    }
    pub fn newer_than(&self, current: &str) -> Result<bool, String> {
        Ok(
            Version::parse(&self.manifest.version).map_err(|e| e.to_string())?
                > Version::parse(current).map_err(|e| e.to_string())?,
        )
    }
    pub fn verify_file(&self, path: &std::path::Path) -> Result<(), String> {
        use std::io::Read;
        let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() != self.manifest.size {
            return Err("更新文件长度不符，已拒绝安装。".into());
        }
        let mut hash = Sha256::new();
        let mut buffer = [0; 64 * 1024];
        loop {
            let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        if format!("{:x}", hash.finalize()) != self.manifest.sha256.to_lowercase() {
            return Err("更新文件 SHA-256 校验失败，已拒绝安装。".into());
        }
        // Check a PE x64 executable rather than trusting a filename/content type.
        use std::io::{Seek, SeekFrom};
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        let mut dos = [0; 64];
        file.read_exact(&mut dos).map_err(|e| e.to_string())?;
        if &dos[..2] != b"MZ" {
            return Err("更新文件不是 Windows 程序。".into());
        }
        let offset = u32::from_le_bytes(dos[60..64].try_into().unwrap()) as u64;
        if offset > self.manifest.size.saturating_sub(6) {
            return Err("更新文件 PE 头损坏。".into());
        }
        file.seek(SeekFrom::Start(offset))
            .map_err(|e| e.to_string())?;
        let mut pe = [0; 6];
        file.read_exact(&mut pe).map_err(|e| e.to_string())?;
        if &pe[..4] != b"PE\0\0" || u16::from_le_bytes(pe[4..].try_into().unwrap()) != 0x8664 {
            return Err("更新文件不是 Windows x64 程序。".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    fn signed(version: &str, url: Option<&str>) -> (Vec<u8>, String, String) {
        let key = SigningKey::from_bytes(&[42; 32]);
        let value=Manifest{version:version.into(),notes:"测试更新".into(),published_at:"2026-01-01T00:00:00Z".into(),platform:"windows-x86_64".into(),url:url.map(str::to_owned).unwrap_or(format!("https://github.com/b1inkie/casual_record/releases/download/v{version}/CasualRecord-windows-x64.exe")),size:4096,sha256:"a".repeat(64)};
        let raw = serde_json::to_vec(&value).unwrap();
        let sig = STANDARD.encode(key.sign(&raw).to_bytes());
        (raw, sig, STANDARD.encode(key.verifying_key().as_bytes()))
    }
    #[test]
    fn signed_stable_upgrade_only() {
        let (r, s, k) = signed("0.2.0", None);
        let m = SignedManifest::parse(r, s, &k, "b1inkie/casual_record").unwrap();
        assert!(m.newer_than("0.1.0").unwrap());
        assert!(!m.newer_than("0.2.0").unwrap());
        assert!(!m.newer_than("1.0.0").unwrap());
    }
    #[test]
    fn rejects_tampered_manifest_and_wrong_key() {
        let (mut r, s, k) = signed("0.2.0", None);
        r.push(b' ');
        assert!(SignedManifest::parse(r, s, &k, "b1inkie/casual_record").is_err());
        let (r, s, _) = signed("0.2.0", None);
        assert!(
            SignedManifest::parse(r, s, &STANDARD.encode([1; 32]), "b1inkie/casual_record")
                .is_err()
        );
    }
    #[test]
    fn rejects_foreign_hosts_repositories_versions_and_prereleases() {
        for url in ["http://github.com/b1inkie/casual_record/releases/download/v0.2.0/CasualRecord-windows-x64.exe","https://evil.example/update.exe","https://github.com/else/repo/releases/download/v0.2.0/CasualRecord-windows-x64.exe","https://github.com/b1inkie/casual_record/releases/download/v0.1.0/CasualRecord-windows-x64.exe"]{let(r,s,k)=signed("0.2.0",Some(url));assert!(SignedManifest::parse(r,s,&k,"b1inkie/casual_record").is_err());}
        let (r, s, k) = signed("0.2.0-beta.1", None);
        assert!(SignedManifest::parse(r, s, &k, "b1inkie/casual_record").is_err());
    }
    #[test]
    fn rejects_corrupt_or_missing_artifact() {
        let (r, s, k) = signed("0.2.0", None);
        let m = SignedManifest::parse(r, s, &k, "b1inkie/casual_record").unwrap();
        assert!(m
            .verify_file(std::path::Path::new("nonexistent-update-test.exe"))
            .is_err());
    }
}
