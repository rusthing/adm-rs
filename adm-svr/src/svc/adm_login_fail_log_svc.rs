use crate::mo::adm_login_fail_log;
use robotech::db::get_db_conn;
use robotech::macros::svc;
use sea_orm::ActiveValue::Set;
use sea_orm::{ActiveValue, EntityTrait};
use tracing::warn;
use wheel_rs::time_utils::now_ms;

/// # 登录失败日志服务
///
/// 查询由 `#[svc]` 生成；写入走独立数据库连接，并且**只告警、不向登录流程抛错**。
/// 失败日志是审计副产物，不能因为它写不进去就让本来能返回的登录结果变成 500，
/// 也不能和登录事务绑定后随业务回滚。
#[svc(skip: [add, modify, save, upsert, del_by_id, del_by_query_dto, sync])]
pub struct AdmLoginFailLogSvc;

/// 一条待写入的失败尝试。
pub struct LoginFailRecord<'a> {
    pub user_id: Option<i64>,
    pub account: &'a str,
    pub reason: &'static str,
    pub detail: Option<String>,
    pub login_ip: &'a str,
    pub login_ms: i64,
}

impl AdmLoginFailLogSvc {
    /// 尽力写入一条失败日志；任何错误都只记录服务端日志。
    ///
    /// 账号与详情做长度截断，避免异常长输入撑大日志表；绝不接收口令摘要。
    pub async fn record_best_effort(record: LoginFailRecord<'_>) {
        let Ok(db) = get_db_conn() else {
            warn!("[adm] 登录失败日志未写入：数据库连接不可用");
            return;
        };
        let now = now_ms() as i64;
        let model = adm_login_fail_log::ActiveModel {
            id: ActiveValue::NotSet,
            user_id: Set(record.user_id),
            login_account: Set(truncate_chars(record.account, 50)),
            fail_reason: Set(record.reason.to_string()),
            fail_detail: Set(record.detail.map(|detail| truncate_chars(&detail, 255))),
            login_ip: Set(truncate_chars(record.login_ip, 45)),
            login_ms: Set(record.login_ms),
            creater_id: Set(0),
            create_ms: Set(now),
            updater_id: Set(0),
            update_ms: Set(now),
        };
        if let Err(error) = adm_login_fail_log::Entity::insert(model)
            .exec(db.as_ref())
            .await
        {
            warn!("[adm] 写入登录失败日志失败: {error}");
        }
    }
}

/// 按字符数截断，返回值（含省略号）不超过 `max_chars`，避免 UTF-8 边界 panic
/// 或因为多写一个省略号超过 varchar 上限。
fn truncate_chars(value: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let count = value.chars().count();
    if count <= max_chars {
        return value.to_string();
    }
    let keep = max_chars - 1;
    let truncated: String = value.chars().take(keep).collect();
    format!("{truncated}…")
}

#[cfg(test)]
mod tests {
    use super::truncate_chars;

    #[test]
    fn 按字符截断且总长度不超过上限() {
        assert_eq!(truncate_chars("账号abc", 2), "账…");
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abcd", 3), "ab…");
        assert_eq!(truncate_chars("abc", 2), "a…");
        assert_eq!(truncate_chars("abc", 0), "");
    }
}
