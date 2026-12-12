use robotech::macros::dao;

/// # 角色应用范围
///
/// 角色与应用的多对多关联，决定该角色能看到哪些应用。
/// 没有行时由可见应用解析器按角色菜单所属应用推导，而不是全量可见。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("role_id_and_app_id", "角色ID与应用ID"),
    ],
)]
pub struct AdmRoleAppScopeDao;
