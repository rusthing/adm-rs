use robotech::macros::dao;

/// # 登录失败日志
///
/// 只读审计表；写入由登录流程直接使用 SeaORM ActiveModel 完成，
/// 不经过通用新增接口，避免调用方伪造日志。
#[dao(
    skip = [add, modify, del_by_id, del_by_query_dto, sync],
    like_columns: [
        Column::LoginAccount,
        Column::LoginIp,
        Column::FailDetail,
    ],
)]
pub struct AdmLoginFailLogDao;
