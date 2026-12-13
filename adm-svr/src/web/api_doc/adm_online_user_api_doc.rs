use robotech::macros::api_doc;

/// # 在线用户接口文档
///
/// 分页、汇总、上限读取/修改与强制下线。
#[api_doc(
    page,
    stats,
    get_limit,
    save_limit,
    get_user_limit,
    save_user_limit,
    kick,
    kick_user
)]
pub struct AdmOnlineUserApiDoc;
