use robotech::macros::dao;

/// # 角色用户
///
/// 角色与用户的多对多授权关系；org_id 为空表示全局角色绑定（不限组织），
/// 非空表示该角色绑定仅在该组织及其子树内生效
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("user_id_and_role_id", "用户ID与角色ID（全局绑定）"),
        ("user_id_and_role_id_and_org_id", "用户ID、角色ID与组织ID（组织绑定）"),
    ],
    foreign_keys: [
        ("user_id", "adm_user", "用户"),
        ("role_id", "adm_role", "角色"),
        ("org_id", "adm_org", "组织"),
    ],
)]
pub struct AdmRoleUserDao;
