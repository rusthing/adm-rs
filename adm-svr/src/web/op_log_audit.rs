//! 受保护写接口的统一操作审计。
//!
//! 历史实现只在口令二次确认等少数处理器里手工写 `adm_op_log`，普通新增、修改、
//! 删除成功后没有任何记录。这里在 `require_auth` 的响应出口统一补记录：
//! - 只记 POST / PUT / DELETE；查询与内部 `/sync` 不经过该中间件；
//! - 只记统一响应 `result == 1` 的业务成功，参数错误、警告、失败不记成功；
//! - 操作类型与主体取自权限注册表，避免各控制器各写一套名称；
//! - 不读取、不保存请求体，口令和人员资料不会进入审计备注；
//! - 审计失败只打 error，不回滚已提交业务，也不把成功响应改成失败。
//!
//! 登录、登出、口令二次确认由各自链路记录登录日志或手工操作审计，且不经过
//! `require_auth`，因此不会在这里重复记录。

use crate::dao::AdmOpLogDao;
use crate::mo::adm_op_log;
use crate::utils::{operation_name, perm_registry};
use axum::body::{Body, HttpBody, to_bytes};
use axum::http::{HeaderMap, Method, header::CONTENT_TYPE};
use axum::response::Response;
use sea_orm::{ActiveValue::NotSet, Set};
use tracing::{error, warn};

const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_TITLE_CHARS: usize = 50;
const MAX_URN_CHARS: usize = 100;

/// 是否需要尝试审计。路由模板在鉴权前由 `MatchedPath` 取得。
pub fn should_audit(method: &Method) -> bool {
    matches!(method, &Method::POST | &Method::PUT | &Method::DELETE)
}

/// 从统一响应 JSON 判断是否业务成功。非 JSON / 结构不符一律不记成功。
pub fn is_success_json(bytes: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(bytes)
        .ok()
        .and_then(|value| value.get("result").and_then(serde_json::Value::as_i64))
        == Some(1)
}

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

/// 某些 POST 路径在权限上归“新增/修改”，但业务动作需要更准确地展示。
/// 返回值为 `(adm_op_type.code, 标题)`；编码必须已存在于 adm_op_type。
fn resolve_action(urn: &str, perm_op: &str, subject: &str) -> (String, String) {
    let path = urn.split_once(':').map(|(_, path)| path).unwrap_or(urn);
    if path.ends_with("/ref/resync") {
        return ("sync".to_string(), "重同步菜单引用".to_string());
    }
    if path.ends_with("/ref/import") {
        return ("add".to_string(), "导入菜单引用".to_string());
    }
    if path == "/adm/menu/ref" && urn.starts_with("POST:") {
        return ("add".to_string(), "新增菜单引用".to_string());
    }
    if path.ends_with("/reset-password") {
        return ("reset_password".to_string(), format!("重置{subject}口令"));
    }
    if path.ends_with("/unlock") {
        return ("unlock".to_string(), format!("解锁{subject}"));
    }
    if path.ends_with("/session-ttl") {
        return (
            "session_ttl".to_string(),
            format!("配置{subject}会话有效期"),
        );
    }
    if path.ends_with("/reorder") {
        return ("modify".to_string(), format!("{subject}排序"));
    }
    if path.ends_with("/batch-enabled") {
        return ("modify".to_string(), format!("批量修改{subject}状态"));
    }
    if path.ends_with("/access/config") {
        return ("modify".to_string(), "修改应用访问认证策略".to_string());
    }
    if path.ends_with("/access/shared") || path.ends_with("/access/shared-v2") {
        return ("modify".to_string(), "更新应用共享凭证".to_string());
    }
    (
        perm_op.to_string(),
        format!("{}{subject}", operation_name(perm_op)),
    )
}

/// 生成 `adm_op_log` 的标题与 URN；权限表尚未装配或 URN 未登记时返回 None。
pub fn audit_metadata(urn: &str) -> Option<(String, String, String)> {
    // 个人凭证接口只要求登录、不挂管理权限 URN；仍需记录“谁在何时改了自己的凭证”。
    // 这里只写固定标题和 URN，不读取请求体，因此密码/token 不会进入审计。
    if urn.starts_with("PUT:/adm/my/app-access/") {
        return Some((
            "modify".to_string(),
            "更新我的应用凭证".to_string(),
            truncate_chars(urn, MAX_URN_CHARS),
        ));
    }
    if urn.starts_with("DELETE:/adm/my/app-access/") {
        return Some((
            "delete".to_string(),
            "删除我的应用凭证".to_string(),
            truncate_chars(urn, MAX_URN_CHARS),
        ));
    }
    let registry = perm_registry()?;
    let perm_id = registry.by_urn(urn)?;
    let perm = registry.by_id(perm_id)?;
    // `subject` 本身就是中文主体（如「首页配置」「用户」）；`name` 通常是
    // 「修改首页配置」这类已包含动作的展示名，不能再当前缀拆一次。
    let subject = perm.subject.trim();
    let subject = if subject.is_empty() {
        perm.name.trim()
    } else {
        subject
    };
    let (op_type_code, title) = resolve_action(urn, &perm.op_type_code, subject);
    let title = truncate_chars(&title, MAX_TITLE_CHARS);
    let op_urn = truncate_chars(urn, MAX_URN_CHARS);
    Some((op_type_code, title, op_urn))
}

fn is_json_response(headers: &HeaderMap) -> bool {
    headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .unwrap_or("")
                .trim()
                .eq_ignore_ascii_case("application/json")
        })
}

/// 写入一条手工操作审计（二进制响应 / 非 JSON 响应无法走统一响应拦截时使用）。
///
/// 审计失败只打 error，不影响已经成功的业务结果。
pub async fn record_manual_audit(
    user_id: u64,
    session_id: Option<u64>,
    op_type_code: &str,
    op_title: &str,
    op_urn: &str,
    remark: Option<String>,
) {
    if user_id == 0 {
        return;
    }
    let audit = adm_op_log::ActiveModel {
        id: NotSet,
        user_id: Set(user_id as i64),
        op_type_code: Set(op_type_code.to_string()),
        op_title: Set(truncate_chars(op_title, MAX_TITLE_CHARS)),
        op_urn: Set(truncate_chars(op_urn, MAX_URN_CHARS)),
        remark: Set(remark),
        login_log_id: Set(session_id.map(|id| id as i64)),
        creater_id: Set(user_id as i64),
        create_ms: NotSet,
        updater_id: Set(user_id as i64),
        update_ms: NotSet,
    };
    match robotech::db::get_db_conn() {
        Ok(db) => {
            if let Err(error) = AdmOpLogDao::insert(audit, db.as_ref()).await {
                error!("[adm] 写入操作日志失败 user_id={user_id} urn={op_urn}: {error}");
            }
        }
        Err(error) => {
            error!(
                "[adm] 获取数据库连接失败，未写操作日志 user_id={user_id} urn={op_urn}: {error}"
            );
        }
    }
}

/// 在业务响应生成后记录审计，并把响应原样还给调用方。
///
/// `session_id` 是网关注入的 `X-Session-Id`（`adm_login_log.id`）：有了它，
/// 一条操作就能顺着 `login_log_id` 回到具体设备、端类型和登录 IP。
/// 内网直连或免登录路由拿不到它，写空即可，不影响这条审计的其余字段。
pub async fn audit_response(
    user_id: u64,
    session_id: Option<u64>,
    urn: Option<String>,
    response: Response,
) -> Response {
    let Some(urn) = urn else { return response };
    // dev-bypass / 内部系统上下文可能为 0；adm_op_log.user_id 有 adm_user 外键，
    // 不能构造一条必然失败的审计。真实用户请求的 ID 均大于 0。
    if user_id == 0 {
        return response;
    }
    if !is_json_response(response.headers()) {
        return response;
    }
    // 大响应（批量删除返回、导出等）不进入内存解析，也不改变原响应。
    if response
        .body()
        .size_hint()
        .upper()
        .is_some_and(|size| size > MAX_RESPONSE_BYTES as u64)
    {
        return response;
    }

    let (parts, body) = response.into_parts();
    let bytes = match to_bytes(body, MAX_RESPONSE_BYTES).await {
        Ok(bytes) => bytes,
        Err(error) => {
            error!("[adm] 读取操作审计响应体失败，本次不记录 urn={urn}: {error}");
            return Response::from_parts(parts, Body::empty());
        }
    };

    if is_success_json(&bytes) {
        if let Some((op_type_code, op_title, op_urn)) = audit_metadata(&urn) {
            record_manual_audit(user_id, session_id, &op_type_code, &op_title, &op_urn, None).await;
        } else {
            warn!("[adm] 写接口缺少权限元数据，未记录操作审计 urn={urn}");
        }
    }

    Response::from_parts(parts, Body::from(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mo::{adm_perm, adm_perm_urn};
    use crate::utils::PermRegistry;

    #[test]
    fn only_business_success_is_recorded() {
        assert!(is_success_json(r#"{"result":1,"msg":"ok"}"#.as_bytes()));
        assert!(!is_success_json(
            r#"{"result":-2,"msg":"参数错误"}"#.as_bytes()
        ));
        assert!(!is_success_json(r#"{"result":-3,"msg":"失败"}"#.as_bytes()));
        assert!(!is_success_json(br#"{"result":"1"}"#));
        assert!(!is_success_json(b"not json"));
        assert!(!is_success_json(br#"{"msg":"missing result"}"#));
    }

    #[test]
    fn write_methods_are_limited_to_mutations() {
        assert!(should_audit(&Method::POST));
        assert!(should_audit(&Method::PUT));
        assert!(should_audit(&Method::DELETE));
        assert!(!should_audit(&Method::GET));
        assert!(!should_audit(&Method::OPTIONS));
    }

    #[test]
    fn title_and_urn_are_length_bounded() {
        assert_eq!(truncate_chars("新增菜单", 50), "新增菜单");
        let long = "界".repeat(80);
        assert_eq!(truncate_chars(&long, 50).chars().count(), 50);
        let urn = format!("POST:/adm/{}", "x".repeat(120));
        assert_eq!(truncate_chars(&urn, 100).chars().count(), 100);
    }

    #[test]
    fn action_titles_use_subject_without_duplicating_action_words() {
        assert_eq!(
            resolve_action("POST:/adm/menu/ref/resync", "add", "菜单"),
            ("sync".into(), "重同步菜单引用".into())
        );
        assert_eq!(
            resolve_action("POST:/adm/menu/ref/import", "add", "菜单"),
            ("add".into(), "导入菜单引用".into())
        );
        assert_eq!(
            resolve_action("POST:/adm/user/1/reset-password", "reset_password", "用户").1,
            "重置用户口令"
        );
        assert_eq!(
            resolve_action("POST:/adm/user/1/unlock", "unlock", "用户").1,
            "解锁用户"
        );
        assert_eq!(
            resolve_action("POST:/adm/menu/reorder", "modify", "菜单").1,
            "菜单排序"
        );
        assert_eq!(
            resolve_action("PUT:/adm/dashboard/config", "modify", "首页配置").1,
            "修改首页配置"
        );
        assert_eq!(
            resolve_action("DELETE:/adm/user/1", "del", "用户").1,
            "删除用户"
        );
    }

    #[test]
    fn registry_requires_exact_urn_mapping() {
        let perm = adm_perm::Model {
            id: 87,
            subject: "菜单".to_string(),
            op_type_code: "add".to_string(),
            name: "新增菜单".to_string(),
            enabled: true,
            ..Default::default()
        };
        let urn = adm_perm_urn::Model {
            id: 1,
            perm_id: 87,
            urn: "POST:/adm/menu/ref".to_string(),
            enabled: true,
            ..Default::default()
        };
        let registry = PermRegistry::from_rows([perm], [urn]);
        let perm_id = registry.by_urn("POST:/adm/menu/ref");
        assert_eq!(perm_id, Some(87));
        let info = registry.by_id(perm_id.unwrap()).unwrap();
        assert_eq!(info.subject, "菜单");
        assert_eq!(info.name, "新增菜单");
        assert_eq!(operation_name(&info.op_type_code), "新增");
        assert_eq!(registry.by_urn("POST:/adm/menu/unknown"), None);
    }
}
