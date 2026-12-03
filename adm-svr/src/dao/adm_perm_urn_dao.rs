use robotech::macros::dao;

/// # 权限 URN
///
/// 权限的子表：一条权限可以挂多条 `METHOD:路径`。URN **全局唯一**（1:1 权限）。
#[dao(
    unique_keys: [
        ("urn", "URN"),
    ],
    like_columns: [
        Column::Urn,
        Column::Remark,
    ],
)]
pub struct AdmPermUrnDao;
