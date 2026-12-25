//! # 在线用户服务
//!
//! ## 「在线」的口径
//!
//! 只有一条：**网关的活跃键还在**。`adm_login_log.logout_ms IS NULL` 表示「未结算」，
//! 空闲超时的会话要等 [`crate::svc::AdmLoginSessionSvc`] 补写结束时间（最长一个
//! 结算周期），拿它当在线口径会把已经掉线的人算进来，限额也会误拦。
//!
//! 会话明细有两级来源：
//!
//! ```text
//! Redis 在线集合 adm:sess:online（网关每请求 ZADD）
//!   命中 → 成员即在线会话，score 即空闲到期时刻
//!   缺失 → 网关还是旧版本（不写这个集合）或 Redis 不可用
//!          → 退回「登录日志未结束 + 活跃键 EXISTS 校验」的兜底口径
//! ```
//!
//! 兜底口径只在升级过渡期出现，页面上用 `gatewayTracking = false` 标出来，避免
//! 运维把「网关没升级」误读成「真的没人登录」。
//!
//! ## 限额
//!
//! * 全局上限：超限**拒绝新登录**（业务编码 `ADM00012`）。踢人换自己进来会让
//!   在线人数随登录风暴来回抖动，而容量问题本该由运维扩容解决。
//! * 单账号上限：超限**顶掉该账号最早的一条会话**，与同设备重复登录的 `replaced`
//!   口径一致。多设备用户不会被锁在门外，也挡住了单账号无限制挂机。
//!
//! 判定发生在登录事务里（口令与账号状态都通过之后），踢掉的会话在事务提交后
//! 才吊销 Redis，顺序与现有顶号逻辑一致：先写库，再删键。

use crate::dao::{AdmLoginLogDao, AdmOptionDao, AdmUserDao, AdmUserOnlineLimitDao};
use crate::dto::{AdmOnlineLimitDto, AdmOnlineUserQueryDto, AdmUserOnlineLimitDto};
use crate::mo::{adm_login_log, adm_option, adm_user, adm_user_online_limit};
use crate::utils::{
    AdmTokenUtils, OPTION_MAX_ONLINE_PER_USER, OPTION_MAX_ONLINE_TOTAL, get_max_online_per_user,
    get_max_online_total, refresh_adm_option_cache,
};
use crate::vo::{
    AdmOnlineClientCountVo, AdmOnlineLimitVo, AdmOnlineStatsVo, AdmOnlineUserPageVo,
    AdmOnlineUserVo, AdmUserOnlineLimitVo,
};
use robotech::api::{PageRx, Ro, U64};
use robotech::db::get_db_conn;
use robotech::redis::get_redis_conn;
use robotech::svc::SvcError;
use sea_orm::{
    ActiveValue, ColumnTrait, Condition, EntityTrait, QueryFilter, QueryOrder, QuerySelect, Set,
};
use std::collections::{HashMap, HashSet};
use tracing::warn;
use wheel_rs::time_utils::now_ms;

/// 单次扫描的会话上限
///
/// 在线集合本身可能残留大量过期成员，`ZRANGEBYSCORE` 已按 score 过滤；这里再设
/// 一道上限，避免极端情况下一次拉几十万条把内存打满。超过上限时页面会少显示，
/// 但计数仍走 `ZCOUNT`，不会失真。
const MAX_SCAN: usize = 5000;
/// 默认每页条数
const DEFAULT_PAGE_SIZE: u64 = 20;
/// 每页条数上限
const MAX_PAGE_SIZE: u64 = 200;
/// 会话活跃元数据前缀，与网关、[`AdmTokenUtils`] 保持一致
const SESSION_ACTIVITY_PREFIX: &str = "adm:sess:last:";
/// 会话活跃键前缀，与网关、[`AdmTokenUtils`] 保持一致
const SESSION_KEY_PREFIX: &str = "adm:sess:active:";

/// 一条内部行：会话日志 + 活跃信息
struct OnlineRow {
    log: adm_login_log::Model,
    /// 空闲到期时刻（毫秒）
    expire_ms: u64,
    /// 最后活跃时刻（毫秒）
    last_active_ms: u64,
    /// 空闲时长（毫秒）
    idle_ms: u64,
}

/// # 在线用户服务
pub struct AdmOnlineSvc;

impl AdmOnlineSvc {
    /// # 在线用户分页
    ///
    /// ## 参数
    /// * `dto` - 关键字 / 客户端 / 用户筛选与分页
    ///
    /// ## 返回值
    /// * `Ro<AdmOnlineUserPageVo>` - 分页明细 + 不受筛选影响的汇总
    ///
    /// ## 错误
    /// * 数据库查询失败
    pub async fn page(dto: AdmOnlineUserQueryDto) -> Result<Ro<AdmOnlineUserPageVo>, SvcError> {
        let now = now_ms();
        let (rows, gateway_tracking) = Self::collect(now).await?;

        // 账号名要回表补，先按本次出现的用户一次性取回
        let user_ids: Vec<i64> = rows
            .iter()
            .filter_map(|row| row.log.user_id)
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        let users = Self::load_users(&user_ids).await?;
        // 账号级上限覆盖：列表里标出哪些账号被单独指定过
        let overrides = Self::load_user_overrides(&user_ids).await?;

        // 汇总按全部在线会话算，不受关键字筛选影响：KPI 卡片的数字不能因为
        // 用户在搜索框里打了两个字就变小。
        let stats = Self::stats(&rows, gateway_tracking);

        // 关键字保留原串：多关键字拆分 / 大小写 / 引号短语口径统一走 robotech::keyword，
        // 不在服务层自行 trim+小写（否则会把多关键字当成一个整体去 contains）。
        let keyword = dto
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let client_type = dto
            .client_type
            .as_deref()
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty());

        let mut filtered: Vec<OnlineRow> = rows
            .into_iter()
            .filter(|row| {
                if let Some(user_id) = dto.user_id
                    && row.log.user_id != Some(user_id as i64)
                {
                    return false;
                }
                if let Some(client_type) = client_type.as_deref()
                    && row.log.client_type.as_deref() != Some(client_type)
                {
                    return false;
                }
                match keyword.as_deref() {
                    None => true,
                    Some(keyword) => {
                        let name = users.get(&row.log.user_id.unwrap_or_default());
                        let mut haystack = String::with_capacity(64);
                        haystack.push_str(row.log.login_ip.as_str());
                        haystack.push(' ');
                        haystack.push_str(&row.log.id.to_string());
                        if let Some((name, nick_name)) = name {
                            haystack.push(' ');
                            haystack.push_str(name);
                            if let Some(nick_name) = nick_name {
                                haystack.push(' ');
                                haystack.push_str(nick_name);
                            }
                        }
                        robotech::keyword::matches_keywords(&haystack, keyword)
                    }
                }
            })
            .collect();

        // 最近登录的排前面：排查「谁在用」时第一屏就该是最新的会话
        filtered.sort_by(|left, right| right.log.login_ms.cmp(&left.log.login_ms));

        let total = filtered.len() as u64;
        let size = dto
            .size
            .unwrap_or(DEFAULT_PAGE_SIZE)
            .clamp(1, MAX_PAGE_SIZE);
        let page_num = dto.page.unwrap_or(1).max(1);
        let start = ((page_num - 1) * size).min(total) as usize;
        let end = (start + size as usize).min(filtered.len());
        let list: Vec<AdmOnlineUserVo> = filtered[start..end]
            .iter()
            .map(|row| Self::to_vo(row, &users, &overrides))
            .collect();

        Ok(
            Ro::success("查询成功".to_string()).extra(Some(AdmOnlineUserPageVo {
                page: PageRx::builder()
                    .page_num(U64(page_num))
                    .total(U64(total))
                    .list(list)
                    .build(),
                stats,
            })),
        )
    }

    /// # 当前在线汇总（不分页）
    ///
    /// 供限额设置弹窗与外部调用确认容量；页面本身从分页接口的 `stats` 里拿，
    /// 不必再调一次。
    pub async fn stats_only() -> Result<Ro<AdmOnlineStatsVo>, SvcError> {
        let (rows, gateway_tracking) = Self::collect(now_ms()).await?;
        Ok(
            Ro::success("查询成功".to_string())
                .extra(Some(Self::stats(&rows, gateway_tracking))),
        )
    }

    /// # 读取在线数上限
    pub fn limit() -> AdmOnlineLimitVo {
        AdmOnlineLimitVo {
            max_online_total: U64(get_max_online_total()),
            max_online_per_user: U64(get_max_online_per_user()),
        }
    }

    /// # 保存在线数上限
    ///
    /// 写 `adm_option` 两行并立即刷新选项快照：下一次登录就按新值判，不等定时刷新。
    /// 行不存在时补插——老库升级后 `adm_option` 里没有这两个 code。
    ///
    /// ## 参数
    /// * `dto` - 两个上限，0 表示不限制
    /// * `operator_id` - 操作者 ID，写审计列
    pub async fn save_limit(
        dto: AdmOnlineLimitDto,
        operator_id: u64,
    ) -> Result<Ro<AdmOnlineLimitVo>, SvcError> {
        let db = get_db_conn()?;
        let now = now_ms() as i64;
        let items = [
            (
                OPTION_MAX_ONLINE_TOTAL,
                "全局同时在线会话上限",
                "所有账号同时在线会话总数上限，0 = 不限制",
                dto.max_online_total,
            ),
            (
                OPTION_MAX_ONLINE_PER_USER,
                "单账号同时在线会话上限",
                "同一账号同时在线会话数上限，超限顶掉最早会话，0 = 不限制",
                dto.max_online_per_user,
            ),
        ];
        for (code, name, remark, value) in items {
            let existing = adm_option::Entity::find()
                .filter(adm_option::Column::Code.eq(code))
                .one(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?;
            match existing {
                Some(row) => {
                    let mut active: adm_option::ActiveModel = row.into();
                    active.value = Set(value.to_string());
                    active.updater_id = Set(operator_id as i64);
                    active.update_ms = ActiveValue::NotSet;
                    AdmOptionDao::update(active, db.as_ref()).await?;
                }
                None => {
                    let active = adm_option::ActiveModel {
                        id: ActiveValue::NotSet,
                        code: Set(code.to_string()),
                        name: Set(name.to_string()),
                        value: Set(value.to_string()),
                        remark: Set(Some(remark.to_string())),
                        creater_id: Set(operator_id as i64),
                        create_ms: Set(now),
                        updater_id: Set(operator_id as i64),
                        update_ms: Set(now),
                    };
                    AdmOptionDao::insert(active, db.as_ref()).await?;
                }
            }
        }
        refresh_adm_option_cache().await;
        Ok(Ro::success("已保存".to_string()).extra(Some(Self::limit())))
    }

    /// # 读取某账号的同时在线数上限
    ///
    /// ## 参数
    /// * `user_id` - 账号 ID
    ///
    /// ## 返回值
    /// * `Ro<AdmUserOnlineLimitVo>` - 生效值，以及它是否来自全局默认
    pub async fn user_limit(user_id: u64) -> Result<Ro<AdmUserOnlineLimitVo>, SvcError> {
        let db = get_db_conn()?;
        let custom = Self::find_user_override(user_id, db.as_ref()).await?;
        Ok(Ro::success("查询成功".to_string()).extra(Some(AdmUserOnlineLimitVo {
            user_id: U64(user_id),
            max_online_per_user: U64(custom.unwrap_or_else(get_max_online_per_user)),
            inherited: custom.is_none(),
        })))
    }

    /// # 保存某账号的同时在线数上限
    ///
    /// `dto.max_online_per_user` 为 `None` 时**删除**该账号的专属配置，回到全局
    /// 默认；为数字（含 0，表示该账号不限制）时写入或覆盖。
    ///
    /// ## 参数
    /// * `user_id` - 账号 ID
    /// * `dto` - 专属上限，`None` 表示删除配置
    /// * `operator_id` - 操作者 ID，写审计列
    ///
    /// ## 错误
    /// * 账号不存在（`adm_user_online_limit.user_id` 有外键，先给出明确提示而不是
    ///   把外键错误抛到前端）
    pub async fn save_user_limit(
        user_id: u64,
        dto: AdmUserOnlineLimitDto,
        operator_id: u64,
    ) -> Result<Ro<AdmUserOnlineLimitVo>, SvcError> {
        let db = get_db_conn()?;
        let now = now_ms() as i64;

        let exists = adm_user::Entity::find_by_id(user_id as i64)
            .one(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        if exists.is_none() {
            return Ok(Ro::warn(format!("账号 {user_id} 不存在")).extra(None));
        }

        let existing = adm_user_online_limit::Entity::find()
            .filter(adm_user_online_limit::Column::UserId.eq(user_id as i64))
            .one(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;

        match (dto.max_online_per_user, existing) {
            // 删除专属配置
            (None, Some(row)) => {
                adm_user_online_limit::Entity::delete_by_id(row.id)
                    .exec(db.as_ref())
                    .await
                    .map_err(robotech::dao::DaoError::parse_db_err)?;
            }
            (None, None) => {}
            // 覆盖已有配置
            (Some(value), Some(row)) => {
                let mut active: adm_user_online_limit::ActiveModel = row.into();
                active.max_online_per_user = Set(value as i64);
                active.updater_id = Set(operator_id as i64);
                AdmUserOnlineLimitDao::update(active, db.as_ref()).await?;
            }
            // 新建配置
            (Some(value), None) => {
                let active = adm_user_online_limit::ActiveModel {
                    id: ActiveValue::NotSet,
                    user_id: Set(user_id as i64),
                    max_online_per_user: Set(value as i64),
                    creater_id: Set(operator_id as i64),
                    create_ms: Set(now),
                    updater_id: Set(operator_id as i64),
                    update_ms: Set(now),
                    ..Default::default()
                };
                AdmUserOnlineLimitDao::insert(active, db.as_ref()).await?;
            }
        }

        Self::user_limit(user_id).await
    }

    /// # 某账号实际生效的同时在线数上限（登录判定用）
    ///
    /// 账号专属配置优先，没有才回落到 `adm_option.max_online_per_user`。
    /// **0 表示不限制**。
    ///
    /// 读失败时回落全局默认而不是报错：限额是保护性功能，不能因为一次查询失败
    /// 就把登录挡下来。
    pub async fn effective_per_user_limit(user_id: u64) -> u64 {
        let fallback = get_max_online_per_user();
        let Ok(db) = get_db_conn() else {
            return fallback;
        };
        match Self::find_user_override(user_id, db.as_ref()).await {
            Ok(Some(value)) => value,
            Ok(None) => fallback,
            Err(error) => {
                warn!("读取账号 {user_id} 的专属在线数上限失败，回落全局默认: {error}");
                fallback
            }
        }
    }

    /// 查某账号的专属上限；没有记录返回 `None`
    async fn find_user_override<C>(user_id: u64, db: &C) -> Result<Option<u64>, SvcError>
    where
        C: sea_orm::ConnectionTrait,
    {
        let row = adm_user_online_limit::Entity::find()
            .filter(adm_user_online_limit::Column::UserId.eq(user_id as i64))
            .one(db)
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        // 负数是不该出现的数据（写入路径只收 u64）；当作没有配置，回落全局默认
        Ok(row.and_then(|row| {
            (row.max_online_per_user >= 0).then_some(row.max_online_per_user as u64)
        }))
    }

    /// # 强制下线单条会话
    ///
    /// 先写库再删 Redis（与登出同序）：反过来的话，日志写着已结束而令牌还能用。
    ///
    /// ## 返回值
    /// * `Ro<bool>` - `true` 表示这次真的结束了会话；`false` 表示会话已不存在或已结束
    pub async fn kick(jti: u64, operator_id: u64) -> Result<Ro<bool>, SvcError> {
        let db = get_db_conn()?;
        let existing = adm_login_log::Entity::find_by_id(jti as i64)
            .one(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        let Some(log) = existing else {
            return Ok(Ro::warn("会话不存在或已被清理".to_string()).extra(Some(false)));
        };
        if log.logout_ms.is_some() {
            return Ok(Ro::warn("该会话已经结束".to_string()).extra(Some(false)));
        }
        Self::close_session(log, "revoked", operator_id).await?;
        if let Err(error) = AdmTokenUtils::revoke(jti).await {
            // 库里已结束，Redis 删除失败只会让令牌多活到下次网关校验失败，
            // 不影响「已强制下线」这个结论，因此只告警。
            warn!("强制下线后吊销会话 {jti} 失败: {error}");
        }
        Ok(Ro::success("已强制下线".to_string()).extra(Some(true)))
    }

    /// # 强制某账号全部下线
    ///
    /// ## 返回值
    /// * `Ro<U64>` - 本次结束的会话条数
    pub async fn kick_user(user_id: u64, operator_id: u64) -> Result<Ro<U64>, SvcError> {
        let db = get_db_conn()?;
        let logs = adm_login_log::Entity::find()
            .filter(adm_login_log::Column::UserId.eq(user_id as i64))
            .filter(adm_login_log::Column::LogoutMs.is_null())
            .all(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        let mut count = 0_u64;
        for log in logs {
            let jti = log.id as u64;
            Self::close_session(log, "revoked", operator_id).await?;
            if let Err(error) = AdmTokenUtils::revoke(jti).await {
                warn!("强制下线后吊销会话 {jti} 失败: {error}");
            }
            count += 1;
        }
        Ok(Ro::success(format!("已下线 {count} 个会话")).extra(Some(U64(count))))
    }

    /// # 某账号当前存活的会话（登录限额用）
    ///
    /// 「存活」= 登录日志未结束 **且** 网关活跃键还在。后者过滤掉那些已经空闲
    /// 超时、只是还没被结算任务补写结束时间的会话，否则限额会把这些幽灵会话
    /// 也算进去，导致正常登录被误顶。
    ///
    /// ## 参数
    /// * `user_id` - 目标账号
    /// * `exclude` - 本次登录已经顶掉的会话（它们的 Redis 键要等事务提交后才删，
    ///   现在查还会是「活着」的）
    ///
    /// ## 返回值
    /// * `Vec<(会话 ID, 登录时间)>`，按登录时间升序（最早的在前）
    pub async fn user_alive_sessions(
        user_id: u64,
        exclude: &[u64],
    ) -> Result<Vec<(u64, u64)>, SvcError> {
        let db = get_db_conn()?;
        let logs = adm_login_log::Entity::find()
            .filter(adm_login_log::Column::UserId.eq(user_id as i64))
            .filter(adm_login_log::Column::LogoutMs.is_null())
            .order_by_asc(adm_login_log::Column::LoginMs)
            .all(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        let candidates: Vec<adm_login_log::Model> = logs
            .into_iter()
            .filter(|log| !exclude.contains(&(log.id as u64)))
            .collect();
        let alive = Self::filter_alive(candidates).await;
        Ok(alive
            .into_iter()
            .map(|log| (log.id as u64, log.login_ms as u64))
            .collect())
    }

    /// # 全局在线会话数（登录限额用）
    ///
    /// Redis 不可用时返回 `None`：宁可让限额失效，也不能在缓存故障时把全站登录
    /// 挡死——那会把一次 Redis 抖动放大成整站不可用。
    pub async fn online_total() -> Option<u64> {
        AdmTokenUtils::online_count(now_ms()).await
    }

    /// 结束一条会话：写 `logout_ms` / `logout_reason`。
    async fn close_session(
        log: adm_login_log::Model,
        reason: &str,
        operator_id: u64,
    ) -> Result<(), SvcError> {
        let db = get_db_conn()?;
        let mut active: adm_login_log::ActiveModel = log.into();
        active.logout_ms = Set(Some(now_ms() as i64));
        active.logout_reason = Set(Some(reason.to_string()));
        active.updater_id = Set(operator_id as i64);
        active.update_ms = ActiveValue::NotSet;
        AdmLoginLogDao::update(active, db.as_ref()).await?;
        Ok(())
    }

    /// 收集在线会话：优先读在线集合，缺失时退回登录日志 + 活跃键校验。
    async fn collect(now: u64) -> Result<(Vec<OnlineRow>, bool), SvcError> {
        let members = AdmTokenUtils::online_members(now, MAX_SCAN).await;
        let (logs, expires, gateway_tracking) = match members {
            Some(members) => {
                let ids: Vec<i64> = members.iter().map(|(jti, _)| *jti as i64).collect();
                let expires: HashMap<i64, u64> = members
                    .iter()
                    .map(|(jti, expire)| (*jti as i64, *expire))
                    .collect();
                (Self::open_logs_by_ids(&ids).await?, expires, true)
            }
            None => {
                let db = get_db_conn()?;
                let logs = adm_login_log::Entity::find()
                    .filter(adm_login_log::Column::LogoutMs.is_null())
                    .order_by_desc(adm_login_log::Column::LoginMs)
                    .limit(MAX_SCAN as u64)
                    .all(db.as_ref())
                    .await
                    .map_err(robotech::dao::DaoError::parse_db_err)?;
                (Self::filter_alive(logs).await, HashMap::new(), false)
            }
        };

        let ids: Vec<i64> = logs.iter().map(|log| log.id).collect();
        let activities = Self::load_activities(&ids).await;
        let rows = logs
            .into_iter()
            .map(|log| {
                let activity = activities.get(&log.id).copied();
                let last_active_ms = activity
                    .map(|(last_active_ms, _)| last_active_ms)
                    .unwrap_or(log.login_ms as u64);
                let idle_ms = activity.map(|(_, idle_ms)| idle_ms).unwrap_or(0);
                // 兜底口径既没有在线集合的 score、也没有活跃元数据时，到期时刻是未知的。
                // 这里给 0（页面显示「未知」）而不是拿登录时间凑一个——凑出来的值一定是
                // 过去时刻，会把「活着但没有元数据的会话」误标成已超时。
                let expire_ms = expires
                    .get(&log.id)
                    .copied()
                    .or_else(|| activity.map(|(last_active_ms, idle_ms)| last_active_ms.saturating_add(idle_ms)))
                    .unwrap_or(0);
                OnlineRow {
                    log,
                    expire_ms,
                    last_active_ms,
                    idle_ms,
                }
            })
            .collect();
        Ok((rows, gateway_tracking))
    }

    /// 按 ID 取未结束的登录日志；`ids` 可能上千条，分块查询避开 SQL 参数上限。
    async fn open_logs_by_ids(ids: &[i64]) -> Result<Vec<adm_login_log::Model>, SvcError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let db = get_db_conn()?;
        let mut logs = Vec::with_capacity(ids.len());
        for chunk in ids.chunks(1000) {
            let rows = adm_login_log::Entity::find()
                .filter(adm_login_log::Column::Id.is_in(chunk.iter().copied()))
                .filter(adm_login_log::Column::LogoutMs.is_null())
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?;
            logs.extend(rows);
        }
        Ok(logs)
    }

    /// 只保留活跃键还在的会话。
    ///
    /// Redis 故障时返回空集合：判定不了就不要踢人、不要拒绝登录。代价是故障
    /// 期间限额不生效，但总比把用户挡在门外强。
    async fn filter_alive(logs: Vec<adm_login_log::Model>) -> Vec<adm_login_log::Model> {
        if logs.is_empty() {
            return logs;
        }
        let Ok(mut conn) = get_redis_conn() else {
            warn!("在线会话校验跳过：Redis 连接不可用");
            return Vec::new();
        };
        let mut pipe = redis::pipe();
        for log in &logs {
            pipe.cmd("EXISTS")
                .arg(format!("{SESSION_KEY_PREFIX}{}", log.id));
        }
        let result: redis::RedisResult<Vec<i64>> = pipe.query_async(&mut conn).await;
        let Ok(flags) = result else {
            warn!("在线会话校验失败：读取活跃键出错");
            return Vec::new();
        };
        logs.into_iter()
            .zip(flags)
            .filter_map(|(log, alive)| (alive == 1).then_some(log))
            .collect()
    }

    /// 批量读取最后活跃元数据：`id -> (last_active_ms, idle_ms)`
    ///
    /// 元数据缺失（Redis 重启、历史会话）时调用方退回登录时间，不编造活跃时刻。
    async fn load_activities(ids: &[i64]) -> HashMap<i64, (u64, u64)> {
        let mut map = HashMap::new();
        if ids.is_empty() {
            return map;
        }
        let Ok(mut conn) = get_redis_conn() else {
            return map;
        };
        let mut pipe = redis::pipe();
        for id in ids {
            pipe.cmd("GET")
                .arg(format!("{SESSION_ACTIVITY_PREFIX}{id}"));
        }
        let result: redis::RedisResult<Vec<Option<String>>> = pipe.query_async(&mut conn).await;
        let Ok(values) = result else {
            warn!("读取会话活跃元数据失败，最后活跃时间退回登录时间");
            return map;
        };
        for (id, raw) in ids.iter().zip(values) {
            let Some(raw) = raw else { continue };
            match serde_json::from_str::<AdmTokenActivity>(&raw) {
                Ok(activity) => {
                    map.insert(*id, (activity.last_active_ms, activity.idle_ms));
                }
                Err(error) => warn!("会话 {id} 活跃元数据解析失败: {error}"),
            }
        }
        map
    }

    /// 批量取账号级上限覆盖：`user_id -> max_online_per_user`
    ///
    /// 列表只展示这个账号有没有专属值，一次查询取齐，不要在渲染每行时各查一次。
    async fn load_user_overrides(ids: &[i64]) -> Result<HashMap<i64, u64>, SvcError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let db = get_db_conn()?;
        let rows = adm_user_online_limit::Entity::find()
            .filter(adm_user_online_limit::Column::UserId.is_in(ids.iter().copied()))
            .all(db.as_ref())
            .await
            .map_err(robotech::dao::DaoError::parse_db_err)?;
        Ok(rows
            .into_iter()
            .filter(|row| row.max_online_per_user >= 0)
            .map(|row| (row.user_id, row.max_online_per_user as u64))
            .collect())
    }

    /// 按用户 ID 批量取账号名；走 DAO 以继续应用数据范围策略。
    async fn load_users(ids: &[i64]) -> Result<HashMap<i64, (String, Option<String>)>, SvcError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let db = get_db_conn()?;
        let users = AdmUserDao::list_by_condition::<_, adm_user::Model>(
            Condition::all().add(adm_user::Column::Id.is_in(ids.iter().copied())),
            &Some("id:asc".to_string()),
            db.as_ref(),
        )
        .await?;
        Ok(users
            .into_iter()
            .map(|user| (user.id, (user.name, user.nick_name)))
            .collect())
    }

    fn stats(rows: &[OnlineRow], gateway_tracking: bool) -> AdmOnlineStatsVo {
        let mut users = HashSet::new();
        let mut client_counts: HashMap<Option<String>, u64> = HashMap::new();
        for row in rows {
            if let Some(user_id) = row.log.user_id {
                users.insert(user_id);
            }
            *client_counts.entry(row.log.client_type.clone()).or_insert(0) += 1;
        }
        let mut client_counts: Vec<AdmOnlineClientCountVo> = client_counts
            .into_iter()
            .map(|(client_type, count)| AdmOnlineClientCountVo {
                client_type,
                count: U64(count),
            })
            .collect();
        // 数量降序，同数量按类型名稳定排序，刷新时不跳行
        client_counts.sort_by(|left, right| {
            right
                .count
                .0
                .cmp(&left.count.0)
                .then_with(|| left.client_type.cmp(&right.client_type))
        });
        AdmOnlineStatsVo {
            online_total: U64(rows.len() as u64),
            online_users: U64(users.len() as u64),
            client_counts,
            max_online_total: U64(get_max_online_total()),
            max_online_per_user: U64(get_max_online_per_user()),
            gateway_tracking,
        }
    }

    fn to_vo(
        row: &OnlineRow,
        users: &HashMap<i64, (String, Option<String>)>,
        overrides: &HashMap<i64, u64>,
    ) -> AdmOnlineUserVo {
        let user = row.log.user_id.and_then(|id| users.get(&id));
        let custom = row
            .log
            .user_id
            .and_then(|id| overrides.get(&id).copied());
        AdmOnlineUserVo {
            id: U64(row.log.id as u64),
            user_id: row.log.user_id.map(|id| U64(id as u64)),
            user_name: user.map(|(name, _)| name.clone()),
            nick_name: user.and_then(|(_, nick_name)| nick_name.clone()),
            login_ip: row.log.login_ip.clone(),
            client_type: row.log.client_type.clone(),
            device_id: row.log.device_id.map(|id| U64(id as u64)),
            login_ms: U64(row.log.login_ms as u64),
            last_active_ms: U64(row.last_active_ms),
            expire_ms: U64(row.expire_ms),
            idle_ms: U64(row.idle_ms),
            max_online_per_user: U64(custom.unwrap_or_else(get_max_online_per_user)),
            per_user_limit_custom: custom.is_some(),
        }
    }
}

/// 网关写入的活跃元数据，字段与 gatex 的 JSON 对齐。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdmTokenActivity {
    last_active_ms: u64,
    idle_ms: u64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 汇总按客户端分组、按用户去重，空客户端单独成组
    #[test]
    fn stats_groups_by_client_and_user() {
        let rows = vec![
            row(1, Some(10), Some("web")),
            row(2, Some(10), Some("web")),
            row(3, Some(11), None),
        ];
        let stats = AdmOnlineSvc::stats(&rows, true);
        assert_eq!(stats.online_total.0, 3);
        assert_eq!(stats.online_users.0, 2);
        assert_eq!(stats.client_counts[0].client_type.as_deref(), Some("web"));
        assert_eq!(stats.client_counts[0].count.0, 2);
        assert!(stats.gateway_tracking);
    }

    fn row(id: i64, user_id: Option<i64>, client_type: Option<&str>) -> OnlineRow {
        let mut log = adm_login_log::Model::default();
        log.id = id;
        log.user_id = user_id;
        log.login_ms = 1_700_000_000_000;
        log.login_ip = "127.0.0.1".to_string();
        log.client_type = client_type.map(str::to_string);
        log.create_ms = 1_700_000_000_000;
        log.update_ms = 1_700_000_000_000;
        OnlineRow {
            log,
            expire_ms: 1_700_000_100_000,
            last_active_ms: 1_700_000_000_000,
            idle_ms: 100_000,
        }
    }
}
