//! 登录会话超时结算。
//!
//! 网关只负责 Redis 活跃键与最后活跃元数据，不在每个请求里写数据库。本任务
//! 低频扫描 `logout_ms IS NULL` 的记录并补写结束时间：
//! - 有活跃元数据且已空闲到期：`last_active_ms + idle_ms`，原因 `timeout`；
//! - 无元数据但已超过 JWT 绝对上限：`login_ms + token_ttl_ms`，原因 `expired`；
//! - 其余保留未结算状态，不把“Redis 键不存在”猜测成某个精确登出时刻。
//!
//! 所有更新都带 `logout_ms IS NULL` 条件，主动登出/顶号已经写过的结束时间
//! 不会被定时任务覆盖。

use crate::mo::adm_login_log;
use crate::utils::{AdmTokenUtils, get_token_ttl_ms};
use robotech::db::get_db_conn;
use robotech::svc::SvcError;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, QueryOrder, QuerySelect};
use std::sync::atomic::{AtomicBool, Ordering};
use tracing::warn;
use wheel_rs::time_utils::now_ms;

/// 每轮最多处理多少条，避免历史脏数据或 Redis 抖动时形成长任务。
const BATCH_SIZE: u64 = 200;

/// 结算后台任务只启动一次；配置热更新会再次调用 `spawn`。
static SETTLE_TASK_STARTED: AtomicBool = AtomicBool::new(false);

pub struct AdmLoginSessionSvc;

impl AdmLoginSessionSvc {
    /// 执行一轮结算；返回本轮实际结束的会话数。
    pub async fn settle_expired() -> Result<u64, SvcError> {
        let db = get_db_conn()?;
        let now = now_ms();
        let token_ttl_ms = get_token_ttl_ms();
        let mut settled = 0;
        let mut last_id = 0_i64;

        // 以 id 为游标遍历全部未结束记录。不能每轮只取最旧的固定一页：
        // 若这些会话都仍活跃，后面的已超时记录会一直被挡住。
        loop {
            let logs = adm_login_log::Entity::find()
                .filter(adm_login_log::Column::LogoutMs.is_null())
                .filter(adm_login_log::Column::Id.gt(last_id))
                .order_by_asc(adm_login_log::Column::Id)
                .limit(BATCH_SIZE)
                .all(db.as_ref())
                .await
                .map_err(robotech::dao::DaoError::parse_db_err)?;
            let batch_len = logs.len() as u64;
            let Some(last) = logs.last() else { break };
            last_id = last.id;

            for log in logs {
                let jti = log.id as u64;
                let activity = AdmTokenUtils::get_activity(jti).await;
                let (logout_ms, reason) = match activity {
                    Some(activity) => {
                        let expires_at = activity.last_active_ms.saturating_add(activity.idle_ms);
                        if expires_at > now {
                            continue;
                        }
                        (expires_at, "timeout")
                    }
                    None => {
                        // 登录后尚未经过网关请求的新会话，由 activate 写入元数据；
                        // 完全没有元数据的只可能是历史会话、Redis 数据丢失或写入失败。
                        let absolute_end = historical_absolute_end(log.login_ms, token_ttl_ms);
                        if absolute_end > now {
                            continue;
                        }
                        (absolute_end, "expired")
                    }
                };

                // 条件更新而不是先查后改：主动登出可能刚好在本轮读取后发生。
                let updated = adm_login_log::Entity::update_many()
                    .col_expr(
                        adm_login_log::Column::LogoutMs,
                        sea_orm::sea_query::Expr::value(logout_ms as i64),
                    )
                    .col_expr(
                        adm_login_log::Column::LogoutReason,
                        sea_orm::sea_query::Expr::value(reason),
                    )
                    .col_expr(
                        adm_login_log::Column::UpdaterId,
                        sea_orm::sea_query::Expr::value(0),
                    )
                    .col_expr(
                        adm_login_log::Column::UpdateMs,
                        sea_orm::sea_query::Expr::value(now as i64),
                    )
                    .filter(adm_login_log::Column::Id.eq(log.id))
                    .filter(adm_login_log::Column::LogoutMs.is_null())
                    .exec(db.as_ref())
                    .await
                    .map_err(robotech::dao::DaoError::parse_db_err)?;
                if updated.rows_affected > 0 {
                    settled += 1;
                    AdmTokenUtils::clear_activity(jti).await;
                    AdmTokenUtils::mark_offline(jti).await;
                }
            }
            if batch_len < BATCH_SIZE {
                break;
            }
        }
        // 顺带清理在线集合里 score 已过期的成员：网关每请求只 ZADD，不删成员，
        // 物理清理统一放这里（30 秒一轮），不增加请求链路的 Redis 往返。
        AdmTokenUtils::trim_online(now).await;
        Ok(settled)
    }

    /// 启动后台结算。多副本同时扫描时由条件更新保证幂等，不需要选主。
    /// 配置热更新会再次调用本函数，用静态标记保证只启动一个任务。
    pub fn spawn() {
        if SETTLE_TASK_STARTED.swap(true, Ordering::SeqCst) {
            return;
        }
        tokio::spawn(async {
            // 错开启动高峰，等数据库连接池与选项缓存就绪。
            tokio::time::sleep(std::time::Duration::from_secs(20)).await;
            loop {
                match Self::settle_expired().await {
                    Ok(count) if count > 0 => {
                        tracing::info!("[adm] 已结算 {count} 条超时/过期登录会话");
                    }
                    Ok(_) => {}
                    Err(error) => warn!("[adm] 登录会话结算失败: {error}"),
                }
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        });
    }
}

/// 供单元测试复用的纯计算：给定登录时间、绝对 TTL、当前时间，判断历史会话
/// 是否已到绝对上限。不把“无活动元数据”解释成空闲超时。
pub fn historical_absolute_end(login_ms: i64, token_ttl_ms: u64) -> u64 {
    login_ms.max(0) as u64 + token_ttl_ms
}

#[cfg(test)]
mod tests {
    use super::historical_absolute_end;

    /// 正常登录时间：绝对上限 = 登录时间 + 令牌有效期。
    #[test]
    fn 绝对上限按登录时间加有效期() {
        assert_eq!(
            historical_absolute_end(1_700_000_000_000, 43_200_000),
            1_700_043_200_000
        );
    }

    /// 历史脏数据里的负登录时间按 0 处理，不产生回绕。
    #[test]
    fn 负登录时间按零处理() {
        assert_eq!(historical_absolute_end(-5, 1000), 1000);
    }
}
