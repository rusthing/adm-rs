//! # ES512 签名密钥的加载、自动生成与热轮换
//!
//! ## 为什么不在 `adm_option` 表里
//!
//! 那是一张业务参数表：会出现在系统参数列表、数据导出、库备份和慢查询日志里。
//! 私钥属于基础设施凭据，放在表里等于把密级降到和「登录失败阈值」同级。
//!
//! ## 密钥从哪来（按优先级）
//!
//! 1. `[adm] jwt-private-key` —— 内联 PEM，或指向 PEM 文件的路径。
//!    生产推荐把它放进配置中心的**独立配置文件**（例如 `adm-jwt.toml`，
//!    与 `adm-svr.toml` 分开授权、分开轮换），或写文件路径指向挂载的密钥卷。
//! 2. `[adm] jwt-private-key-file` —— 本机密钥文件，默认 `config/adm-jwt.pem`。
//! 3. 都没有 —— **自动生成**一对 P-521 密钥：写入 (2)（权限 0600），
//!    公钥打进日志，同时由 `GET /adm/auth/public-key` 暴露，粘到 uiam
//!    网关表单的「验签公钥」里即可。
//!
//! ## 热轮换
//!
//! 快照存在 `ArcSwapOption` 里，选项缓存的周期刷新会调用 [`reload`] 重新读一遍
//! 配置与密钥文件：换私钥不用重启，下一次签发就用新的。公钥只在**指纹变化**时
//! 打一条日志，不会每分钟刷屏。
//!
//! ## 自动生成的取舍
//!
//! 自动生成的私钥写在本地文件里，容器若没有持久卷，重启就会换一对新密钥——
//! 结果是「重启后所有人掉登录，且网关里的公钥要跟着换」。生产要么把
//! `config/adm-jwt.pem` 挂成持久卷，要么把 PEM 明确写进配置。文件写不进去时
//! 只在内存里生成，日志会明确警告这个后果。

use arc_swap::ArcSwapOption;
use robotech::env::APP_ENV;
use robotech::svc::SvcError;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::{info, warn};
use wheel_rs::jwt_es512::{self, SigningKey, VerifyingKey};

/// 默认私钥文件名（相对应用目录）
pub const DEFAULT_KEY_FILE: &str = "config/adm-jwt.pem";

/// 签名密钥快照。`Err` 也缓存下来，避免每次签发都重复解析同一个坏 PEM。
static SIGNING_KEY: ArcSwapOption<Result<Arc<SigningKey>, Arc<str>>> = ArcSwapOption::const_empty();
/// 与快照配套的公钥 PEM（SPKI），供 `/adm/auth/public-key` 与日志使用
static PUBLIC_KEY: ArcSwapOption<String> = ArcSwapOption::const_empty();
/// 上一次打日志时的公钥内容，用于「只在密钥变化时打印」
static LOGGED_PUBLIC_KEY: ArcSwapOption<String> = ArcSwapOption::const_empty();
/// 密钥来源说明（配置内联 / 文件 / 自动生成），供接口展示
static KEY_SOURCE: ArcSwapOption<String> = ArcSwapOption::const_empty();

/// # 重新加载签名密钥
///
/// 选项缓存每次重建都会调用：配置文件换了私钥、密钥文件被轮换，下一次签发就生效。
/// 解析失败只记在快照里（签发时报 500）并告警一次，不反复打日志。
pub fn reload() {
    let (pem, source) = match resolve_pem() {
        Ok(resolved) => resolved,
        Err(e) => {
            warn!("ES512 签名密钥不可用：{e}");
            SIGNING_KEY.store(Some(Arc::new(Err(e.into()))));
            PUBLIC_KEY.store(None);
            return;
        }
    };

    match jwt_es512::load_signing_key(&pem) {
        Ok(key) => {
            let public = jwt_es512::public_key_pem(&key).unwrap_or_default();
            let changed = LOGGED_PUBLIC_KEY
                .load_full()
                .map(|last| last.as_str() != public.as_str())
                .unwrap_or(true);
            if changed {
                info!(
                    "ES512 签名密钥已加载（{source}），公钥如下，请确认网关 [auth].public-key 与之一致：\n{public}"
                );
                LOGGED_PUBLIC_KEY.store(Some(Arc::new(public.clone())));
            }
            PUBLIC_KEY.store(Some(Arc::new(public)));
            KEY_SOURCE.store(Some(Arc::new(source)));
            SIGNING_KEY.store(Some(Arc::new(Ok(Arc::new(key)))));
        }
        Err(e) => {
            warn!("解析 ES512 私钥失败（{source}）：{e}");
            SIGNING_KEY.store(Some(Arc::new(Err(
                format!("解析 ES512 私钥失败: {e}").into()
            ))));
            PUBLIC_KEY.store(None);
            KEY_SOURCE.store(Some(Arc::new(source)));
        }
    }
}

/// # 取当前签名密钥
///
/// 快照尚未建立时（如单元测试直接调签发）现场加载一次。
#[allow(clippy::result_large_err)]
pub fn signing_key() -> Result<Arc<SigningKey>, SvcError> {
    let cached = match SIGNING_KEY.load_full() {
        Some(cached) => cached,
        None => {
            reload();
            SIGNING_KEY
                .load_full()
                .ok_or_else(|| SvcError::Runtime(anyhow::anyhow!("签名密钥快照未建立")))?
        }
    };
    cached
        .as_ref()
        .as_ref()
        .map(|key| key.clone())
        .map_err(|e| SvcError::Runtime(anyhow::anyhow!("{e}")))
}

/// # 当前公钥 PEM（SPKI）
///
/// 密钥不可用时返回 `None`：宁可返回空，也不要给出一把和实际签名不匹配的公钥。
pub fn public_key_pem() -> Option<String> {
    PUBLIC_KEY.load_full().map(|pem| pem.as_ref().clone())
}

/// # 当前密钥来源说明
///
/// 例如「文件 config/adm-jwt.pem」「配置内联 PEM」「自动生成并写入 …」。
pub fn key_source() -> Option<String> {
    KEY_SOURCE.load_full().map(|s| s.as_ref().clone())
}

/// # 从令牌里取出会话 ID（`jti`）
///
/// 登出用：会话 ID 只能自己从令牌里验出来。网关虽然把 `X-Session-Id` 透传给
/// 下游做操作审计，但那条路可能不存在（免认证路由、内网直连），而且请求头是
/// 调用方可以塞的，不能用来踢人。**必须验签**，否则任何人都能拿别人的会话 ID
/// 把对方下线；令牌过期也验不过，但那时 Redis 键已经随 TTL 消失，本来也没得删。
pub fn token_jti(token: &str) -> Option<u64> {
    let key = signing_key().ok()?;
    let verifying: VerifyingKey = *key.verifying_key();
    let claims =
        jwt_es512::verify(token, &verifying, &crate::utils::get_jwt_aud(), "access").ok()?;
    jwt_es512::claim_str(&claims, "jti").ok()?.parse().ok()
}

/// 私钥 PEM 的来源解析
fn resolve_pem() -> Result<(String, String), String> {
    let config = crate::config::get_adm_config().map_err(|e| format!("读取 adm 配置失败: {e}"))?;

    let inline = config.jwt_private_key.trim();
    if !inline.is_empty() {
        // 以 -----BEGIN 开头视为 PEM，否则当作文件路径（兼容旧写法）
        if inline.starts_with("-----BEGIN") {
            return Ok((inline.to_string(), "配置内联 PEM".to_string()));
        }
        let path = PathBuf::from(inline);
        let pem = std::fs::read_to_string(&path).map_err(|e| {
            format!(
                "读取 jwt-private-key 指向的文件 {} 失败: {e}",
                path.display()
            )
        })?;
        return Ok((pem, format!("文件 {}", path.display())));
    }

    let path = resolve_key_path(&config.jwt_private_key_file);
    if path.exists() {
        let pem = std::fs::read_to_string(&path)
            .map_err(|e| format!("读取密钥文件 {} 失败: {e}", path.display()))?;
        if !pem.trim().is_empty() {
            return Ok((pem, format!("文件 {}", path.display())));
        }
    }

    generate_and_persist(&path)
}

/// # 把相对路径钉在应用目录上
///
/// 服务通常由 systemd / 容器以别的 cwd 启动，用相对路径会读到意料之外的位置。
fn resolve_key_path(configured: &str) -> PathBuf {
    let configured = configured.trim();
    let raw = if configured.is_empty() {
        DEFAULT_KEY_FILE
    } else {
        configured
    };
    let path = Path::new(raw);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match APP_ENV.get() {
        Some(env) => env.app_dir.join(path),
        None => path.to_path_buf(),
    }
}

/// 生成一对 P-521 密钥并尽量落盘
fn generate_and_persist(path: &Path) -> Result<(String, String), String> {
    let pem = generate_pem()?;
    match write_private_key(path, &pem) {
        Ok(()) => {
            warn!(
                "未配置 ES512 私钥，已自动生成一对新密钥并写入 {}。\
                 请把日志里的公钥（或 GET /adm/auth/public-key）同步到网关 [auth].public-key；\
                 容器部署请把这个文件挂成持久卷，否则重启会换密钥。",
                path.display()
            );
            Ok((pem, format!("自动生成并写入 {}", path.display())))
        }
        // 文件已存在 = 另一个副本刚生成完，用它的，避免两边各签一套
        Err(WriteError::Exists) => {
            let existing = std::fs::read_to_string(path)
                .map_err(|e| format!("读取并发生成的密钥文件 {} 失败: {e}", path.display()))?;
            Ok((existing, format!("文件 {}", path.display())))
        }
        Err(WriteError::Io(e)) => {
            warn!(
                "自动生成的 ES512 私钥写入 {} 失败（{e}），只在内存里生效：\
                 重启后所有令牌立即失效，且网关公钥必须跟着一起换。",
                path.display()
            );
            Ok((pem, "自动生成（未落盘，重启失效）".to_string()))
        }
    }
}

enum WriteError {
    /// 文件已被别的副本创建
    Exists,
    Io(std::io::Error),
}

/// 写私钥文件：父目录按需创建，权限 0600，且**不覆盖**已有文件
fn write_private_key(path: &Path, pem: &str) -> Result<(), WriteError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = std::fs::create_dir_all(parent)
    {
        return Err(WriteError::Io(e));
    }

    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    match options.open(path) {
        Ok(mut file) => {
            std::io::Write::write_all(&mut file, pem.as_bytes()).map_err(WriteError::Io)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(WriteError::Exists),
        Err(e) => Err(WriteError::Io(e)),
    }
}

/// 生成 P-521 私钥的 PKCS#8 PEM
fn generate_pem() -> Result<String, String> {
    use getrandom::SysRng;
    use p521::SecretKey;
    use p521::elliptic_curve::Generate;
    use p521::elliptic_curve::pkcs8::{EncodePrivateKey, LineEnding};

    // p521 0.14 的 RNG 是 rand_core 0.10 的 TryCryptoRng：SysRng 直接读系统熵源，
    // 不要用 rand 0.9 的 ThreadRng（那是 rand_core 0.9，trait 不兼容）。
    let secret = SecretKey::try_generate_from_rng(&mut SysRng)
        .map_err(|e| format!("生成 P-521 私钥失败: {e}"))?;
    secret
        .to_pkcs8_pem(LineEnding::LF)
        .map(|pem| pem.to_string())
        .map_err(|e| format!("生成 P-521 私钥失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 生成的私钥能被加载、能导出公钥，且两次生成不同
    #[test]
    fn 自动生成的密钥可用且唯一() {
        let first = generate_pem().expect("生成私钥");
        let second = generate_pem().expect("生成私钥");
        assert_ne!(first, second);
        assert!(first.starts_with("-----BEGIN PRIVATE KEY-----"));

        let key = jwt_es512::load_signing_key(&first).expect("加载私钥");
        let public = jwt_es512::public_key_pem(&key).expect("导出公钥");
        assert!(public.starts_with("-----BEGIN PUBLIC KEY-----"));
        // 公钥能用于验签
        let verifying = jwt_es512::load_verifying_key(&public).expect("加载公钥");
        let claims = serde_json::json!({
            "sub": "1", "jti": "9", "typ": "access", "aud": "x",
            "exp": wheel_rs::time_utils::now_ms() / 1000 + 60
        });
        let token = jwt_es512::sign(&claims, &key).expect("签令牌");
        let parsed = jwt_es512::verify(&token, &verifying, "x", "access").expect("验签");
        assert_eq!(jwt_es512::claim_str(&parsed, "jti").unwrap(), "9");
    }

    /// 已有密钥文件时生成不会覆盖它（多副本并发首启的收敛点）
    #[test]
    fn 生成不覆盖已有文件() {
        let dir = std::env::temp_dir().join(format!("adm_jwt_key_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("k.pem");
        let _ = std::fs::remove_file(&path);

        let pem = generate_pem().unwrap();
        assert!(matches!(write_private_key(&path, &pem), Ok(())));
        match write_private_key(&path, "other") {
            Err(WriteError::Exists) => {}
            _ => panic!("第二次写必须报 Exists，不能覆盖"),
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), pem);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "私钥文件必须只有属主可读写");
        }
        std::fs::remove_dir_all(&dir).ok();
    }
}
