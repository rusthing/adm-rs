//! # 接口级授权（authz）：请求 URN 与用户权限集合的比对
//!
//! 认证回答「你是谁」（[`crate::web::auth`]），数据范围回答「你能看到哪些行」
//! （[`super::adm_data_scope`]），这里回答「你能不能调这个接口」。
//!
//! ## 判定
//!
//! 请求 URN = `METHOD` + axum 的 `MatchedPath`（路由模板）。`/adm/org/123` 进来，
//! 拿到的是 `DELETE:/adm/org/{id}`；一条权限可以挂多条 URN，URN 全局唯一（1:1 权限）：
//!
//! - URN **不在**权限点总表里 → 放行。总表里没有的只有认证豁免接口（登录、`/me`）；
//! - URN 在总表里，用户持有对应权限且权限、URN 都启用 → 放行；
//! - URN 在总表里，用户没有该权限（或权限/URN 已停用）→ `audit` 记日志放行，`enforce` 拒绝。
//!
//! 日志统一用「对{subject}执行{operation}」表达，例如「对人员执行查询」。
//!
//! ## 为什么在 adm-rs 而不是网关
//!
//! URN 是**服务内路径**，不带 `/adm-rs-svr` 前缀；网关看到 `/adm-rs-svr/adm/...`
//! 与老体系 `/adm-svr/adm/...` 剥掉前缀后都是 `/adm/...`，分不清该用谁的权限表。
//! URN 只在它所属的服务里才有唯一含义。

use crate::mo::adm_role_perm;
use crate::utils::{PermInfo, PermRegistry};
use axum::http::Method;
use robotech::dao::DaoError;
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use std::collections::HashSet;

/// 一次判定的结论
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthzDecision {
    /// 路径不在权限点总表里：不受控接口，放行
    Uncontrolled,
    /// 用户持有该 URN 对应的权限，放行
    Allowed(PermInfo),
    /// 接口受控但用户没有该权限；带上命中的权限供日志使用
    Denied(PermInfo),
}

/// # 纯判定：总表 + 用户权限 id 集合 + 请求 URN
pub fn decide(
    registry: &PermRegistry,
    user_perm_ids: &HashSet<i64>,
    urn: &str,
) -> AuthzDecision {
    let Some(perm_id) = registry.by_urn(urn) else {
        return AuthzDecision::Uncontrolled;
    };
    let Some(perm) = registry.by_id(perm_id) else {
        return AuthzDecision::Uncontrolled;
    };
    if perm.enabled && registry.urn_is_enabled(urn) && user_perm_ids.contains(&perm_id) {
        AuthzDecision::Allowed(perm.clone())
    } else {
        AuthzDecision::Denied(perm.clone())
    }
}

/// # 拼请求 URN：`METHOD` + 路由模板
pub fn request_urn(method: &Method, matched_path: &str) -> String {
    format!("{method}:{matched_path}")
}

/// # 当前用户启用中的权限 id 集合
///
/// `role_ids` 是 `load_scope_ctx` 已经算出的启用中角色；这里只查一次
/// `adm_role_perm`，再用总表过滤掉停用的权限点。**停用的权限点不算**——与
/// `/me` 下发 `perm_urns` 的口径一致：菜单里看不到的接口也调不通。
/// 角色绑定是实时查的，管理员改完角色权限立刻生效，不等总表刷新周期。
///
/// 查库失败要往上抛，不能当成「没有权限」也不能当成「全有」。
#[allow(clippy::result_large_err)]
pub async fn load_perm_ids(
    registry: &PermRegistry,
    role_ids: &[i64],
) -> Result<HashSet<i64>, SvcError> {
    if role_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let db = get_db_conn()?;
    let perm_ids: HashSet<i64> = adm_role_perm::Entity::find()
        .filter(adm_role_perm::Column::RoleId.is_in(role_ids.to_vec()))
        .all(db.as_ref())
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|link| link.perm_id)
        .filter(|perm_id| registry.by_id(*perm_id).is_some_and(|perm| perm.enabled))
        .collect();
    Ok(perm_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mo::{adm_perm, adm_perm_urn};

    fn registry() -> PermRegistry {
        let perms = (1..=3).map(|id| adm_perm::Model {
            id,
            subject: "人员".to_string(),
            op_type_code: "query".to_string(),
            name: format!("权限 {id}"),
            enabled: id != 3,
            ..Default::default()
        });
        let urns = [
            (1, 1, "GET:/adm/app/count"),
            (2, 2, "DELETE:/adm/org/{id}"),
            (3, 1, "GET:/adm/org/list"),
            (4, 3, "POST:/adm/role/save"),
        ]
        .into_iter()
        .map(|(id, perm_id, urn)| adm_perm_urn::Model {
            id,
            perm_id,
            urn: urn.to_string(),
            enabled: true,
            ..Default::default()
        });
        PermRegistry::from_rows(perms, urns)
    }

    fn ids(items: &[i64]) -> HashSet<i64> {
        items.iter().copied().collect()
    }

    #[test]
    fn uncontrolled_path_passes_for_everyone() {
        let d = decide(&registry(), &HashSet::new(), "GET:/adm/auth/me");
        assert_eq!(d, AuthzDecision::Uncontrolled);
    }

    #[test]
    fn matching_perm_grants() {
        let r = registry();
        match decide(&r, &ids(&[2]), "DELETE:/adm/org/{id}") {
            AuthzDecision::Allowed(matched) => assert_eq!(matched.id, 2),
            other => panic!("expected allowed, got {other:?}"),
        }
    }

    #[test]
    fn missing_perm_is_denied_with_the_perm() {
        let r = registry();
        match decide(&r, &ids(&[1]), "POST:/adm/role/save") {
            AuthzDecision::Denied(perm) => assert_eq!(perm.id, 3),
            other => panic!("expected denied, got {other:?}"),
        }
    }

    #[test]
    fn disabled_perm_does_not_grant() {
        let r = registry();
        assert_eq!(
            decide(&r, &ids(&[3]), "POST:/adm/role/save"),
            AuthzDecision::Denied(r.by_id(3).unwrap().clone())
        );
    }

    #[test]
    fn disabled_urn_denies_even_when_perm_enabled() {
        let perms = [adm_perm::Model {
            id: 1,
            subject: "人员".to_string(),
            op_type_code: "query".to_string(),
            name: "权限 1".to_string(),
            enabled: true,
            ..Default::default()
        }];
        let urns = [adm_perm_urn::Model {
            id: 1,
            perm_id: 1,
            urn: "GET:/adm/x".to_string(),
            enabled: false,
            ..Default::default()
        }];
        let r = PermRegistry::from_rows(perms, urns);
        assert!(matches!(
            decide(&r, &ids(&[1]), "GET:/adm/x"),
            AuthzDecision::Denied(_)
        ));
    }

    #[test]
    fn method_is_part_of_the_urn() {
        let r = registry();
        assert_eq!(
            decide(&r, &ids(&[1]), "DELETE:/adm/app/count"),
            AuthzDecision::Uncontrolled
        );
    }

    #[test]
    fn urn_joins_method_and_template() {
        assert_eq!(
            request_urn(&Method::DELETE, "/adm/org/{id}"),
            "DELETE:/adm/org/{id}"
        );
        assert_ne!(
            request_urn(&Method::GET, "/adm/org/{id}"),
            "DELETE:/adm/org/{id}"
        );
    }
}
