use robotech::macros::dao;

/// # 组织岗位任职
///
/// 某人在某组织担任某岗位。OA 审批人（如部门主管、总经理）由这张表解析，
/// 不再靠「角色 + 组织范围」两张表拼出来，因为那种拼法会让任一部门主管
/// 对所有部门范围生效。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("org_id_and_user_id_and_role_id", "组织ID、用户ID与岗位ID"),
    ],
    foreign_keys: [
        ("org_id", "adm_org", "组织"),
        ("user_id", "adm_user", "用户"),
        ("role_id", "adm_role", "岗位"),
    ],
)]
pub struct AdmOrgUserRoleDao;
