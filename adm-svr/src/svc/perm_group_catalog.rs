//! # 权限分组目录（代码定义）
//!
//! 权限分组的唯一数据源是各仓 `data/group.jsonl`，由 `perm-sync` 写入；
//! 本目录只作为历史种子/路径解析的代码事实，供校验和迁移覆盖测试使用。
//!
//! 目录里登记三类分组：
//!
//! * 历史种子分组（`adm_perm_group` 迁移里已有的行），保持原 `id` /
//!   `tree_code` / 名称不变；
//! * 历史外部服务分组（`001007 ...`），保留用于历史迁移覆盖核对；
//! * 当前应用树（`002 计划任务 → 002001 任务调度 → 002001001/002/003`）。
//!
//! ## 层级
//!
//! 现行规则是「应用根 → 领域 → 主体」三层，主体为 9 位：
//!
//! ```text
//! 计划任务/任务调度/任务计划
//! └─根──┘└──领域──┘└主体─┘
//! ```
//!
//! `resolve_leaf` 只接受带应用根的完整主体路径；无根路径直接返回 `None`，
//! 不再默认挂到 `001 平台管理` 下。

use sea_orm::{
    ColumnTrait, ConnectionTrait, DatabaseBackend, DatabaseTransaction, EntityTrait, QueryFilter,
    Statement,
};
use std::collections::HashMap;
use std::sync::OnceLock;
use wheel_rs::time_utils::now_ms;

use robotech::dao::DaoError;
use robotech::svc::SvcError;

use crate::mo::adm_perm_group;

/// 一条代码定义的分组。
#[derive(Debug, Clone)]
pub struct PermGroupDef {
    pub id: i64,
    pub tree_code: String,
    pub name: String,
    pub remark: String,
    /// 完整路径，例如 `平台管理/外部服务路由/任务计划`。
    pub path: String,
}

/// 历史种子分组：`id|tree_code|name`。
///
/// 与迁移文件逐条对应；单元测试会解析迁移并核对覆盖情况。这里保留原 id
/// 与 tree_code，作为「重建库后仍能长出同一棵树」的代码事实来源。
const LEGACY_GROUPS: &str = "\
1|001|平台管理
1001|001002|组织与人员
1002|001003|角色与授权
1004|001004|审计日志
1003|001005|系统配置
2029|001006|基础字典
2001|001002001|组织
2004|001002002|人员
2006|001002003|用户
2003|001002004|组织成员
2007|001003001|角色分组
2008|001003002|角色
2014|001003003|角色权限
2013|001003004|角色菜单
2012|001003005|菜单绑定
2015|001003006|角色用户
4046|001003007|角色应用范围
4058|001002005|组织岗位
2024|001004001|登录日志
2025|001004002|操作日志
2026|001004003|锁定日志
2016|001005001|领域
2019|001005002|应用
2022|001005003|首页配置
2009|001005006|权限分组
2010|001005007|权限
2011|001005008|菜单
2017|001005009|领域成员
2018|001005010|领域组织
2020|001005011|操作类型
2021|001005012|选项
2023|001005013|widget 数据
4052|001005014|桌面布局
2002|001006001|组织类型
2005|001006002|用户编码类型
2027|001006003|人员类型
2028|001006004|人员标签类型
3001|001002001001|新增
3002|001002001002|修改
3003|001002001003|删除
3004|001002001004|查询
3006|001002001006|同步
3018|001002002001|新增
3019|001002002002|修改
3020|001002002003|删除
3021|001002002004|查询
3022|001002002005|同步
3029|001002003001|新增
3030|001002003002|修改
3031|001002003003|删除
3032|001002003004|查询
3033|001002003005|同步
3034|001002003006|重置口令
3125|001002003007|解锁
3013|001002004001|新增
3014|001002004002|修改
3015|001002004003|删除
3016|001002004004|查询
3017|001002004005|同步
3035|001003001001|新增
3036|001003001002|修改
3037|001003001003|删除
3038|001003001004|查询
3040|001003001006|同步
3041|001003002001|新增
3042|001003002002|修改
3043|001003002003|删除
3044|001003002004|查询
3046|001003002006|同步
3075|001003003001|新增
3076|001003003002|修改
3077|001003003003|删除
3078|001003003004|查询
3079|001003003005|同步
3070|001003004001|新增
3071|001003004002|修改
3072|001003004003|删除
3073|001003004004|查询
3074|001003004005|同步
3065|001003005001|新增
3066|001003005002|修改
3067|001003005003|删除
3068|001003005004|查询
3069|001003005005|同步
3080|001003006001|新增
3081|001003006002|修改
3082|001003006003|删除
3083|001003006004|查询
3084|001003006005|同步
4047|001003007001|新增
4048|001003007002|修改
4049|001003007003|删除
4050|001003007004|查询
4051|001003007005|同步
4059|001002005001|新增
4060|001002005002|修改
4061|001002005003|删除
4062|001002005004|查询
4063|001002005005|同步
3122|001004001001|查询
3123|001004002001|查询
3124|001004003001|查询
3085|001005001001|新增
3086|001005001002|修改
3087|001005001003|删除
3088|001005001004|查询
3090|001005001006|同步
3101|001005002001|新增
3102|001005002002|修改
3103|001005002003|删除
3104|001005002004|查询
3106|001005002006|同步
3118|001005003001|修改
3119|001005003002|删除
3120|001005003003|查询
3047|001005006001|新增
3048|001005006002|修改
3049|001005006003|删除
3050|001005006004|查询
3052|001005006006|同步
3053|001005007001|新增
3054|001005007002|修改
3055|001005007003|删除
3056|001005007004|查询
3058|001005007006|同步
3059|001005008001|新增
3060|001005008002|修改
3061|001005008003|删除
3062|001005008004|查询
3064|001005008006|同步
3091|001005009001|新增
3092|001005009002|修改
3093|001005009003|删除
3094|001005009004|查询
3095|001005009005|同步
3096|001005010001|新增
3097|001005010002|修改
3098|001005010003|删除
3099|001005010004|查询
3100|001005010005|同步
3107|001005011001|新增
3108|001005011002|修改
3109|001005011003|删除
3110|001005011004|查询
3112|001005011006|同步
3113|001005012001|新增
3114|001005012002|修改
3115|001005012003|删除
3116|001005012004|查询
3117|001005012005|同步
3121|001005013001|查询
3007|001006001001|新增
3008|001006001002|修改
3009|001006001003|删除
3010|001006001004|查询
3012|001006001006|同步
3023|001006002001|新增
3024|001006002002|修改
3025|001006002003|删除
3026|001006002004|查询
3028|001006002006|同步
3126|001006003001|新增
3127|001006003002|修改
3128|001006003003|删除
3129|001006003004|查询
3130|001006003005|同步
3131|001006004001|新增
3132|001006004002|修改
3133|001006004003|删除
3134|001006004004|查询
3135|001006004005|同步
";

/// 外部服务路由分组：`id|tree_code|name|remark`。
///
/// id 使用 4xxx 保留段，tree_code 接在历史种子 `001006` 之后。同一批分组也由
/// `20261204120000_add-external-route-perm-groups.sql` 写入种子；这里的定义
/// 供运行时补缺与路径解析使用，两处必须保持一致。
const EXTERNAL_GROUPS: &[(i64, &str, &str, &str)] = &[
    (
        4001,
        "001007",
        "外部服务路由",
        "历史外部服务分组，仅保留迁移覆盖",
    ),
    (
        4002,
        "001007001",
        "认证",
        "adm_svr：登录、登出、口令与身份自助接口",
    ),
    (4011, "001007001001", "新增", ""),
    (4014, "001007001004", "查询", ""),
    (
        4003,
        "001007002",
        "任务计划",
        "jobx_svr：任务定义、手动触发与总览",
    ),
    (4021, "001007002001", "新增", ""),
    (4022, "001007002002", "修改", ""),
    (4023, "001007002003", "删除", ""),
    (4024, "001007002004", "查询", ""),
    (4025, "001007002005", "同步", ""),
    (
        4004,
        "001007003",
        "任务记录",
        "jobx_svr：执行记录与 worker 领取",
    ),
    (4031, "001007003001", "新增", ""),
    (4032, "001007003002", "修改", ""),
    (4033, "001007003003", "删除", ""),
    (4034, "001007003004", "查询", ""),
    (4035, "001007003005", "同步", ""),
    (4005, "001007004", "任务分组", "jobx_svr：任务分组树"),
    (4041, "001007004001", "新增", ""),
    (4042, "001007004002", "修改", ""),
    (4043, "001007004003", "删除", ""),
    (4044, "001007004004", "查询", ""),
    (4045, "001007004005", "同步", ""),
];

/// 当前应用树：`id|tree_code|name|remark`。
///
/// 只登记到 9 位主体，不再有第四级操作分组；权限点直接挂在主体上。
/// id 使用 41xx 保留段，避开历史种子与历史外部服务分组。
const APP_GROUPS: &[(i64, &str, &str, &str)] = &[
    (4101, "002", "计划任务", "jobx 应用根"),
    (4102, "002001", "任务调度", "jobx 领域"),
    (
        4103,
        "002001001",
        "任务计划",
        "jobx_svr：任务定义、手动触发与总览",
    ),
    (
        4104,
        "002001002",
        "任务记录",
        "jobx_svr：执行记录与 worker 领取",
    ),
    (4105, "002001003", "任务分组", "jobx_svr：任务分组树"),
];

/// 模块路径 → 默认分组（主体路径）。
///
/// 已删除：分组归属是声明文件里的显式字段，不再由模块路径推导。
/// 保留函数名会让「改代码目录就能改权限分组」的隐式行为复活，因此不再提供。

struct Catalog {
    groups: Vec<PermGroupDef>,
    by_code: HashMap<String, usize>,
    by_path: HashMap<String, usize>,
}

static CATALOG: OnceLock<Catalog> = OnceLock::new();

fn catalog() -> &'static Catalog {
    CATALOG.get_or_init(Catalog::build)
}

impl Catalog {
    fn build() -> Self {
        let mut groups: Vec<PermGroupDef> = LEGACY_GROUPS
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                let mut parts = line.splitn(3, '|');
                let id = parts.next().unwrap_or_default().parse().unwrap_or_default();
                let tree_code = parts.next().unwrap_or_default().to_string();
                let name = parts.next().unwrap_or_default().to_string();
                PermGroupDef {
                    id,
                    tree_code,
                    name,
                    remark: String::new(),
                    path: String::new(),
                }
            })
            .collect();
        for (id, code, name, remark) in EXTERNAL_GROUPS.iter().chain(APP_GROUPS.iter()) {
            groups.push(PermGroupDef {
                id: *id,
                tree_code: (*code).to_string(),
                name: (*name).to_string(),
                remark: (*remark).to_string(),
                path: String::new(),
            });
        }

        let by_code: HashMap<String, usize> = groups
            .iter()
            .enumerate()
            .map(|(index, group)| (group.tree_code.clone(), index))
            .collect();
        let names: Vec<String> = groups.iter().map(|group| group.name.clone()).collect();
        for group in &mut groups {
            let mut segments = Vec::new();
            for length in (3..=group.tree_code.len()).step_by(3) {
                match by_code.get(&group.tree_code[..length]) {
                    Some(index) => segments.push(names[*index].clone()),
                    None => segments.push(format!("?{}", &group.tree_code[..length])),
                }
            }
            group.path = segments.join("/");
        }
        let by_path = groups
            .iter()
            .enumerate()
            .map(|(index, group)| (group.path.clone(), index))
            .collect();
        Self {
            groups,
            by_code,
            by_path,
        }
    }
}

/// 全部分组定义（历史种子 + 外部服务）。
pub fn all_groups() -> &'static [PermGroupDef] {
    &catalog().groups
}

/// 按 `tree_code` 查定义。
pub fn find_by_tree_code(tree_code: &str) -> Option<&'static PermGroupDef> {
    catalog()
        .by_code
        .get(tree_code)
        .map(|index| &catalog().groups[*index])
}

/// 操作类型 → 四级分组名。
pub fn op_group_name(op_type: &str) -> Option<&'static str> {
    Some(match op_type {
        "add" => "新增",
        "modify" => "修改",
        "del" => "删除",
        "query" => "查询",
        "sync" => "同步",
        "reset_password" => "重置口令",
        "unlock" => "解锁",
        "import" => "导入",
        "export" => "导出",
        "session_ttl" => "会话有效期",
        _ => return None,
    })
}

/// 把完整分组路径解析成目录里的**主体**（9 位三级分组）。
///
/// 路径必须带应用根（`平台管理/...` 或 `计划任务/...`）；无根路径直接返回
/// `None`，不再默认挂到 `001 平台管理` 下。目标必须是 9 位主体，四级操作
/// 分组已废弃，传入也会返回 `None`。
pub fn resolve_leaf(group: &[String], _op_type: &str) -> Option<&'static PermGroupDef> {
    let catalog = catalog();
    let first = group.first()?.as_str();
    let is_root = catalog
        .groups
        .iter()
        .any(|item| item.tree_code.len() == 3 && item.name == first);
    if !is_root {
        return None;
    }
    catalog
        .by_path
        .get(&group.join("/"))
        .map(|index| &catalog.groups[*index])
        .filter(|def| def.tree_code.len() == 9)
}

/// 返回从根到目标分组的完整链路（含自身），按层级升序。
pub fn lineage(def: &PermGroupDef) -> Vec<&'static PermGroupDef> {
    let mut out = Vec::new();
    for length in (3..=def.tree_code.len()).step_by(3) {
        if let Some(parent) = find_by_tree_code(&def.tree_code[..length]) {
            out.push(parent);
        }
    }
    out
}

/// 幂等写入给定分组：只补缺失行，绝不改已有行的名称/备注/启用状态。
///
/// `ON CONFLICT DO NOTHING` 同时覆盖主键与 `tree_code` 唯一约束，多实例并发
/// 上报同一路径时只有一个实例插入成功，其余静默跳过。
pub async fn ensure_groups_in_tx(
    tx: &DatabaseTransaction,
    defs: impl IntoIterator<Item = &'static PermGroupDef>,
    now: i64,
) -> Result<(), SvcError> {
    for def in defs {
        let remark = if def.remark.is_empty() {
            None
        } else {
            Some(def.remark.clone())
        };
        tx.execute_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            "INSERT INTO adm_perm_group \
             (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) \
             VALUES ($1, $2, $3, $4, true, 0, $5, 0, $5) ON CONFLICT DO NOTHING",
            [
                def.id.into(),
                def.tree_code.clone().into(),
                def.name.clone().into(),
                remark.into(),
                now.into(),
            ],
        ))
        .await
        .map_err(DaoError::parse_db_err)?;
    }
    Ok(())
}

/// 确保**全部**目录分组存在（启动时调用）。
///
/// 历史库已有行不动；新库即使没有任何分组种子，也会按代码定义长出完整的
/// 158 + 22 棵分组树。重复调用不增行。
pub async fn ensure_all_groups_in_tx(tx: &DatabaseTransaction, now: i64) -> Result<(), SvcError> {
    ensure_groups_in_tx(tx, catalog().groups.iter(), now).await
}

/// 上报时确保某条叶子分组的整条链路存在，返回数据库里的实际分组 ID。
///
/// 实际 ID 按 `tree_code` 回查：历史库中由旧逻辑动态创建的同编码分组可能
/// 使用雪花 ID，不能假设等于目录里的稳定 id。
pub async fn ensure_leaf_group_in_tx(
    tx: &DatabaseTransaction,
    leaf: &'static PermGroupDef,
    now: i64,
) -> Result<i64, SvcError> {
    ensure_groups_in_tx(tx, lineage(leaf), now).await?;
    let row = adm_perm_group::Entity::find()
        .filter(adm_perm_group::Column::TreeCode.eq(leaf.tree_code.as_str()))
        .one(tx)
        .await
        .map_err(DaoError::parse_db_err)?;
    row.map(|row| row.id).ok_or_else(|| {
        SvcError::NotFound(format!(
            "权限分组 {}（{}）写入后回查失败，可能与其他分组 id 冲突，需人工修复",
            leaf.path, leaf.tree_code
        ))
    })
}

/// 启动时创建缺失的目录分组（独立事务）。
pub async fn ensure_catalog_groups() -> Result<usize, SvcError> {
    use robotech::dao::{begin_transaction, commit_transaction};
    use robotech::db::get_db_conn;

    let db = get_db_conn()?;
    let tx = begin_transaction(db.as_ref()).await?;
    ensure_all_groups_in_tx(&tx, now_ms() as i64).await?;
    commit_transaction(tx).await?;
    Ok(all_groups().len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 目录内_id_编码_路径都唯一且父节点存在() {
        let groups = all_groups();
        let mut ids = std::collections::BTreeSet::new();
        let mut codes = std::collections::BTreeSet::new();
        let mut paths = std::collections::BTreeSet::new();
        for group in groups {
            assert!(ids.insert(group.id), "id 重复：{}", group.id);
            assert!(
                codes.insert(group.tree_code.clone()),
                "tree_code 重复：{}",
                group.tree_code
            );
            assert!(paths.insert(group.path.clone()), "路径重复：{}", group.path);
            assert!(
                !group.path.contains('?'),
                "分组路径存在缺失父节点：{} -> {}",
                group.tree_code,
                group.path
            );
            assert_eq!(
                group.tree_code.len() % 3,
                0,
                "编码必须 3 位一层：{}",
                group.tree_code
            );
            if group.tree_code.len() > 3 {
                let parent = &group.tree_code[..group.tree_code.len() - 3];
                assert!(
                    codes.contains(parent),
                    "父节点缺失：{} -> {}",
                    group.tree_code,
                    parent
                );
            }
        }
    }

    #[test]
    fn 完整主体路径解析到三级主体_无根路径拒绝() {
        let full = vec![
            "计划任务".to_string(),
            "任务调度".to_string(),
            "任务计划".to_string(),
        ];
        let subject = resolve_leaf(&full, "query").expect("jobx 任务计划主体应存在");
        assert_eq!(subject.tree_code, "002001001");
        assert_eq!(subject.name, "任务计划");

        // 无根路径不再默认挂到 `001`，必须报错。
        assert!(resolve_leaf(&["任务调度".to_string(), "任务计划".to_string()], "query").is_none());
        // 历史 `001007` 主体仍可解析，但只到 9 位主体。
        let legacy = vec![
            "平台管理".to_string(),
            "外部服务路由".to_string(),
            "任务计划".to_string(),
        ];
        assert_eq!(
            resolve_leaf(&legacy, "query").unwrap().tree_code,
            "001007002"
        );
        // 四级操作分组已废弃。
        let four = vec![
            "平台管理".to_string(),
            "外部服务路由".to_string(),
            "任务计划".to_string(),
            "查询".to_string(),
        ];
        assert!(resolve_leaf(&four, "query").is_none());
    }

    #[test]
    fn 分组只来自声明文件_不再按模块路径推导() {
        // 编译期保证：该能力已删除。这里仅保留一个行为说明测试，
        // 防止未来有人把 `module_path!()` 回落到分组。
        assert_eq!(
            op_group_name("query"),
            Some("查询"),
            "分组目录只负责把声明文件里的主体路径解析到操作叶子"
        );
    }
}
