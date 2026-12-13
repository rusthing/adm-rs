use robotech::macros::dao;

/// # 账号级同时在线会话上限
///
/// 覆盖 `adm_option.max_online_per_user` 的全局默认值；一个账号最多一条记录，
/// 值 `0` 表示该账号不限制。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("user_id", "账号"),
    ],
)]
pub struct AdmUserOnlineLimitDao;
