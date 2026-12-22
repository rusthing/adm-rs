//! # 认证服务
//!
//! 登录与登出。这是 adm 里唯一「不看 `X-User-Id` 头」的服务：登录还没有身份，
//! 登出靠令牌自证。
//!
//! ## 登录的判定顺序
//!
//! ```text
//! 1. 定位账号（登录名 / 手机号 / 邮箱 / 身份证任一，命中多个则拒绝）
//! 2. 锁定期内 → 直接拒绝（不验口令、不累加次数）
//! 3. 锁定已到期 → 当场解锁并留痕，继续走
//! 4. 验口令
//!    4.1 错 → 累加 fail_count；到阈值则锁定 + 写 adm_lock_log
//!    4.2 对 → 继续
//! 5. 停用 / 过期 → 拒绝
//! 6. 成功：同用户同设备的旧会话顶号、清零失败计数、写 adm_login_log、签发令牌
//! ```
//!
//! 顶号按 `device_id` 而不是登录 IP：线上出口 NAT 下，同一用户的多台设备
//! 共用一个公网 IP，按 IP 顶号会把用户自己另一台设备误杀。设备标识由客户端
//! 持久化，首次登录时由服务端签发；不带（老客户端）时不顶号，按多端并存处理。
//!
//! 「停用」「过期」放在验口令**之后**：这两种状态只告诉口令正确的人。
//! 顺序反过来等于给攻击者一个免费的「这个账号存在且被停用了」探测接口。
//!
//! ## 失败都返回 200
//!
//! 业务拒绝走 `Ro::warn` + 业务编码（见 [`crate::cst`]），HTTP 状态仍是 200——
//! 与框架里「重复键」等业务错误一致，前端读 `Ro.code` 判分支。
//! 只有真正的基础设施故障（数据库、Redis、配置缺失）才向上抛 `SvcError`。

use crate::cst::{
    ADM_CODE_ACCOUNT_AMBIGUOUS, ADM_CODE_ACCOUNT_DISABLED, ADM_CODE_ACCOUNT_EXPIRED,
    ADM_CODE_ACCOUNT_LOCKED, ADM_CODE_LOGIN_FAILED, ADM_CODE_ONLINE_LIMIT_REACHED,
    ADM_CODE_VERIFY_PASSWORD_FAILED, ADM_CODE_VERIFY_PASSWORD_RATE_LIMITED,
    ADM_CODE_VERIFY_PASSWORD_USER_UNAVAILABLE,
};
use crate::dao::{AdmLockLogDao, AdmLoginLogDao, AdmOpLogDao, AdmUserDao};
use crate::svc::AdmOnlineSvc;
use crate::dto::{
    AdmChangeAuxPasswordDto, AdmChangePasswordDto, AdmLoginDto, AdmVerifyAuditPasswordDto,
    AdmVerifyPasswordDto,
};
use crate::mo::{
    adm_lock_log, adm_login_log, adm_menu_perm, adm_op_log, adm_perm, adm_perm_urn, adm_role,
    adm_role_perm, adm_role_user, adm_user,
};
use crate::utils::{
    AdmPasswordUtils, AdmTokenUtils, get_login_fail_limit, get_login_lock_ms,
    get_max_online_total, get_verify_password_fail_limit, get_verify_password_window_ms,
};
use crate::vo::{
    AdmLoginVo, AdmLogoutVo, AdmMeVo, AdmPermVo, AdmUserVo, AdmVerifyAuditPasswordVo,
    AdmVerifyPswdKind,
};
use redis::Script;
use robotech::api::{Ro, U64};
use robotech::cache::distributed::redis::RedisCache;
use robotech::dao::{begin_transaction, commit_transaction};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveValue, ColumnTrait, Condition, ConnectionTrait, DbBackend, EntityTrait, QueryFilter,
    QueryOrder, QuerySelect, Set, Statement,
};
use std::borrow::Cow;
use tracing::warn;
use validator::{Validate, ValidationError};
use wheel_rs::time_utils::now_ms;

/// 操作者：系统
///
/// 登录失败锁定、到期自动解锁这类「系统自己的动作」写审计列时用它，
/// 与框架的 `SYS_OPERATOR_USER_ID` 一致。
const SYSTEM_OPERATOR_ID: i64 = 0;

/// 个人中心可自助修改的附加口令
///
/// 登录口令走 `change_password`（改完要吊销会话），这两套只影响高危确认，
/// 不影响登录，所以共用一条实现、按类型决定写哪两列。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AdmAuxPswdKind {
    /// 审核口令：清空后高危校验回退登录口令
    Audit,
    /// 支付口令：清空即「未设置」，没有回退
    Pay,
}

/// 口令二次确认失败计数的 Redis 键前缀
///
/// 只统计**这条接口**的错误尝试，与登录失败计数（`adm_user.fail_count`）
/// 完全隔离；后缀是用户 ID。
const VERIFY_PASSWORD_FAIL_KEY_PREFIX: &str = "adm:auth:verify-password:fail:";

/// 口令二次确认审计使用的操作类型编码
const VERIFY_PASSWORD_OP_TYPE: &str = "verify_password";
/// 口令二次确认审计标题
const VERIFY_PASSWORD_OP_TITLE: &str = "高危操作口令二次确认";
/// 口令二次确认审计的接口标识
const VERIFY_PASSWORD_OP_URN: &str = "POST:/adm/auth/verify-password";

/// 审核口令二次确认失败计数的 Redis 键前缀
///
/// 与登录口令二次确认的计数分开，避免审核口令输错把登录口令的频控额度用掉。
const VERIFY_AUDIT_PASSWORD_FAIL_KEY_PREFIX: &str = "adm:auth:verify-audit-password:fail:";

/// 审核口令二次确认审计使用的操作类型编码
const VERIFY_AUDIT_PASSWORD_OP_TYPE: &str = "verify_audit_password";
/// 审核口令二次确认审计标题
const VERIFY_AUDIT_PASSWORD_OP_TITLE: &str = "高危操作审核口令二次确认";
/// 审核口令二次确认审计的接口标识
const VERIFY_AUDIT_PASSWORD_OP_URN: &str = "POST:/adm/auth/verify-audit-password";

/// 失败计数原子 +1，并在第一次失败时设置窗口
///
/// 用 Lua 保证「读-改-写」在 Redis 内一次完成，避免并发下计数丢失，
/// 让频控在分布式部署里仍然有效。
const VERIFY_PASSWORD_FAIL_INCR_SCRIPT: &str = r"
local count = redis.call('INCR', KEYS[1])
if count == 1 then
    redis.call('PEXPIRE', KEYS[1], ARGV[1])
end
return count
";

/// # 认证服务
pub struct AdmAuthSvc;

/// 账号的锁定状态
///
/// 区分四种是为了处理 `locked` 与 `lock_until_ms` 两处记录的先后：
/// `locked=true` 但没有 `lock_until_ms` 时是永久锁，需要管理员手工解锁；
/// 登录失败触发的锁定两者都会写，到期能自动解。
enum LockState {
    /// 未锁定
    Unlocked,
    /// 锁到某个时刻，到期自动解
    Timed(u64),
    /// 永久锁定，要管理员手工解
    Permanent,
    /// 定时锁已到期，需要当场解锁并留痕
    Expired,
}

#[allow(clippy::result_large_err)]
impl AdmAuthSvc {
    /// # 登录
    ///
    /// ## 参数
    /// * `dto` - 登录请求（账号标识 + 前端一次摘要）
    /// * `login_ip` - 客户端 IP：经过网关时取 `X-Real-IP`，直连时为连接对端
    ///
    /// ## 返回值
    /// * `Ok(Ro<AdmLoginVo>)` - 成功带令牌；业务拒绝时 `Ro::is_err()` 为真并带编码
    /// * `Err(SvcError)` - 数据库 / Redis / 配置层面的故障
    pub async fn login(dto: AdmLoginDto, login_ip: &str) -> Result<Ro<AdmLoginVo>, SvcError> {
        let login_ms = now_ms() as i64;
        if let Err(error) = dto.validate() {
            crate::svc::AdmLoginFailLogSvc::record_best_effort(crate::svc::LoginFailRecord {
                user_id: None,
                account: &dto.account,
                reason: "invalid_request",
                detail: Some(error.to_string()),
                login_ip,
                login_ms,
            })
            .await;
            return Err(error.into());
        }

        let db = get_db_conn()?;
        let tx = begin_transaction(db.as_ref()).await?;
        // 失败路径（口令错、锁定）也要更新失败计数/锁定日志，所以先把结果拿出来
        // 再统一提交；只有真出错才让 tx 在 `?` 上 drop 回滚。
        let mut replaced_session_ids = Vec::new();
        let mut known_user_id = None;
        let (device_id, client_type) = Self::parse_device_scope(&dto)?;
        let ro = match Self::login_in_tx(
            &dto,
            login_ip,
            &tx,
            device_id,
            client_type,
            &mut replaced_session_ids,
            &mut known_user_id,
        )
        .await
        {
            Ok(ro) => ro,
            Err(error) => {
                // 系统异常会回滚事务，但审计不能随事务一起丢；用独立连接尽力写入。
                // 具体错误可能含数据库连接信息，只写服务端日志，不放进面向审计列表的详情。
                warn!("[adm] 登录处理异常: {error}");
                crate::svc::AdmLoginFailLogSvc::record_best_effort(crate::svc::LoginFailRecord {
                    user_id: known_user_id,
                    account: dto.account.trim(),
                    reason: "internal_error",
                    detail: Some("登录处理异常，详情见服务端日志".to_string()),
                    login_ip,
                    login_ms,
                })
                .await;
                return Err(error);
            }
        };
        commit_transaction(tx).await?;

        if ro.is_err() {
            let reason = Self::login_failure_kind(&ro);
            crate::svc::AdmLoginFailLogSvc::record_best_effort(crate::svc::LoginFailRecord {
                user_id: known_user_id,
                account: dto.account.trim(),
                reason,
                detail: Some(ro.msg.clone()),
                login_ip,
                login_ms,
            })
            .await;
        }

        // 必须等旧会话结束时间提交后再吊销；Redis 失败只告警，不回滚已成功登录。
        for old_id in replaced_session_ids {
            if let Err(error) = AdmTokenUtils::revoke(old_id).await {
                warn!("顶号后吊销旧会话 {old_id} 失败: {error}");
            }
        }
        Ok(ro)
    }

    /// # 登出
    ///
    /// 两件事：删掉 Redis 会话键（立即失效），回写
    /// `adm_login_log.logout_ms`（审计）。会话 ID 由调用方从令牌里验出来。
    ///
    /// ## 参数
    /// * `jti` - 会话 ID（= `adm_login_log.id`）
    ///
    /// ## 返回值
    /// * `Ok(Ro<AdmLogoutVo>)` - 登出成功
    /// * `Err(SvcError)` - Redis / 数据库故障
    pub async fn logout(jti: u64) -> Result<Ro<AdmLogoutVo>, SvcError> {
        let login_log_id = jti;

        // 先吊销再回写日志：反过来的话，日志写着「已登出」而令牌还能用
        AdmTokenUtils::revoke(jti).await?;

        let db = get_db_conn()?;
        let now = now_ms();
        let existing = AdmLoginLogDao::get_by_id::<_, adm_login_log::Model>(
            U64(login_log_id),
            db.as_ref(),
        )
        .await?;

        let logout_ms = match existing {
            Some(log) => match log.logout_ms {
                // 已经有登出时间：保留第一次的，登出时间不该被重试改写
                Some(previous) => previous as u64,
                None => {
                    let mut active: adm_login_log::ActiveModel = log.into();
                    active.logout_ms = Set(Some(now as i64));
                    active.logout_reason = Set(Some("logout".to_string()));
                    active.updater_id = Set(SYSTEM_OPERATOR_ID);
                    // 让 DAO 用服务端时间推进 update_ms
                    active.update_ms = ActiveValue::NotSet;
                    AdmLoginLogDao::update(active, db.as_ref()).await?;
                    now
                }
            },
            // 令牌能验通过却查不到登录日志：只可能是日志被清理过。
            // 令牌已经吊销，这里如实返回时间，不编造会话
            None => {
                warn!("login log {login_log_id} not found while logout");
                now
            }
        };

        Ok(
            Ro::success("登出成功".to_string()).extra(Some(AdmLogoutVo {
                logout_ms,
                login_log_id,
            })),
        )
    }

    /// # 当前用户聚合信息
    ///
    /// 一次返回「用户资料 + 角色 + 权限 + 可见菜单」，前端登录后只需要调这一个
    /// 接口就能完成侧栏渲染与按钮级鉴权，不再自己拼 role-user / role-menu /
    /// role-perm 三次查询。
    ///
    /// ## 过滤规则
    /// * 角色、权限只取 `enabled = true` 的
    /// * 菜单只取 `enabled = true AND visible = true` 的
    /// * 三组关联都按角色 ID 的并集去重
    ///
    /// ## 返回值
    /// * `Ok(Ro<AdmMeVo>)` - 聚合结果
    /// * `Ok(Ro::warn + ADM00003)` - 账号已停用
    /// * `Err(SvcError)` - 数据库故障
    #[allow(clippy::result_large_err)]
    pub async fn me(user_id: u64) -> Result<Ro<AdmMeVo>, SvcError> {
        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;

        if !user.enabled {
            return Ok(Ro::warn("账号已停用，请联系管理员".to_string())
                .code(Some(ADM_CODE_ACCOUNT_DISABLED.to_string())));
        }

        // 三套口令只下发「设没设置」，不出现摘要与盐值。
        // 审核 / 支付口令列是 NOT NULL，空串表示没设置。
        let audit_pswd_set = !user.audit_pswd.trim().is_empty();
        let pay_pswd_set = !user.pay_pswd.trim().is_empty();

        // 角色：先按 role_user 拿到角色 ID，再过滤启用的角色
        let links: Vec<adm_role_user::Model> = adm_role_user::Entity::find()
            .filter(adm_role_user::Column::UserId.eq(user.id))
            .all(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        let role_ids: Vec<i64> = links.iter().map(|link| link.role_id).collect();

        let roles = if role_ids.is_empty() {
            Vec::new()
        } else {
            adm_role::Entity::find()
                .filter(adm_role::Column::Id.is_in(role_ids.clone()))
                .filter(adm_role::Column::Enabled.eq(true))
                .order_by_asc(adm_role::Column::SortOrder)
                .order_by_asc(adm_role::Column::Id)
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?
        };
        let active_role_ids: Vec<i64> = roles.iter().map(|role| role.id).collect();
        // 只有组织级角色绑定时，只能下发组织数据类权限点；全局配置权限不下发，
        // 与 require_auth 的守卫保持同一口径，避免前端展示点了会 403 的按钮。
        let org_scoped_only = !links.is_empty()
            && !links
                .iter()
                .any(|link| link.org_id.is_none() && active_role_ids.contains(&link.role_id));

        // 菜单：role_menu 取菜单 ID，再按角色应用可见范围收窄。
        // 与首页 `menu.shortcuts` 共用同一份逻辑，避免 /me 把范围外的应用菜单下发到侧栏。
        let menus = super::AdmDashboardSvc::load_menus(&active_role_ids, db.as_ref()).await?;
        let menus = if org_scoped_only {
            filter_menus_for_org_scoped(menus, db.as_ref()).await?
        } else {
            menus
        };

        // 权限：role_perm 取权限 ID，再过滤启用的
        let perm_ids: Vec<i64> = if active_role_ids.is_empty() {
            Vec::new()
        } else {
            adm_role_perm::Entity::find()
                .filter(adm_role_perm::Column::RoleId.is_in(active_role_ids))
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?
                .into_iter()
                .map(|link| link.perm_id)
                .collect()
        };
        let perms = if perm_ids.is_empty() {
            Vec::new()
        } else {
            adm_perm::Entity::find()
                .filter(adm_perm::Column::Id.is_in(perm_ids))
                .filter(adm_perm::Column::Enabled.eq(true))
                .order_by_asc(adm_perm::Column::SortOrder)
                .order_by_asc(adm_perm::Column::Id)
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?
                .into_iter()
                .filter(|perm| {
                    !org_scoped_only || crate::svc::subject_allowed_for_org_scoped(&perm.subject)
                })
                .collect()
        };

        // URN 在子表里：一条权限可以挂多条，按权限 id 分组后回填到 VO。
        let mut urns_by_perm: std::collections::HashMap<i64, Vec<String>> =
            std::collections::HashMap::new();
        if !perms.is_empty() {
            let perm_ids: Vec<i64> = perms.iter().map(|perm| perm.id).collect();
            for row in adm_perm_urn::Entity::find()
                .filter(adm_perm_urn::Column::PermId.is_in(perm_ids))
                .filter(adm_perm_urn::Column::Enabled.eq(true))
                .order_by_asc(adm_perm_urn::Column::Id)
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?
            {
                urns_by_perm.entry(row.perm_id).or_default().push(row.urn);
            }
        }
        let perm_urns: Vec<String> = perms
            .iter()
            .flat_map(|perm| urns_by_perm.get(&perm.id).cloned().unwrap_or_default())
            .collect();

        // 数据范围与当前生效的首页配置：复用首页服务的预置逻辑，
        // 保证 /me 与 /adm/dashboard/summary 看到的是同一份配置
        let (scopes, dashboard) = crate::svc::me_dashboard(&roles, &perm_urns).await?;

        Ok(Ro::success("获取当前用户信息成功".to_string()).extra(Some(AdmMeVo {
            user: AdmUserVo::from(user),
            audit_pswd_set,
            pay_pswd_set,
            roles: roles.into_iter().map(Into::into).collect(),
            perms: perms
                .into_iter()
                .map(|perm| {
                    let mut vo = AdmPermVo::from(perm);
                    let perm_id = vo.id.value() as i64;
                    vo.urns = urns_by_perm.remove(&perm_id).unwrap_or_default();
                    vo
                })
                .collect(),
            menus: menus.into_iter().map(Into::into).collect(),
            perm_urns,
            scopes,
            dashboard,
        })))
    }

    /// # 修改当前用户登录口令
    ///
    /// 与 `PUT /adm/user` 分开口令字段：这条路径只能改自己的登录口令，
    /// 且必须提供旧口令，避免令牌被盗后直接被换掉口令。
    ///
    /// ## 参数
    /// * `user_id` - 令牌里的用户 ID
    /// * `dto` - 旧 / 新口令的一次摘要（`SM3(明文)`）
    ///
    /// ## 返回值
    /// * `Ok(Ro<()>)` - 修改成功
    /// * `Ok(Ro::warn + ADM00001)` - 旧口令不正确
    /// * `Err(SvcError)` - 用户不存在或数据库故障
    #[allow(clippy::result_large_err)]
    pub async fn change_password(
        user_id: u64,
        dto: AdmChangePasswordDto,
    ) -> Result<Ro<()>, SvcError> {
        dto.validate()?;

        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;

        if !AdmPasswordUtils::verify(&dto.old_pswd, &user.login_pswd_salt, &user.login_pswd) {
            return Ok(Ro::warn("旧口令不正确".to_string())
                .code(Some(ADM_CODE_LOGIN_FAILED.to_string())));
        }
        if !AdmPasswordUtils::is_first_hash(&dto.new_pswd) {
            return Ok(Ro::illegal_argument(
                "新口令必须是 SM3(明文) 的 64 位十六进制".to_string(),
            ));
        }

        let salt = AdmPasswordUtils::gen_salt();
        let sealed = AdmPasswordUtils::seal(&dto.new_pswd, &salt);
        let mut active: adm_user::ActiveModel = user.clone().into();
        active.login_pswd = Set(sealed);
        active.login_pswd_salt = Set(salt);
        active.login_pswd_default = Set(false);
        active.updater_id = Set(user.id);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db.as_ref()).await?;

        // 改密后所有旧会话立即失效，包括当前这次和别的端。
        AdmTokenUtils::revoke_all(user_id).await?;

        Ok(Ro::success("口令修改成功".to_string()))
    }

    /// # 修改当前用户审核口令
    ///
    /// 个人中心自助设置审核口令：先用**登录口令**确认是本人，再写 `audit_pswd`。
    /// 与登录口令互不影响，也不吊销会话——审核口令不是登录凭证。
    ///
    /// `new_pswd` 为空表示清空：清空后高危操作校验审核口令时，服务端回退校验登录口令。
    ///
    /// ## 返回值
    /// * `Ok(Ro<()>)` - 修改成功
    /// * `Ok(Ro::warn + ADM00001)` - 登录口令不正确
    /// * `Err(SvcError)` - 用户不存在或数据库故障
    #[allow(clippy::result_large_err)]
    pub async fn change_audit_password(
        user_id: u64,
        dto: AdmChangeAuxPasswordDto,
    ) -> Result<Ro<()>, SvcError> {
        Self::change_aux_password(user_id, dto, AdmAuxPswdKind::Audit).await
    }

    /// # 修改当前用户支付口令
    ///
    /// 与审核口令同一条实现：验证登录口令后写 `pay_pswd`。
    /// 支付口令没有回退规则，清空即「未设置」。
    #[allow(clippy::result_large_err)]
    pub async fn change_pay_password(
        user_id: u64,
        dto: AdmChangeAuxPasswordDto,
    ) -> Result<Ro<()>, SvcError> {
        Self::change_aux_password(user_id, dto, AdmAuxPswdKind::Pay).await
    }

    /// # 审核 / 支付口令的公共写路径
    ///
    /// 只改目标那一列（及其盐值），另外两套口令保持原样；`updater_id` 记本人。
    #[allow(clippy::result_large_err)]
    async fn change_aux_password(
        user_id: u64,
        dto: AdmChangeAuxPasswordDto,
        kind: AdmAuxPswdKind,
    ) -> Result<Ro<()>, SvcError> {
        dto.validate()?;

        // 与 verify-password 共用一份失败计数：这条路径同样是在拿登录口令换权限，
        // 不设频控就等于给被盗令牌留了一个无限次试口令的入口。
        let fail_limit = get_verify_password_fail_limit();
        let window_ms = get_verify_password_window_ms();
        if Self::verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id).await?
            >= fail_limit as i64
        {
            warn!("change-aux-password: user {user_id} rate limited");
            return Ok(Self::verify_password_rate_limited());
        }

        let db = get_db_conn()?;
        let user = AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref())
            .await?
            .ok_or_else(|| SvcError::NotFound(format!("用户 {user_id} 不存在")))?;

        // 这里比的是登录口令：审核 / 支付口令可能还没设置，不能拿它们验身份。
        if !AdmPasswordUtils::verify(
            &dto.login_pswd,
            &user.login_pswd_salt,
            &user.login_pswd,
        ) {
            let fail_count =
                Self::bump_verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id, window_ms)
                    .await?;
            if fail_count >= fail_limit as i64 {
                warn!("change-aux-password: user {user_id} reached fail limit {fail_count}");
                return Ok(Self::verify_password_rate_limited());
            }
            return Ok(Ro::warn("登录口令不正确".to_string())
                .code(Some(ADM_CODE_LOGIN_FAILED.to_string())));
        }
        Self::clear_verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id).await?;

        // 空串按「清空」处理：列是 NOT NULL，用空串占位表示没设置，
        // 与新建账号时 `seal_pswd_pair` 的约定一致。
        let new_pswd = dto.new_pswd.as_deref().unwrap_or("").trim();
        let (sealed, salt) = if new_pswd.is_empty() {
            (String::new(), String::new())
        } else {
            if !AdmPasswordUtils::is_first_hash(new_pswd) {
                return Ok(Ro::illegal_argument(
                    "新口令必须是 SM3(明文) 的 64 位十六进制".to_string(),
                ));
            }
            let salt = AdmPasswordUtils::gen_salt();
            (AdmPasswordUtils::seal(new_pswd, &salt), salt)
        };

        let mut active: adm_user::ActiveModel = user.clone().into();
        let cleared = sealed.is_empty();
        match kind {
            AdmAuxPswdKind::Audit => {
                active.audit_pswd = Set(sealed);
                active.audit_pswd_salt = Set(salt);
            }
            AdmAuxPswdKind::Pay => {
                active.pay_pswd = Set(sealed);
                active.pay_pswd_salt = Set(salt);
            }
        }
        active.updater_id = Set(user.id);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db.as_ref()).await?;

        let message = match (kind, cleared) {
            (AdmAuxPswdKind::Audit, false) => "审核口令已更新",
            (AdmAuxPswdKind::Audit, true) => "审核口令已清空，高危校验将改用登录口令",
            (AdmAuxPswdKind::Pay, false) => "支付口令已更新",
            (AdmAuxPswdKind::Pay, true) => "支付口令已清空",
        };
        Ok(Ro::success(message.to_string()))
    }

    /// # 校验当前用户口令（高危操作二次确认）
    ///
    /// 供其它服务在删除、发布、改权限等高风险动作前调用。身份来自请求令牌，
    /// 不接受请求体里的账号，也不走登录流程。
    ///
    /// ## 与登录的隔离
    ///
    /// **不累加登录失败次数、不触发账号锁定、不创建会话、不签发令牌**：
    /// 只读 `adm_user`，把结果写进独立的 Redis 计数键与 `adm_op_log` 审计。
    ///
    /// ## 频控
    ///
    /// 同一用户连续输错达到阈值（`adm_option.verify_password_fail_limit`，
    /// 默认 5 次）后，在窗口（`verify_password_window_ms`，默认 10 分钟）内
    /// 直接返回 `ADM00008`；成功一次即清零。频控本身不写审计，避免刷日志。
    ///
    /// ## 参数
    /// * `user_id` - 令牌里的用户 ID
    /// * `dto` - 当前口令的一次摘要（`SM3(明文)`）
    ///
    /// ## 返回值
    /// * `Ok(Ro<()>)` - 口令正确
    /// * `Ok(Ro::warn + ADM00007)` - 口令不正确
    /// * `Ok(Ro::warn + ADM00008)` - 错误尝试过于频繁
    /// * `Ok(Ro::warn + ADM00009)` - 当前用户不可用（不存在 / 停用 / 锁定 / 过期）
    /// * `Err(SvcError)` - 数据库 / Redis 故障
    #[allow(clippy::result_large_err)]
    pub async fn verify_password(
        user_id: u64,
        dto: AdmVerifyPasswordDto,
    ) -> Result<Ro<()>, SvcError> {
        dto.validate()?;

        let fail_limit = get_verify_password_fail_limit();
        let window_ms = get_verify_password_window_ms();

        // 频控先于任何口令比较：已经超限时不再验口令，也不再写审计
        if Self::verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id).await? >= fail_limit as i64
        {
            warn!("verify-password: user {user_id} rate limited");
            return Ok(Self::verify_password_rate_limited());
        }

        let db = get_db_conn()?;
        let Some(user) =
            AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref()).await?
        else {
            warn!("verify-password: user {user_id} not found");
            return Ok(Self::verify_password_user_unavailable("当前用户不可用"));
        };

        // 只读判断账号状态：不自动解锁、不修改 locked / lock_until_ms / fail_count
        if !user.enabled {
            Self::audit_verify(
                &user,
                false,
                VERIFY_PASSWORD_OP_TYPE,
                VERIFY_PASSWORD_OP_TITLE,
                VERIFY_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已停用",
            ));
        }
        if user.locked {
            Self::audit_verify(
                &user,
                false,
                VERIFY_PASSWORD_OP_TYPE,
                VERIFY_PASSWORD_OP_TITLE,
                VERIFY_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已锁定",
            ));
        }
        let now = now_ms();
        if let Some(expire_ms) = user.expire_ms
            && expire_ms as u64 <= now
        {
            Self::audit_verify(
                &user,
                false,
                VERIFY_PASSWORD_OP_TYPE,
                VERIFY_PASSWORD_OP_TITLE,
                VERIFY_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已过期",
            ));
        }

        // 口令比较沿用登录的同一套强度：SM3(一次摘要 + 密码组合码)
        if !AdmPasswordUtils::verify(&dto.login_pswd, &user.login_pswd_salt, &user.login_pswd) {
            let fail_count =
                Self::bump_verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id, window_ms)
                    .await?;
            Self::audit_verify(
                &user,
                false,
                VERIFY_PASSWORD_OP_TYPE,
                VERIFY_PASSWORD_OP_TITLE,
                VERIFY_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            if fail_count >= fail_limit as i64 {
                warn!("verify-password: user {user_id} reached fail limit {fail_count}");
                return Ok(Self::verify_password_rate_limited());
            }
            return Ok(Ro::warn("口令不正确".to_string())
                .code(Some(ADM_CODE_VERIFY_PASSWORD_FAILED.to_string())));
        }

        // 成功：只清本接口的失败计数，不碰 adm_user 的任何登录状态字段
        Self::clear_verify_fail_count(VERIFY_PASSWORD_FAIL_KEY_PREFIX, user_id).await?;
        Self::audit_verify(
            &user,
            true,
            VERIFY_PASSWORD_OP_TYPE,
            VERIFY_PASSWORD_OP_TITLE,
            VERIFY_PASSWORD_OP_URN,
            db.as_ref(),
        )
        .await?;
        Ok(Ro::success("口令校验通过".to_string()))
    }

    /// # 校验当前登录用户的审核口令
    ///
    /// 与 [`Self::verify_password`] 同一条处理链：同样的账号状态判断、同样的
    /// 失败频控与审计，并使用独立的 Redis 计数键，避免审核口令输错把登录口令
    /// 二次确认的额度用掉。
    ///
    /// 审核口令 `adm_user.audit_pswd` 为空时**回退校验登录口令**
    /// `adm_user.login_pswd`：两种情况共用同一套错误计数、限流窗口与操作审计，
    /// 不会因为改用登录口令就跳过审计。具体比哪一份由服务端决定，调用方只传
    /// 一个口令摘要；响应里通过 [`AdmVerifyAuditPasswordVo::pswd_kind`] 说明
    /// 本次实际校验的类型。
    ///
    /// ## 参数
    /// * `user_id` - 令牌里的用户 ID
    /// * `dto` - 口令的一次摘要（`SM3(明文)`），可能是审核口令也可能是登录口令
    #[allow(clippy::result_large_err)]
    pub async fn verify_audit_password(
        user_id: u64,
        dto: AdmVerifyAuditPasswordDto,
    ) -> Result<Ro<AdmVerifyAuditPasswordVo>, SvcError> {
        dto.validate()?;

        let fail_limit = get_verify_password_fail_limit();
        let window_ms = get_verify_password_window_ms();

        if Self::verify_fail_count(VERIFY_AUDIT_PASSWORD_FAIL_KEY_PREFIX, user_id).await?
            >= fail_limit as i64
        {
            warn!("verify-audit-password: user {user_id} rate limited");
            return Ok(Self::verify_password_rate_limited());
        }

        let db = get_db_conn()?;
        let Some(user) =
            AdmUserDao::get_by_id::<_, adm_user::Model>(U64(user_id), db.as_ref()).await?
        else {
            warn!("verify-audit-password: user {user_id} not found");
            return Ok(Self::verify_password_user_unavailable("当前用户不可用"));
        };

        if !user.enabled {
            Self::audit_verify(
                &user,
                false,
                VERIFY_AUDIT_PASSWORD_OP_TYPE,
                VERIFY_AUDIT_PASSWORD_OP_TITLE,
                VERIFY_AUDIT_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已停用",
            ));
        }
        if user.locked {
            Self::audit_verify(
                &user,
                false,
                VERIFY_AUDIT_PASSWORD_OP_TYPE,
                VERIFY_AUDIT_PASSWORD_OP_TITLE,
                VERIFY_AUDIT_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已锁定",
            ));
        }
        let now = now_ms();
        if let Some(expire_ms) = user.expire_ms
            && expire_ms as u64 <= now
        {
            Self::audit_verify(
                &user,
                false,
                VERIFY_AUDIT_PASSWORD_OP_TYPE,
                VERIFY_AUDIT_PASSWORD_OP_TITLE,
                VERIFY_AUDIT_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            return Ok(Self::verify_password_user_unavailable(
                "当前用户不可用：账号已过期",
            ));
        }

        // 审核口令为空则回退登录口令：这一判定只在这里做，前端不参与。
        let (pswd_kind, stored_pswd, stored_salt) = Self::resolve_audit_credential(
            &user.audit_pswd,
            &user.audit_pswd_salt,
            &user.login_pswd,
            &user.login_pswd_salt,
        );

        if !AdmPasswordUtils::verify(&dto.audit_pswd, stored_salt, stored_pswd) {
            let fail_count = Self::bump_verify_fail_count(
                VERIFY_AUDIT_PASSWORD_FAIL_KEY_PREFIX,
                user_id,
                window_ms,
            )
            .await?;
            Self::audit_verify(
                &user,
                false,
                VERIFY_AUDIT_PASSWORD_OP_TYPE,
                VERIFY_AUDIT_PASSWORD_OP_TITLE,
                VERIFY_AUDIT_PASSWORD_OP_URN,
                db.as_ref(),
            )
            .await?;
            if fail_count >= fail_limit as i64 {
                warn!("verify-audit-password: user {user_id} reached fail limit {fail_count}");
                return Ok(Self::verify_password_rate_limited());
            }
            let fail_msg = match pswd_kind {
                AdmVerifyPswdKind::Audit => "审核口令不正确",
                AdmVerifyPswdKind::Login => "登录口令不正确",
            };
            return Ok(Ro::warn(fail_msg.to_string())
                .code(Some(ADM_CODE_VERIFY_PASSWORD_FAILED.to_string())));
        }

        Self::clear_verify_fail_count(VERIFY_AUDIT_PASSWORD_FAIL_KEY_PREFIX, user_id).await?;
        Self::audit_verify(
            &user,
            true,
            VERIFY_AUDIT_PASSWORD_OP_TYPE,
            VERIFY_AUDIT_PASSWORD_OP_TITLE,
            VERIFY_AUDIT_PASSWORD_OP_URN,
            db.as_ref(),
        )
        .await?;
        let msg = match pswd_kind {
            AdmVerifyPswdKind::Audit => "审核口令校验通过",
            AdmVerifyPswdKind::Login => "未设置审核口令，已按登录口令校验通过",
        };
        Ok(Ro::success(msg.to_string())
            .extra(Some(AdmVerifyAuditPasswordVo { pswd_kind })))
    }

    /// 决定本次审核校验用哪一份口令：审核口令为空则回退登录口令
    ///
    /// 返回（口令类型、库中摘要、盐值）。判定只看 `adm_user.audit_pswd` 是否为空，
    /// 与前端传什么、前端显示什么无关；前端只拿到结果里 `pswdKind` 用于文案。
    fn resolve_audit_credential<'a>(
        audit_pswd: &'a str,
        audit_salt: &'a str,
        login_pswd: &'a str,
        login_salt: &'a str,
    ) -> (AdmVerifyPswdKind, &'a str, &'a str) {
        if audit_pswd.trim().is_empty() {
            (AdmVerifyPswdKind::Login, login_pswd, login_salt)
        } else {
            (AdmVerifyPswdKind::Audit, audit_pswd, audit_salt)
        }
    }

    /// 口令二次确认频控命中响应
    fn verify_password_rate_limited<T>() -> Ro<T> {
        Ro::warn("口令校验失败次数过多，请稍后再试".to_string())
            .code(Some(ADM_CODE_VERIFY_PASSWORD_RATE_LIMITED.to_string()))
    }

    /// 口令二次确认「用户不可用」响应
    fn verify_password_user_unavailable<T>(msg: &str) -> Ro<T> {
        Ro::warn(msg.to_string()).code(Some(ADM_CODE_VERIFY_PASSWORD_USER_UNAVAILABLE.to_string()))
    }

    /// 口令二次确认失败计数的 Redis 键
    fn verify_fail_key(prefix: &str, user_id: u64) -> String {
        format!("{prefix}{user_id}")
    }

    /// 读取当前失败计数；键不存在按 0 处理
    async fn verify_fail_count(prefix: &str, user_id: u64) -> Result<i64, SvcError> {
        let count = RedisCache::get::<i64>(&Self::verify_fail_key(prefix, user_id))
            .await
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("查询口令校验失败计数失败: {e}")))?;
        Ok(count.unwrap_or(0))
    }

    /// 原子累加失败计数并返回累加后的值；首次失败时同时设置窗口
    async fn bump_verify_fail_count(
        prefix: &str,
        user_id: u64,
        window_ms: u64,
    ) -> Result<i64, SvcError> {
        let mut conn = robotech::redis::get_redis_conn()
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("Redis 连接失败: {e}")))?;
        let count: i64 = Script::new(VERIFY_PASSWORD_FAIL_INCR_SCRIPT)
            .key(Self::verify_fail_key(prefix, user_id))
            .arg(window_ms.max(1) as i64)
            .invoke_async(&mut conn)
            .await
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("累加口令校验失败计数失败: {e}")))?;
        Ok(count)
    }

    /// 口令正确时清掉本接口的失败计数
    async fn clear_verify_fail_count(prefix: &str, user_id: u64) -> Result<(), SvcError> {
        RedisCache::del(&Self::verify_fail_key(prefix, user_id))
            .await
            .map_err(|e| SvcError::Runtime(anyhow::anyhow!("清理口令校验失败计数失败: {e}")))?;
        Ok(())
    }

    /// 写审计：谁（user_id）、什么时候（create_ms，DAO 自动填）、成功还是失败
    ///
    /// 只写结果，不写口令、摘要、盐或任何可还原口令的字段。
    async fn audit_verify<C>(
        user: &adm_user::Model,
        success: bool,
        op_type: &str,
        op_title: &str,
        op_urn: &str,
        db: &C,
    ) -> Result<(), SvcError>
    where
        C: ConnectionTrait,
    {
        let audit = adm_op_log::ActiveModel {
            id: ActiveValue::NotSet,
            user_id: Set(user.id),
            op_type_code: Set(op_type.to_string()),
            op_title: Set(op_title.to_string()),
            op_urn: Set(op_urn.to_string()),
            remark: Set(Some(
                if success {
                    "口令校验成功"
                } else {
                    "口令校验失败"
                }
                .to_string(),
            )),
            // 口令二次确认走服务层，不经过请求中间件，拿不到 X-Session-Id；
            // 会话归属留给调用方按需补，这里不编造。
            login_log_id: Set(None),
            creater_id: Set(user.id),
            create_ms: ActiveValue::NotSet,
            updater_id: Set(user.id),
            update_ms: ActiveValue::NotSet,
        };
        AdmOpLogDao::insert(audit, db).await?;
        Ok(())
    }

    /// # 解析登录请求里的设备标识与客户端类型
    ///
    /// `device_id` 只接受十进制雪花 ID；格式不对直接判参数错误，不能悄悄换一个，
    /// 否则这次登录会挂到别的设备名下、把该设备的会话顶掉。
    /// 为空表示老客户端：本次不顶号，服务端另发一个新标识随结果返回。
    ///
    /// `client_type` 未知值归为 `other` 而不是拒绝：新端接入不该被服务端卡住，
    /// 而它只影响审计与统计，不参与任何鉴权判断。
    fn parse_device_scope(dto: &AdmLoginDto) -> Result<(Option<u64>, &'static str), SvcError> {
        let device_id = match dto
            .device_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(raw) => Some(raw.parse::<u64>().map_err(|_| {
                let mut error = ValidationError::new("invalid_device_id");
                error.message = Some(Cow::Owned("设备标识格式不正确".to_string()));
                SvcError::Validation(error)
            })?),
            None => None,
        };
        let client_type = match dto
            .client_type
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "web" => "web",
            "ios" => "ios",
            "android" => "android",
            "pc" => "pc",
            "other" => "other",
            "" => "web",
            _ => "other",
        };
        Ok((device_id, client_type))
    }

    /// # 登录（事务内）
    async fn login_in_tx<C>(
        dto: &AdmLoginDto,
        login_ip: &str,
        db: &C,
        device_id: Option<u64>,
        client_type: &str,
        replaced_session_ids: &mut Vec<u64>,
        known_user_id: &mut Option<i64>,
    ) -> Result<Ro<AdmLoginVo>, SvcError>
    where
        C: ConnectionTrait,
    {
        let now = now_ms();
        let account = dto.account.trim();

        // 1. 定位账号：四列各有唯一约束，用 OR 一次查回来。
        //    多取一条就够判断「是否命中多个账号」
        let users = adm_user::Entity::find()
            .filter(
                Condition::any()
                    .add(adm_user::Column::Name.eq(account))
                    .add(adm_user::Column::Mobile.eq(account))
                    .add(adm_user::Column::Email.eq(account))
                    .add(adm_user::Column::IdCard.eq(account)),
            )
            .limit(2)
            .all(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;

        let user = match users.len() {
            // 账号不存在与口令错误共用一句提示，避免枚举账号
            0 => return Ok(Self::login_failed()),
            // 同一个串同时是 A 的登录名、B 的手机号：无法判定，让用户改用登录名
            1 => users.into_iter().next().expect("len checked"),
            _ => {
                return Ok(Ro::warn(
                    "该标识对应多个账号，请改用登录名".to_string(),
                )
                .code(Some(ADM_CODE_ACCOUNT_AMBIGUOUS.to_string())));
            }
        };
        *known_user_id = Some(user.id);

        // 2/3. 锁定检查；已到期的定时锁当场解开
        match Self::lock_state(&user, now) {
            LockState::Timed(until) => {
                return Ok(Ro::warn(format!(
                    "账号已锁定，将于 {} 自动解锁",
                    format_ms(until)
                ))
                .code(Some(ADM_CODE_ACCOUNT_LOCKED.to_string())));
            }
            LockState::Permanent => {
                return Ok(Ro::warn("账号已锁定，请联系管理员解锁".to_string())
                    .code(Some(ADM_CODE_ACCOUNT_LOCKED.to_string())));
            }
            LockState::Expired => Self::unlock_expired(&user, now, db).await?,
            LockState::Unlocked => {}
        }

        // 4. 验口令
        if !AdmPasswordUtils::verify(&dto.login_pswd, &user.login_pswd_salt, &user.login_pswd) {
            return Self::on_password_error(&user, now, db).await;
        }

        // 5. 账号状态：口令对了才有必要告诉对方「停用 / 过期」
        if !user.enabled {
            return Ok(Ro::warn("账号已停用，请联系管理员".to_string())
                .code(Some(ADM_CODE_ACCOUNT_DISABLED.to_string())));
        }
        if let Some(expire_ms) = user.expire_ms
            && expire_ms as u64 <= now
        {
            return Ok(Ro::warn(format!("账号已于 {} 到期", format_ms(expire_ms as u64)))
                .code(Some(ADM_CODE_ACCOUNT_EXPIRED.to_string())));
        }

        // 6. 成功：同用户、同设备的旧未结束会话由本次登录顶掉。
        // 设备标识由客户端持久化；首次登录没带就当场发一个——新标识不可能命中
        // 旧会话，等价于「不顶号」，正是老客户端升级期间要的行为。
        // advisory lock 在事务提交/回滚时自动释放，串行化同一设备的并发登录；
        // 部分唯一索引 (user_id, device_id) 仍是所有写入路径的最终兜底。
        let device_id = match device_id {
            Some(device_id) => device_id,
            None => idworker::next_id()
                .map_err(|error| SvcError::Runtime(anyhow::anyhow!("生成设备标识失败: {error}")))?,
        };
        if db.get_database_backend() == DbBackend::Postgres {
            let lock_key = format!("adm:login:{user_id}:{device_id}", user_id = user.id);
            let lock_stmt = Statement::from_sql_and_values(
                DbBackend::Postgres,
                "select pg_advisory_xact_lock(hashtextextended($1, 0))",
                [lock_key.into()],
            );
            // 原生 SQL 走 execute_raw：`execute` 只接受能渲染成 Statement 的查询构造器。
            db.execute_raw(lock_stmt)
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?;
        }
        let previous = adm_login_log::Entity::find()
            .filter(adm_login_log::Column::UserId.eq(user.id))
            .filter(adm_login_log::Column::DeviceId.eq(device_id as i64))
            .filter(adm_login_log::Column::LogoutMs.is_null())
            .all(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;

        // 6.1 全局同时在线数上限。必须**在顶号写入之前**判：
        //     业务拒绝时调用方仍然会提交事务，如果先写了旧会话的 logout_ms，
        //     用户就会「被登出、又登不进来」。这里只读，拒绝时事务里没有任何写入。
        //     本次登录会让同设备的旧会话让位，所以它们不算占用新名额。
        if let Some(denied) = Self::check_global_online_limit(previous.len()).await {
            return Ok(denied);
        }

        for old in previous {
            replaced_session_ids.push(old.id as u64);
            let mut old_active: adm_login_log::ActiveModel = old.into();
            old_active.logout_ms = Set(Some(now as i64));
            old_active.logout_reason = Set(Some("replaced".to_string()));
            old_active.updater_id = Set(SYSTEM_OPERATOR_ID);
            old_active.update_ms = ActiveValue::NotSet;
            AdmLoginLogDao::update(old_active, db).await?;
        }

        // 6.2 单账号同时在线数上限：超限顶掉该账号最早的会话，不拒绝登录。
        //     放在同设备顶号之后，避免把「换设备重登」误判成超限。
        Self::trim_user_sessions(&user, replaced_session_ids, now, db).await?;

        // 清零失败计数、记录本次登录
        let mut active: adm_user::ActiveModel = user.clone().into();
        active.fail_count = Set(0);
        active.lock_until_ms = Set(None);
        active.locked = Set(false);
        active.last_login_ms = Set(Some(now as i64));
        active.updater_id = Set(user.id);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db).await?;

        let login_log = adm_login_log::ActiveModel {
            id: ActiveValue::NotSet,
            user_id: Set(Some(user.id)),
            login_ms: Set(now as i64),
            logout_ms: ActiveValue::NotSet,
            logout_reason: ActiveValue::NotSet,
            login_ip: Set(login_ip.to_string()),
            device_id: Set(Some(device_id as i64)),
            client_type: Set(Some(client_type.to_string())),
            creater_id: Set(user.id),
            create_ms: ActiveValue::NotSet,
            updater_id: Set(user.id),
            update_ms: ActiveValue::NotSet,
        };
        let login_log = AdmLoginLogDao::insert(login_log, db).await?;

        let (token, expire_ms) = AdmTokenUtils::issue(&user, login_log.id as u64)?;
        AdmTokenUtils::activate(login_log.id as u64).await;

        Ok(Ro::success("登录成功".to_string()).extra(Some(AdmLoginVo {
            token,
            token_type: "Bearer".to_string(),
            expire_ms,
            user_id: user.id as u64,
            name: user.name,
            nick_name: user.nick_name,
            account_avatar: user.account_avatar,
            login_pswd_default: user.login_pswd_default,
            // 审核口令允许留空（尚未启用审核功能），这里只判断「有没有配」。
            audit_pswd_set: !user.audit_pswd.trim().is_empty(),
            login_log_id: login_log.id as u64,
            device_id,
        })))
    }

    /// # 全局同时在线数上限判定
    ///
    /// 达到上限就拒绝本次登录。踢人换自己进来会让在线人数随登录风暴来回抖动，
    /// 容量问题应当扩容或调大上限来解决。
    ///
    /// ## 参数
    /// * `releasing` - 本次登录会顶掉的同设备旧会话数；它们提交后就会释放名额，
    ///   不能算进占用
    ///
    /// ## 返回值
    /// * `None` - 未超限（或没配上限、Redis 不可用）
    /// * `Some(Ro)` - 拒绝响应，调用方直接返回
    async fn check_global_online_limit(releasing: usize) -> Option<Ro<AdmLoginVo>> {
        let total_limit = get_max_online_total();
        if total_limit == 0 {
            return None;
        }
        // Redis 不可用时宁可让限额失效：把一次缓存抖动放大成「全站登不进来」，
        // 比短暂少拦几次登录糟糕得多。
        let total = AdmOnlineSvc::online_total().await?;
        let total = total.saturating_sub(releasing as u64);
        if total < total_limit {
            return None;
        }
        warn!("[adm] 拒绝登录：同时在线会话数 {total} 已达上限 {total_limit}");
        Some(
            Ro::warn(format!(
                "当前同时在线人数已达上限（{total_limit}），请稍后再试"
            ))
            .code(Some(ADM_CODE_ONLINE_LIMIT_REACHED.to_string())),
        )
    }

    /// # 单账号同时在线数上限：顶掉最早的会话
    ///
    /// 达到上限时把该账号**最早**的会话写结束（原因 `replaced`），不拒绝登录。
    /// 多设备用户不会被锁在门外，也挡住了单账号无限制挂机。
    ///
    /// ## 参数
    /// * `user` - 通过口令校验的账号
    /// * `replaced` - 本次登录已经顶掉的会话；这里继续追加，事务提交后统一吊销 Redis
    /// * `now` - 登录时间戳（毫秒）
    /// * `db` - 登录事务连接
    async fn trim_user_sessions<C>(
        user: &adm_user::Model,
        replaced: &mut Vec<u64>,
        now: u64,
        db: &C,
    ) -> Result<(), SvcError>
    where
        C: ConnectionTrait,
    {
        // 账号专属上限优先，没有配置才用全局默认；`super` 这类多节点共用凭证
        // 可以单独放宽，不必为了它把全站的单账号上限一起抬高。
        let per_user_limit = AdmOnlineSvc::effective_per_user_limit(user.id as u64).await;
        if per_user_limit == 0 {
            return Ok(());
        }
        let alive = AdmOnlineSvc::user_alive_sessions(user.id as u64, replaced).await?;
        // 本次登录会再占一个名额，所以存活会话数达到上限就要先腾位置
        if (alive.len() as u64) < per_user_limit {
            return Ok(());
        }
        let need = (alive.len() as u64 + 1 - per_user_limit) as usize;
        for (jti, _) in alive.into_iter().take(need) {
            // 条件更新而不是先查后改：并发登录时只有一方能写成功，
            // 另一方看到 rows_affected = 0 就不会重复吊销同一个会话。
            let updated = adm_login_log::Entity::update_many()
                .col_expr(
                    adm_login_log::Column::LogoutMs,
                    sea_orm::sea_query::Expr::value(now as i64),
                )
                .col_expr(
                    adm_login_log::Column::LogoutReason,
                    sea_orm::sea_query::Expr::value("replaced"),
                )
                .col_expr(
                    adm_login_log::Column::UpdaterId,
                    sea_orm::sea_query::Expr::value(SYSTEM_OPERATOR_ID),
                )
                .col_expr(
                    adm_login_log::Column::UpdateMs,
                    sea_orm::sea_query::Expr::value(now as i64),
                )
                .filter(adm_login_log::Column::Id.eq(jti as i64))
                .filter(adm_login_log::Column::LogoutMs.is_null())
                .exec(db)
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?;
            if updated.rows_affected > 0 {
                replaced.push(jti);
            }
        }
        Ok(())
    }

    /// 把登录业务码映射为失败日志原因；未知业务拒绝统一为 `rejected`，
    /// 避免因为新增拒绝分支而漏记。
    fn login_failure_kind(ro: &Ro<AdmLoginVo>) -> &'static str {
        match ro.code.as_deref() {
            Some(ADM_CODE_LOGIN_FAILED) => "bad_credentials",
            Some(ADM_CODE_ACCOUNT_LOCKED) => "locked",
            Some(ADM_CODE_ACCOUNT_DISABLED) => "disabled",
            Some(ADM_CODE_ACCOUNT_EXPIRED) => "expired",
            Some(ADM_CODE_ACCOUNT_AMBIGUOUS) => "ambiguous_account",
            _ => "rejected",
        }
    }

    /// 统一的「登录失败」响应
    fn login_failed() -> Ro<AdmLoginVo> {
        Ro::warn("账号或口令不正确".to_string())
            .code(Some(ADM_CODE_LOGIN_FAILED.to_string()))
    }

    /// 判定锁定状态
    fn lock_state(user: &adm_user::Model, now: u64) -> LockState {
        if !user.locked {
            return LockState::Unlocked;
        }
        match user.lock_until_ms {
            Some(until) => {
                // 负值只可能来自脏数据，按「已到期」处理（宁可放行也不要永久锁死）
                let until = until.max(0) as u64;
                if until > now {
                    LockState::Timed(until)
                } else {
                    LockState::Expired
                }
            }
            // 标着「已锁定」却没有到期时间：永久锁，等人工解
            None => LockState::Permanent,
        }
    }

    /// 解锁已到期的账号，并在 `adm_lock_log` 上补解锁时间
    async fn unlock_expired<C>(
        user: &adm_user::Model,
        now: u64,
        db: &C,
    ) -> Result<(), SvcError>
    where
        C: ConnectionTrait,
    {
        let mut active: adm_user::ActiveModel = user.clone().into();
        active.locked = Set(false);
        active.lock_until_ms = Set(None);
        active.fail_count = Set(0);
        active.updater_id = Set(SYSTEM_OPERATOR_ID);
        active.update_ms = ActiveValue::NotSet;
        AdmUserDao::update(active, db).await?;

        // 找最近一条还没解开的锁定记录；管理端直接改 lock_until_ms 的情况下没有
        // 这条记录，那就只解账号、不补日志
        let pending = adm_lock_log::Entity::find()
            .filter(adm_lock_log::Column::UserId.eq(user.id))
            .filter(adm_lock_log::Column::UnlockMs.is_null())
            .order_by_desc(adm_lock_log::Column::LockMs)
            .one(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;

        if let Some(log) = pending {
            let mut active: adm_lock_log::ActiveModel = log.into();
            active.unlock_ms = Set(Some(now as i64));
            active.unlock_reason = Set(Some("锁定到期，登录时自动解锁".to_string()));
            active.updater_id = Set(SYSTEM_OPERATOR_ID);
            active.update_ms = ActiveValue::NotSet;
            AdmLockLogDao::update(active, db).await?;
        }

        Ok(())
    }

    /// 口令错误：累加失败次数，到阈值就锁定
    async fn on_password_error<C>(
        user: &adm_user::Model,
        now: u64,
        db: &C,
    ) -> Result<Ro<AdmLoginVo>, SvcError>
    where
        C: ConnectionTrait,
    {
        // 刚验过口令说明当前没锁；计数从库里的值接着加，不改「从 0 开始」的语义
        let fail_count = user.fail_count.saturating_add(1);
        let limit = get_login_fail_limit();

        let mut active: adm_user::ActiveModel = user.clone().into();
        active.fail_count = Set(fail_count);
        active.updater_id = Set(SYSTEM_OPERATOR_ID);
        active.update_ms = ActiveValue::NotSet;

        if fail_count < limit {
            AdmUserDao::update(active, db).await?;
            return Ok(Self::login_failed());
        }

        // 到阈值：锁定 + 留痕。lock_until_ms 与 locked 一起写，
        // 到期后由登录流程自己解开（见 `unlock_expired`）
        let lock_ms = get_login_lock_ms();
        let until = now.saturating_add(lock_ms);
        active.locked = Set(true);
        active.lock_until_ms = Set(Some(until as i64));
        AdmUserDao::update(active, db).await?;

        let lock_log = adm_lock_log::ActiveModel {
            id: ActiveValue::NotSet,
            user_id: Set(Some(user.id)),
            lock_ms: Set(now as i64),
            lock_reason: Set(format!("连续 {fail_count} 次登录口令错误")),
            unlock_ms: ActiveValue::NotSet,
            unlock_reason: ActiveValue::NotSet,
            creater_id: Set(SYSTEM_OPERATOR_ID),
            create_ms: ActiveValue::NotSet,
            updater_id: Set(SYSTEM_OPERATOR_ID),
            update_ms: ActiveValue::NotSet,
        };
        AdmLockLogDao::insert(lock_log, db).await?;

        // 锁定这一刻也要给出「锁到什么时候」：用户刚把口令输错，不是攻击者，
        // 告知解锁时间能省掉一次求助
        Ok(
            Ro::warn(format!("口令错误次数过多，账号已锁定至 {}", format_ms(until)))
                .code(Some(ADM_CODE_ACCOUNT_LOCKED.to_string())),
        )
    }
}

/// # 毫秒时间戳转可读文本
///
/// 提示语里给用户看的时间。用服务器本地时区；跨时区部署时前端应自己按
/// `expire_ms` 渲染，这里的文案只是兜底。
fn format_ms(ms: u64) -> String {
    match chrono::DateTime::from_timestamp_millis(ms as i64) {
        Some(dt) => dt
            .with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
        // 超出 chrono 可表示范围（脏数据）：原样给时间戳，至少能排查
        None => format!("{ms}ms"),
    }
}

/// # 过滤组织级绑定用户的菜单
///
/// 只保留挂了「组织数据类」权限点的菜单（没挂权限点的纯容器保留），以及这些菜单
/// 在同一应用内的祖先节点；全局配置类菜单不下发，避免前端展示点进去必 403 的入口。
async fn filter_menus_for_org_scoped(
    menus: Vec<super::NavMenu>,
    db: &sea_orm::DatabaseConnection,
) -> Result<Vec<super::NavMenu>, SvcError> {
    if menus.is_empty() {
        return Ok(menus);
    }
    let menu_ids: Vec<i64> = menus.iter().map(|nav| nav.menu.id).collect();
    let links = adm_menu_perm::Entity::find()
        .filter(adm_menu_perm::Column::MenuId.is_in(menu_ids))
        .all(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?;
    if links.is_empty() {
        return Ok(menus);
    }
    let perm_ids: Vec<i64> = links
        .iter()
        .map(|link| link.perm_id)
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();
    let allowed_perm_ids: std::collections::HashSet<i64> = adm_perm::Entity::find()
        .filter(adm_perm::Column::Id.is_in(perm_ids))
        .all(db)
        .await
        .map_err(robotech::dao::DaoError::parse_db_err)?
        .into_iter()
        .filter(|perm| super::subject_allowed_for_org_scoped(&perm.subject))
        .map(|perm| perm.id)
        .collect();
    let mut perms_by_menu: std::collections::HashMap<i64, Vec<i64>> =
        std::collections::HashMap::new();
    for link in links {
        perms_by_menu.entry(link.menu_id).or_default().push(link.perm_id);
    }
    let direct_allowed: std::collections::HashSet<i64> = menus
        .iter()
        .filter(|nav| match perms_by_menu.get(&nav.menu.id) {
            // 没挂权限点的菜单（纯容器/入口）保留，由祖先规则决定是否出现
            None => true,
            Some(perm_ids) => perm_ids.iter().any(|id| allowed_perm_ids.contains(id)),
        })
        .map(|nav| nav.menu.id)
        .collect();
    let allowed_nodes: Vec<(i64, String)> = menus
        .iter()
        .filter(|nav| direct_allowed.contains(&nav.menu.id))
        .map(|nav| (nav.menu.app_id, nav.menu.tree_code.clone()))
        .collect();
    Ok(menus
        .into_iter()
        .filter(|nav| {
            direct_allowed.contains(&nav.menu.id)
                || allowed_nodes.iter().any(|(app_id, tree_code)| {
                    *app_id == nav.menu.app_id
                        && tree_code.starts_with(&nav.menu.tree_code)
                        && (tree_code.len() - nav.menu.tree_code.len()) % 3 == 0
                })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 设备标识按原样解析，客户端类型归一到约定值：
    /// 顶号键只认 device_id，类型只影响审计，未知端不能被拒绝。
    #[test]
    fn device_scope_is_parsed_and_normalized() {
        let dto = |device: Option<&str>, client: Option<&str>| AdmLoginDto {
            device_id: device.map(str::to_string),
            client_type: client.map(str::to_string),
            ..Default::default()
        };

        assert_eq!(
            AdmAuthSvc::parse_device_scope(&dto(Some(" 123456789 "), Some(" IOS "))).unwrap(),
            (Some(123456789), "ios")
        );
        // 老客户端：没有设备标识，按 web 记，不顶任何会话
        assert_eq!(
            AdmAuthSvc::parse_device_scope(&dto(None, None)).unwrap(),
            (None, "web")
        );
        // 空白等同于没传
        assert_eq!(
            AdmAuthSvc::parse_device_scope(&dto(Some("   "), Some(""))).unwrap(),
            (None, "web")
        );
        // 未知端放行但归为 other，避免新端接入被服务端卡死
        assert_eq!(
            AdmAuthSvc::parse_device_scope(&dto(None, Some("harmony"))).unwrap(),
            (None, "other")
        );
        // 非法设备标识必须拒绝：悄悄换一个会把别的设备会话顶掉
        assert!(AdmAuthSvc::parse_device_scope(&dto(Some("12ab"), None)).is_err());
    }

    /// 登录业务码必须稳定映射到失败原因，前端据此显示中文。
    #[test]
    fn login_failure_reason_mapping() {
        let cases = [
            (ADM_CODE_LOGIN_FAILED, "bad_credentials"),
            (ADM_CODE_ACCOUNT_LOCKED, "locked"),
            (ADM_CODE_ACCOUNT_DISABLED, "disabled"),
            (ADM_CODE_ACCOUNT_EXPIRED, "expired"),
            (ADM_CODE_ACCOUNT_AMBIGUOUS, "ambiguous_account"),
            ("ADM_UNKNOWN", "rejected"),
        ];
        for (code, expected) in cases {
            let ro = Ro::warn("失败".to_string()).code(Some(code.to_string()));
            assert_eq!(AdmAuthSvc::login_failure_kind(&ro), expected);
        }
    }

    /// 模拟服务端的口令选择与比较：
    /// 审核口令为空回退登录口令，否则只认审核口令
    fn verify_audit(
        audit_pswd: &str,
        audit_salt: &str,
        login_pswd: &str,
        login_salt: &str,
        input: &str,
    ) -> (AdmVerifyPswdKind, bool) {
        let (kind, stored, salt) =
            AdmAuthSvc::resolve_audit_credential(audit_pswd, audit_salt, login_pswd, login_salt);
        (kind, AdmPasswordUtils::verify(input, salt, stored))
    }

    /// 审核口令为空：登录口令通过、错误口令被拒
    #[test]
    fn audit_empty_falls_back_to_login_pswd() {
        let login_hash = "a".repeat(64);
        let login_salt = "lg2345";
        let login_stored = AdmPasswordUtils::seal(&login_hash, login_salt);

        // 登录口令（一次摘要）通过
        let (kind, ok) = verify_audit("", "", &login_stored, login_salt, &login_hash);
        assert_eq!(kind, AdmVerifyPswdKind::Login);
        assert!(ok);

        // 不是这份登录口令的摘要则被拒
        let (kind, ok) = verify_audit("", "", &login_stored, login_salt, &"b".repeat(64));
        assert_eq!(kind, AdmVerifyPswdKind::Login);
        assert!(!ok);
    }

    /// 审核口令有值：登录口令通过不了，只有审核口令能通过
    #[test]
    fn audit_set_rejects_login_pswd() {
        let login_hash = "a".repeat(64);
        let login_salt = "lg2345";
        let login_stored = AdmPasswordUtils::seal(&login_hash, login_salt);

        let audit_hash = "c".repeat(64);
        let audit_salt = "au2345";
        let audit_stored = AdmPasswordUtils::seal(&audit_hash, audit_salt);

        // 用登录口令摘要：判定走 Audit，且校验不通过
        let (kind, ok) = verify_audit(
            &audit_stored,
            audit_salt,
            &login_stored,
            login_salt,
            &login_hash,
        );
        assert_eq!(kind, AdmVerifyPswdKind::Audit);
        assert!(!ok);

        // 审核口令摘要本身可以通过
        let (kind, ok) = verify_audit(
            &audit_stored,
            audit_salt,
            &login_stored,
            login_salt,
            &audit_hash,
        );
        assert_eq!(kind, AdmVerifyPswdKind::Audit);
        assert!(ok);
    }
}
