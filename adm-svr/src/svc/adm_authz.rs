//! # 接口级授权（authz）：请求 URN 与用户权限集合的比对
//!
//! 认证回答「你是谁」（[`crate::web::auth`]），数据范围回答「你能看到哪些行」
//! （[`super::adm_data_scope`]），这里回答「你能不能调这个接口」。
//!
//! ## 判定
//!
//! 请求 URN = `METHOD` + axum 的 `MatchedPath`（路由模板）。`/adm/org/123` 进来，
//! 拿到的是 `DELETE:/adm/org/{id}`，与 `adm_perm.urn` 同形，**不需要自己做路径
//! 变量归一**；两者的字面量又由 `tests/perm_coverage.rs` 保证严格相等。
//!
//! - URN **不在**权限点总表里 → 放行。总表里没有的只有认证豁免接口（登录、`/me`）；
//!   每条需鉴权接口都必须有权限点，这件事由 `perm_coverage` 测试把关，不在这里兜。
//! - URN 在总表里、也在用户启用中的权限集合里 → 放行。
//! - URN 在总表里、不在用户集合里 → `audit` 记日志放行，`enforce` 拒绝。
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
    /// 用户持有该接口的权限点，放行
    Allowed,
    /// 接口受控但用户没有权限点；带上命中的权限点供日志使用
    Denied(PermInfo),
}

/// # 纯判定：总表 + 用户 URN 集合 + 请求 URN
pub fn decide(registry: &PermRegistry, user_urns: &HashSet<String>, urn: &str) -> AuthzDecision {
    match registry.by_urn(urn) {
        None => AuthzDecision::Uncontrolled,
        Some(_) if user_urns.contains(urn) => AuthzDecision::Allowed,
        Some(perm) => AuthzDecision::Denied(perm.clone()),
    }
}

/// # 拼请求 URN：`METHOD` + 路由模板
pub fn request_urn(method: &Method, matched_path: &str) -> String {
    format!("{method}:{matched_path}")
}

/// # 当前用户启用中的权限 URN 集合
///
/// `role_ids` 是 `load_scope_ctx` 已经算出的启用中角色；这里只查一次
/// `adm_role_perm`，再按总表把 `perm_id` 翻成 URN。**停用的权限点不算**——与
/// `/me` 下发 `perm_urns` 的口径一致：菜单里看不到的接口也调不通。
/// 角色绑定是实时查的，管理员改完角色权限立刻生效，不等总表刷新周期。
///
/// 查库失败要往上抛，不能当成「没有权限」也不能当成「全有」。
#[allow(clippy::result_large_err)]
pub async fn load_perm_urns(
    registry: &PermRegistry,
    role_ids: &[i64],
) -> Result<HashSet<String>, SvcError> {
    if role_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let db = get_db_conn()?;
    let perm_ids: Vec<i64> = adm_role_perm::Entity::find()
        .filter(adm_role_perm::Column::RoleId.is_in(role_ids.to_vec()))
        .all(db.as_ref())
        .await
        .map_err(DaoError::parse_db_err)?
        .into_iter()
        .map(|link| link.perm_id)
        .collect();
    Ok(perm_ids
        .into_iter()
        .filter_map(|perm_id| registry.by_id(perm_id))
        .filter(|perm| perm.enabled)
        .map(|perm| perm.urn.clone())
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mo::adm_perm;

    fn registry() -> PermRegistry {
        PermRegistry::from_rows((1..=3).map(|id| {
            adm_perm::Model {
                id,
                name: format!("权限 {id}"),
                urn: match id {
                    1 => "GET:/adm/app/count",
                    2 => "DELETE:/adm/org/{id}",
                    _ => "POST:/adm/role/save",
                }
                .to_string(),
                enabled: id != 3,
                ..Default::default()
            }
        }))
    }

    fn urns(items: &[&str]) -> HashSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn uncontrolled_path_passes_for_everyone() {
        let d = decide(&registry(), &HashSet::new(), "GET:/adm/auth/me");
        assert_eq!(d, AuthzDecision::Uncontrolled);
    }

    #[test]
    fn held_urn_passes_and_missing_urn_is_denied() {
        let r = registry();
        assert_eq!(
            decide(&r, &urns(&["DELETE:/adm/org/{id}"]), "DELETE:/adm/org/{id}"),
            AuthzDecision::Allowed
        );
        match decide(&r, &urns(&["GET:/adm/app/count"]), "DELETE:/adm/org/{id}") {
            AuthzDecision::Denied(perm) => {
                assert_eq!(perm.id, 2);
                assert_eq!(perm.name, "权限 2");
            }
            other => panic!("expected denied, got {other:?}"),
        }
    }

    #[test]
    fn method_is_part_of_the_urn() {
        let r = registry();
        let user = urns(&["GET:/adm/app/count"]);
        assert_eq!(
            decide(&r, &user, "DELETE:/adm/app/count"),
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
