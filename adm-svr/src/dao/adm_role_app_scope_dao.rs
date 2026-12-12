use robotech::macros::dao;

/// # 角色应用范围
///
/// 角色与无菜单应用的多对多关联，决定这些应用是否可见。
/// 有菜单应用由角色已授权菜单推导，本表中的旧菜单应用行不参与计算。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("role_id_and_app_id", "角色ID与应用ID"),
    ],
)]
pub struct AdmRoleAppScopeDao;
