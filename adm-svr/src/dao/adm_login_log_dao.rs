use robotech::macros::dao;

/// # 登录日志
///
/// 每次成功登录一行（即一个会话）；失败尝试见 `adm_login_fail_log`。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    like_columns: [
        Column::LoginIp,
    ],
)]
pub struct AdmLoginLogDao;
