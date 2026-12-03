use robotech::macros::dao;

/// # 权限
///
/// 一个权限 = 主体 + 操作；HTTP URN 见 `adm_perm_urn` 子表（一条权限可挂多条）。
/// 与角色的关联见 role_perm，与菜单的关联见 menu_perm。
///
/// 唯一键名与数据库里的约束名对齐（`ak_{列名_and_连接}_{表名}`），
/// 对不上就会把「重复键」的错误退化成 500。
#[dao(
    unique_keys: [
        ("group_id_and_name", "分组ID与名称"),
        ("subject_and_op", "主体与操作类型"),
    ],
    like_columns: [
        Column::Subject,
        Column::OpTypeCode,
        Column::Name,
        Column::Remark,
    ],
)]
pub struct AdmPermDao;
