//! 第三方应用凭证的认证加密。
//!
//! 登录密码在 adm 用户体系里是单向 SM3，不能复用；这里保存的是网关需要还原的
//! 上游密码/token，因此使用 AES-256-GCM。主密钥只来自部署环境，绝不入库。
//!
//! 密文与 `app_id + owner + purpose` 绑定，避免把一行密文复制到另一应用或
//! 另一用户后仍可解密。错误信息不包含明文、密文或密钥材料。

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

const ENV_KEYS: &str = "APP_CREDENTIAL_MASTER_KEYS";
const ENV_KEY_FILE: &str = "APP_CREDENTIAL_MASTER_KEY_FILE";
const ENV_ACTIVE_VERSION: &str = "APP_CREDENTIAL_KEY_VERSION";
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CredentialOwner {
    Shared,
    User(i64),
}

impl CredentialOwner {
    fn aad_prefix(self) -> String {
        match self {
            Self::Shared => "shared".to_string(),
            Self::User(user_id) => format!("user:{user_id}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncryptedSecret {
    pub ciphertext: String,
    pub nonce: String,
    pub key_version: i32,
}

#[derive(Clone)]
pub struct CredentialCipher {
    keys: Arc<BTreeMap<i32, [u8; KEY_LEN]>>,
    active_version: i32,
}

impl fmt::Debug for CredentialCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CredentialCipher")
            .field("versions", &self.keys.keys().collect::<Vec<_>>())
            .field("active_version", &self.active_version)
            .finish()
    }
}

impl CredentialCipher {
    /// `entries` 每项形如 `(version, base64 编码的 32 字节密钥)`。
    pub fn from_entries(entries: &[(i32, String)], active_version: Option<i32>) -> Result<Self> {
        if entries.is_empty() {
            bail!("未配置应用凭证主密钥");
        }
        let mut keys = BTreeMap::new();
        for (version, encoded) in entries {
            if *version <= 0 {
                bail!("应用凭证主密钥版本必须为正整数");
            }
            let decoded = BASE64
                .decode(encoded.trim())
                .context("应用凭证主密钥不是合法 Base64")?;
            let bytes: [u8; KEY_LEN] = decoded
                .as_slice()
                .try_into()
                .map_err(|_| anyhow!("应用凭证主密钥必须为 32 字节"))?;
            if keys.insert(*version, bytes).is_some() {
                bail!("应用凭证主密钥版本重复: {version}");
            }
        }
        let active_version = match active_version {
            Some(version) => version,
            None => *keys.keys().next_back().expect("非空已检查"),
        };
        if !keys.contains_key(&active_version) {
            bail!("当前应用凭证主密钥版本不存在: {active_version}");
        }
        Ok(Self {
            keys: Arc::new(keys),
            active_version,
        })
    }

    /// 从 `APP_CREDENTIAL_MASTER_KEYS` 或 root-only 密钥文件读取。
    ///
    /// 格式均为逗号或换行分隔的 `版本:Base64密钥`，例如 `1:<base64>`。
    /// `APP_CREDENTIAL_KEY_VERSION` 未指定时使用最大版本。
    pub fn from_env() -> Result<Self> {
        let raw = match std::env::var(ENV_KEYS) {
            Ok(value) if !value.trim().is_empty() => value,
            _ => {
                let path = std::env::var(ENV_KEY_FILE).context(
                    "未配置 APP_CREDENTIAL_MASTER_KEYS 或 APP_CREDENTIAL_MASTER_KEY_FILE",
                )?;
                std::fs::read_to_string(&path)
                    .with_context(|| format!("读取应用凭证主密钥文件失败: {path}"))?
            }
        };
        let entries = parse_key_entries(&raw)?;
        let active = std::env::var(ENV_ACTIVE_VERSION)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| {
                v.parse::<i32>()
                    .context("APP_CREDENTIAL_KEY_VERSION 不是正整数")
            })
            .transpose()?;
        Self::from_entries(&entries, active)
    }

    pub fn active_version(&self) -> i32 {
        self.active_version
    }

    pub fn encrypt(
        &self,
        app_id: i64,
        owner: CredentialOwner,
        purpose: &str,
        plaintext: &str,
    ) -> Result<EncryptedSecret> {
        if plaintext.is_empty() {
            bail!("应用凭证秘密不能为空");
        }
        let key = self
            .keys
            .get(&self.active_version)
            .ok_or_else(|| anyhow!("当前应用凭证主密钥版本不可用"))?;
        let cipher = Aes256Gcm::new_from_slice(key).context("初始化应用凭证加密器失败")?;
        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| anyhow!("生成凭证随机 nonce 失败"))?;
        let aad = aad(app_id, owner, purpose);
        let ciphertext = cipher
            .encrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: plaintext.as_bytes(),
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("应用凭证加密失败"))?;
        Ok(EncryptedSecret {
            ciphertext: BASE64.encode(ciphertext),
            nonce: BASE64.encode(nonce_bytes),
            key_version: self.active_version,
        })
    }

    pub fn decrypt(
        &self,
        app_id: i64,
        owner: CredentialOwner,
        purpose: &str,
        encrypted: &EncryptedSecret,
    ) -> Result<String> {
        let key = self
            .keys
            .get(&encrypted.key_version)
            .ok_or_else(|| anyhow!("应用凭证主密钥版本 {} 未配置", encrypted.key_version))?;
        let cipher = Aes256Gcm::new_from_slice(key).context("初始化应用凭证解密器失败")?;
        let nonce_bytes = BASE64
            .decode(encrypted.nonce.trim())
            .context("凭证 nonce 编码无效")?;
        if nonce_bytes.len() != NONCE_LEN {
            bail!("凭证 nonce 长度无效");
        }
        let ciphertext = BASE64
            .decode(encrypted.ciphertext.trim())
            .context("凭证密文编码无效")?;
        let aad = aad(app_id, owner, purpose);
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(&nonce_bytes),
                Payload {
                    msg: &ciphertext,
                    aad: aad.as_bytes(),
                },
            )
            .map_err(|_| anyhow!("应用凭证解密失败：密钥不匹配或密文已被篡改"))?;
        String::from_utf8(plaintext).context("解密后的凭证不是合法 UTF-8")
    }
}

fn aad(app_id: i64, owner: CredentialOwner, purpose: &str) -> String {
    format!(
        "adm-app-credential:v1:{app_id}:{}:{purpose}",
        owner.aad_prefix()
    )
}

fn parse_key_entries(raw: &str) -> Result<Vec<(i32, String)>> {
    let mut entries = Vec::new();
    for line in raw.split([',', '\n', '\r']) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (version, key) = line
            .split_once(':')
            .ok_or_else(|| anyhow!("应用凭证主密钥条目必须使用 版本:Base64 格式"))?;
        let version = version.parse::<i32>().context("主密钥版本不是正整数")?;
        entries.push((version, key.trim().to_string()));
    }
    Ok(entries)
}

/// 离线生成新主密钥；输出只含密钥本身，调用方需通过安全通道保存。
pub fn generate_master_key() -> String {
    let mut key = [0u8; KEY_LEN];
    getrandom::fill(&mut key).expect("系统随机数生成失败");
    BASE64.encode(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cipher() -> CredentialCipher {
        CredentialCipher::from_entries(&[(1, BASE64.encode([7u8; KEY_LEN]))], Some(1)).unwrap()
    }

    #[test]
    fn round_trip_and_random_nonce() {
        let cipher = cipher();
        let first = cipher
            .encrypt(9, CredentialOwner::Shared, "secret", "p@ss")
            .unwrap();
        let second = cipher
            .encrypt(9, CredentialOwner::Shared, "secret", "p@ss")
            .unwrap();
        assert_ne!(first.ciphertext, second.ciphertext);
        assert_ne!(first.nonce, second.nonce);
        let plain = cipher
            .decrypt(9, CredentialOwner::Shared, "secret", &first)
            .unwrap();
        assert_eq!(plain, "p@ss");
    }

    #[test]
    fn rejects_wrong_app_owner_purpose_and_tampering() {
        let cipher = cipher();
        let encrypted = cipher
            .encrypt(9, CredentialOwner::User(2), "secret", "token")
            .unwrap();
        assert!(
            cipher
                .decrypt(10, CredentialOwner::User(2), "secret", &encrypted)
                .is_err()
        );
        assert!(
            cipher
                .decrypt(9, CredentialOwner::User(3), "secret", &encrypted)
                .is_err()
        );
        assert!(
            cipher
                .decrypt(9, CredentialOwner::User(2), "other", &encrypted)
                .is_err()
        );
        let mut tampered = encrypted.clone();
        tampered.ciphertext = BASE64.encode([0u8; 32]);
        assert!(
            cipher
                .decrypt(9, CredentialOwner::User(2), "secret", &tampered)
                .is_err()
        );
    }

    #[test]
    fn supports_key_rotation_and_rejects_missing_old_key() {
        let old = BASE64.encode([1u8; KEY_LEN]);
        let new = BASE64.encode([2u8; KEY_LEN]);
        let old_cipher = CredentialCipher::from_entries(&[(1, old)], Some(1)).unwrap();
        let encrypted = old_cipher
            .encrypt(1, CredentialOwner::Shared, "secret", "x")
            .unwrap();
        let rotated = CredentialCipher::from_entries(
            &[(1, BASE64.encode([1u8; KEY_LEN])), (2, new)],
            Some(2),
        )
        .unwrap();
        assert_eq!(encrypted.key_version, 1);
        assert_eq!(
            rotated
                .decrypt(1, CredentialOwner::Shared, "secret", &encrypted)
                .unwrap(),
            "x"
        );
        let new_encrypted = rotated
            .encrypt(1, CredentialOwner::Shared, "secret", "y")
            .unwrap();
        assert_eq!(new_encrypted.key_version, 2);
        let only_new =
            CredentialCipher::from_entries(&[(2, BASE64.encode([2u8; KEY_LEN]))], Some(2)).unwrap();
        assert!(
            only_new
                .decrypt(1, CredentialOwner::Shared, "secret", &encrypted)
                .is_err()
        );
    }

    #[test]
    fn generated_key_has_expected_length() {
        let encoded = generate_master_key();
        assert_eq!(BASE64.decode(encoded).unwrap().len(), KEY_LEN);
    }
}
