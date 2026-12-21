//! # perm-sync：权限数据文件 → 数据库 → 网关快照
//!
//! 读取各服务仓库 `data/` 目录里的 JSONL 文件，校验后与库比对，输出五类差异
//! （新增 / 修改 / 删除 / 冲突 / 代码有但数据未声明），确认后幂等写库并刷新快照。
//!
//! 本命令是权限数据**唯一的程序化写入方**：全部使用 raw SQL，不依赖
//! `adm_route_registry_svc` 的内部实现，也不读写该模块正在演进的列。
//!
//! ```bash
//! cargo run -p adm-svr --bin perm-sync -- \
//!   --config adm-svr/adm-svr.toml \
//!   --data-dir data --data-dir ../jobx/data
//! ```
//!
//! `--apply` 必须同时给 `--yes`；存在 `冲突` 或 `代码有但数据未声明` 时拒绝写入。

use anyhow::{Context, Result, anyhow, bail};
use clap::Parser;
use config::File;
use sea_orm::{
    ConnectionTrait, DatabaseBackend, DatabaseTransaction, QueryResult, Statement,
    TransactionTrait, Value,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use adm_svr::config::{AppConfig, setup_app_config};

// ---------------------------------------------------------------------------
// CLI
// ---------------------------------------------------------------------------

#[derive(Parser, Debug)]
#[command(about = "读 data/ → 校验 → dry-run → 幂等写库并刷新权限快照")]
struct Args {
    /// adm-svr 配置文件（含 [db] / [redis] / [auth]）；--check-only 时可省略
    #[arg(long, required_unless_present = "check_only")]
    config: Option<String>,
    /// 数据目录；可重复，每个目录一份 meta.jsonl
    #[arg(long = "data-dir", required = true)]
    data_dirs: Vec<String>,
    /// 实际写库（默认只 dry-run）
    #[arg(long)]
    apply: bool,
    /// 写库确认；`--apply` 时必须显式给出
    #[arg(long)]
    yes: bool,
    /// 跳过 Redis 快照写入（演练用）
    #[arg(long)]
    skip_snapshot: bool,
    /// 不写库，只重算并发布 Redis 快照（运维修复用：库改过、要重新下发时）
    ///
    /// 默认只有 `--apply` 才会写 Redis：dry-run 不落任何变更，否则网关会被一份
    /// 「没有对应库改动」的新版本号触发重载，版本号涨了而内容其实是旧的。
    #[arg(long)]
    republish_snapshot: bool,
    /// 把重算后的快照写到文件，便于迁移前后比对
    #[arg(long)]
    snapshot_out: Option<String>,
    /// 额外代码路由清单：`svc:path`，path 可以是 yaml 声明文件或 `METHOD /path` 文本
    #[arg(long = "code-routes")]
    code_routes: Vec<String>,
    /// 只做数据与代码路由静态校验，不读取配置、不连接数据库/Redis
    #[arg(long)]
    check_only: bool,
    /// 只处理指定应用；跳过针对其它应用的全局组/权限停用，供受控增量发布使用
    #[arg(long, conflicts_with = "check_only")]
    only_app: Option<String>,
    /// 以 JSON 输出差异
    #[arg(long)]
    json: bool,
}

// ---------------------------------------------------------------------------
// 数据文件
// ---------------------------------------------------------------------------

fn d_true() -> bool {
    true
}
fn d_link_type() -> i16 {
    1
}
fn d_sort() -> i32 {
    100
}
/// 应用类型默认值：1 独立应用。聚合应用（2）必须在数据文件里显式声明。
fn d_kind() -> i16 {
    1
}
fn d_source() -> String {
    "auto".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct MetaRow {
    svc: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct AppRow {
    c: String,
    n: String,
    #[serde(default = "d_link_type")]
    ct: i16,
    #[serde(default)]
    hu: Option<String>,
    #[serde(default)]
    ic: Option<String>,
    #[serde(default = "d_sort")]
    so: i32,
    #[serde(default = "d_true")]
    en: bool,
    /// 应用类型：1 独立应用（默认）/ 2 聚合应用。聚合应用的菜单由引用行拼成。
    #[serde(default = "d_kind")]
    k: i16,
    /// 本应用权限分组树的根（3 位一级分组）。仅数据文件使用，不写库。
    g: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupRow {
    t: String,
    n: String,
    #[serde(default)]
    rm: Option<String>,
    #[serde(default = "d_true")]
    en: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct PermRow {
    s: String,
    o: String,
    n: String,
    #[serde(default = "d_true")]
    en: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteRow {
    m: String,
    p: String,
    a: String,
    #[serde(default)]
    g: Option<String>,
    #[serde(default)]
    o: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct WhitelistRow {
    m: String,
    p: String,
    r: String,
    #[serde(default = "d_source")]
    s: String,
    #[serde(default = "d_true")]
    en: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct MenuRow {
    a: String,
    t: String,
    c: String,
    n: String,
    p: String,
    #[serde(default)]
    cp: Option<String>,
    #[serde(default = "d_link_type")]
    lt: i16,
    #[serde(default)]
    ic: Option<String>,
    #[serde(default = "d_true")]
    v: bool,
    #[serde(default)]
    k: bool,
    #[serde(default = "d_true")]
    en: bool,
    #[serde(default)]
    rm: Option<String>,
    /// 引用来源：`来源应用编码/来源菜单编码`。非空即引用行，
    /// `p` / `cp` / `lt` / `ic` / `k` 由目标行补齐（写了也以目标为准）。
    #[serde(default)]
    r: Option<String>,
}

/// 承载壳导出的页面清单（`page-components.json`）。
///
/// 前端构建期把 `PAGE_COMPONENTS` 的键 dump 成这个文件，`perm-sync` 读它校验
/// 「内链行的 component 必须在该壳里登记过」。缺文件就不校验（老数据目录无感），
/// 有文件但 `app` 对不上则直接报错——静默跳过等于把死链放回人工守。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct PageComponents {
    /// 这份清单描述哪个应用（`adm_app.code`）
    app: String,
    /// 壳里真正登记过的页面组件键（`PAGE_COMPONENTS`）
    components: Vec<String>,
}

#[derive(Debug, Default)]
struct Dataset {
    svc: String,
    apps: Vec<AppRow>,
    groups: Vec<GroupRow>,
    perms: Vec<PermRow>,
    routes: Vec<RouteRow>,
    whitelist: Vec<WhitelistRow>,
    menus: Vec<MenuRow>,
    /// 承载壳的页面清单；没有该文件时为 `None`
    components: Option<PageComponents>,
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Vec<T>> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: T = serde_json::from_str(line)
            .with_context(|| format!("{} 第 {} 行不是合法 JSON", path.display(), index + 1))?;
        out.push(value);
    }
    Ok(out)
}

/// 读 `page-components.json`：不存在算「没声明」，存在但读不动 / 格式不对就报错。
fn read_page_components(path: &Path) -> Result<Option<PageComponents>> {
    if !path.exists() {
        return Ok(None);
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("读取 {} 失败", path.display()))?;
    let parsed: PageComponents = serde_json::from_str(&text)
        .with_context(|| format!("{} 不是合法的页面清单 JSON", path.display()))?;
    if parsed.app.trim().is_empty() {
        bail!(
            "{} 缺 `app`（要写明这份清单属于哪个应用的壳）",
            path.display()
        );
    }
    Ok(Some(parsed))
}

fn load_dirs(dirs: &[String]) -> Result<Vec<Dataset>> {
    if dirs.is_empty() {
        bail!("至少需要一个 --data-dir");
    }
    let mut out = Vec::with_capacity(dirs.len());
    for dir in dirs {
        let root = PathBuf::from(dir);
        let meta: Vec<MetaRow> = read_jsonl(&root.join("meta.jsonl"))?;
        let Some(meta) = meta.into_iter().next() else {
            bail!("{} 缺少 meta.jsonl（只允许一行 {{svc}}）", root.display());
        };
        let mut dataset = Dataset {
            svc: meta.svc,
            apps: read_jsonl(&root.join("app.jsonl"))?,
            groups: read_jsonl(&root.join("group.jsonl"))?,
            perms: read_jsonl(&root.join("perm.jsonl"))?,
            routes: read_jsonl(&root.join("route.jsonl"))?,
            whitelist: read_jsonl(&root.join("whitelist.jsonl"))?,
            menus: read_jsonl(&root.join("menu.jsonl"))?,
            components: read_page_components(&root.join("page-components.json"))?,
        };
        dataset
            .routes
            .sort_by(|a, b| (a.m.as_str(), a.p.as_str()).cmp(&(b.m.as_str(), b.p.as_str())));
        dataset
            .whitelist
            .sort_by(|a, b| (a.m.as_str(), a.p.as_str()).cmp(&(b.m.as_str(), b.p.as_str())));
        out.push(dataset);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// 路径 / 操作类型
// ---------------------------------------------------------------------------

fn route_shape(template: &str) -> String {
    template
        .split('/')
        .map(|segment| {
            if segment.starts_with('{') && segment.ends_with('}') {
                if segment.starts_with("{*") { "*" } else { "{}" }
            } else if segment == "*" {
                "*"
            } else {
                segment
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn op_type_for(method: &str, path: &str) -> &'static str {
    // 路径段优先于方法：`DELETE /x/sync/{id}` 是「同步删除」，不是普通删除
    if path.split('/').any(|segment| segment == "sync") {
        return "sync";
    }
    if path.ends_with("/reorder") {
        return "modify";
    }
    if path.ends_with("/reset-password") {
        return "reset_password";
    }
    if path.ends_with("/unlock") {
        return "unlock";
    }
    if path.ends_with("/session-ttl") {
        return "session_ttl";
    }
    match method {
        "DELETE" => "del",
        "PUT" => "modify",
        "POST" => "add",
        _ => "query",
    }
}

const OP_TYPES: [&str; 11] = [
    "add",
    "modify",
    "del",
    "query",
    "sync",
    "reorder",
    "import",
    "export",
    "reset_password",
    "unlock",
    "session_ttl",
];

const POLICIES: [&str; 5] = ["public", "authn", "authz", "deny", "api"];

const REASON_CODES: [&str; 6] = [
    "enum-options",
    "app-directory",
    "dashboard-read",
    "log-read",
    "health",
    "login",
];

fn group_name_map(datasets: &[Dataset]) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for dataset in datasets {
        for group in &dataset.groups {
            map.insert(group.t.clone(), group.n.clone());
        }
    }
    map
}

// ---------------------------------------------------------------------------
// 校验
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Change {
    key: String,
    fields: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Diff {
    created: Vec<String>,
    modified: Vec<Change>,
    deleted: Vec<String>,
    conflicts: Vec<String>,
    code_only: Vec<String>,
    notes: Vec<String>,
}

impl Diff {
    fn is_blocked(&self) -> bool {
        !self.conflicts.is_empty() || !self.code_only.is_empty()
    }
}

fn validate(datasets: &[Dataset]) -> Vec<String> {
    let mut errors = Vec::new();
    let mut group_codes: HashSet<String> = HashSet::new();
    let mut group_names: HashMap<String, String> = HashMap::new(); // tree_code -> name
    let mut group_named: HashMap<String, String> = HashMap::new(); // name -> tree_code

    for dataset in datasets {
        for group in &dataset.groups {
            if group.t.len() % 3 != 0 || group.t.len() > 9 || group.t.is_empty() {
                errors.push(format!("分组编码层级非法（只能 3/6/9 位）：{}", group.t));
                continue;
            }
            if !group.t.chars().all(|c| c.is_ascii_digit()) {
                errors.push(format!("分组编码必须全为数字：{}", group.t));
            }
            if !group_codes.insert(group.t.clone()) {
                errors.push(format!("分组编码重复：{}", group.t));
            }
            if let Some(previous) = group_named.insert(group.n.clone(), group.t.clone()) {
                if previous != group.t {
                    errors.push(format!(
                        "分组名重复：{}（{} / {}）",
                        group.n, previous, group.t
                    ));
                }
            }
            group_names.insert(group.t.clone(), group.n.clone());
            if group.t.len() > 3 {
                let parent = &group.t[..group.t.len() - 3];
                if !group_codes.contains(parent) {
                    // 父级可能在后续数据集里，最后再统一检查
                    let _ = parent;
                }
            }
        }
    }
    for dataset in datasets {
        for group in &dataset.groups {
            if group.t.len() > 3 {
                let parent = &group.t[..group.t.len() - 3];
                if !group_codes.contains(parent) {
                    errors.push(format!("分组父级不存在：{} → {}", group.t, parent));
                }
            }
        }
    }

    // 第三层分组名即权限点主体
    let mut subjects: HashSet<String> = HashSet::new();
    for dataset in datasets {
        for group in &dataset.groups {
            if group.t.len() == 9 {
                subjects.insert(group.n.clone());
            }
        }
    }

    let mut perm_keys: HashSet<(String, String)> = HashSet::new();
    for dataset in datasets {
        for perm in &dataset.perms {
            if !subjects.contains(&perm.s) {
                errors.push(format!(
                    "权限点主体不是第三层分组名：{}（{}）",
                    perm.s, perm.o
                ));
            }
            if !OP_TYPES.contains(&perm.o.as_str()) {
                errors.push(format!("权限点操作类型非法：{}/{}", perm.s, perm.o));
            }
            if perm.n.is_empty() || perm.n.chars().count() > 50 {
                errors.push(format!("权限名长度必须 1..=50：{}/{}", perm.s, perm.o));
            }
            if perm.n == format!("{}-{}", perm.s, perm.o) {
                errors.push(format!("权限名不可读（不要 主体-操作）：{}", perm.n));
            }
            if !perm_keys.insert((perm.s.clone(), perm.o.clone())) {
                errors.push(format!("权限点重复：(s,o) = ({},{})", perm.s, perm.o));
            }
        }
    }

    // 一应用一棵树：应用通过 `g` 绑定 3 位一级分组，根分组全局唯一且必须被应用引用。
    let mut app_codes: HashSet<String> = HashSet::new();
    let mut app_roots: HashSet<String> = HashSet::new();
    for dataset in datasets {
        for app in &dataset.apps {
            if !app_codes.insert(app.c.clone()) {
                errors.push(format!("应用编码重复：{}", app.c));
            }
            if app.g.len() != 3 || !app.g.chars().all(|c| c.is_ascii_digit()) {
                errors.push(format!("应用根分组必须是 3 位数字：{} → {}", app.c, app.g));
                continue;
            }
            if !group_codes.contains(&app.g) {
                errors.push(format!("应用根分组不存在：{} → {}", app.c, app.g));
            }
            if !app_roots.insert(app.g.clone()) {
                errors.push(format!("多个应用引用了同一个根分组：{}", app.g));
            }
        }
    }
    for dataset in datasets {
        for group in &dataset.groups {
            if group.t.len() == 3 && !app_roots.contains(&group.t) {
                errors.push(format!("一级分组没有绑定应用：{} {}", group.t, group.n));
            }
        }
    }
    // 应用编码 → (kind, client_type)：引用行要校验「门户是聚合应用、两端类型一致」
    let mut app_meta: HashMap<String, (i16, i16)> = HashMap::new();
    for dataset in datasets {
        for app in &dataset.apps {
            if !matches!(app.k, 1 | 2) {
                errors.push(format!(
                    "应用类型非法（只能 1 独立 / 2 聚合）：{} → {}",
                    app.c, app.k
                ));
            }
            app_meta.insert(app.c.clone(), (app.k, app.ct));
        }
    }

    // 承载壳的页面清单：应用编码 → 组件键集合。一个应用只能有一份（两份就是两份事实）。
    let mut component_sets: HashMap<String, HashSet<String>> = HashMap::new();
    for dataset in datasets {
        let Some(manifest) = &dataset.components else {
            continue;
        };
        let app_code = manifest.app.trim().to_string();
        if !app_codes.contains(&app_code) {
            errors.push(format!(
                "page-components.json 指向的应用没在数据文件里声明：{}",
                app_code
            ));
        }
        if component_sets.contains_key(&app_code) {
            errors.push(format!("同一应用声明了两份页面清单：{}", app_code));
        }
        component_sets.insert(
            app_code,
            manifest
                .components
                .iter()
                .map(|item| item.trim().to_string())
                .filter(|item| !item.is_empty())
                .collect(),
        );
    }

    let mut menu_keys: HashSet<(String, String)> = HashSet::new();
    let mut menu_names: HashSet<(String, String)> = HashSet::new();
    let mut menu_codes: HashSet<(String, String)> = HashSet::new();
    for dataset in datasets {
        for menu in &dataset.menus {
            if !app_codes.contains(&menu.a) {
                errors.push(format!("菜单所属应用未声明：{}", menu.a));
            }
            if menu.t.len() % 3 != 0 || menu.t.is_empty() {
                errors.push(format!("菜单编码层级非法：{}/{}", menu.a, menu.t));
            }
            if !menu_keys.insert((menu.a.clone(), menu.t.clone())) {
                errors.push(format!("菜单编码重复：{}/{}", menu.a, menu.t));
            }
            if !menu_names.insert((menu.a.clone(), menu.n.clone())) {
                errors.push(format!("菜单名重复：{}/{}", menu.a, menu.n));
            }
            if !menu_codes.insert((menu.a.clone(), menu.c.clone())) {
                errors.push(format!("菜单 code 重复：{}/{}", menu.a, menu.c));
            }
            if menu.t.len() > 3 {
                let parent = &menu.t[..menu.t.len() - 3];
                if !menu_keys.contains(&(menu.a.clone(), parent.to_string())) {
                    // 父级可能在后续行；下面统一再查
                }
            }
            // 内链行的组件必须在该应用承载壳的清单里。引用行不查：它的 component 是
            // 来源菜单的快照，正确性由来源应用那一份清单负责（写错了由 /ref/check 报 drift）。
            let is_ref = menu
                .r
                .as_deref()
                .map(str::trim)
                .is_some_and(|r| !r.is_empty());
            if !is_ref && menu.lt == 1 {
                if let (Some(set), Some(component)) = (
                    component_sets.get(&menu.a),
                    menu.cp
                        .as_deref()
                        .map(str::trim)
                        .filter(|cp| !cp.is_empty()),
                ) {
                    if !set.contains(component) {
                        errors.push(format!(
                            "页面组件不在承载壳的清单里（{} 的 registry 没有 `{}`）：{}/{}",
                            menu.a, component, menu.a, menu.t
                        ));
                    }
                }
            }
            if let Some(raw) = menu.r.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
                match raw.split_once('/') {
                    Some((src_app, src_code)) => {
                        if app_meta.get(&menu.a).map(|meta| meta.0) != Some(2) {
                            errors.push(format!(
                                "菜单有引用字段，但应用不是聚合应用（kind=2）：{}/{}",
                                menu.a, menu.t
                            ));
                        }
                        if src_app == menu.a.as_str() && src_code == menu.c.as_str() {
                            errors.push(format!("菜单不能引用自己：{}/{}", menu.a, menu.t));
                        }
                        match (app_meta.get(&menu.a), app_meta.get(src_app)) {
                            (Some((_, portal_ct)), Some((_, source_ct)))
                                if portal_ct != source_ct =>
                            {
                                errors.push(format!(
                                    "引用两端端类型不同（{} ≠ {}）：{}/{} → {}",
                                    portal_ct, source_ct, menu.a, menu.t, raw
                                ));
                            }
                            _ => {}
                        }
                    }
                    None => errors.push(format!(
                        "菜单引用格式非法（应为 appCode/menuCode）：{}/{} → {}",
                        menu.a, menu.t, raw
                    )),
                }
            }
        }
    }
    let mut menu_all: HashSet<(String, String)> = HashSet::new();
    for dataset in datasets {
        for menu in &dataset.menus {
            menu_all.insert((menu.a.clone(), menu.t.clone()));
        }
    }
    for dataset in datasets {
        for menu in &dataset.menus {
            if menu.t.len() > 3 {
                let parent = &menu.t[..menu.t.len() - 3];
                if !menu_all.contains(&(menu.a.clone(), parent.to_string())) {
                    errors.push(format!(
                        "菜单父级不存在：{}/{} → {}",
                        menu.a, menu.t, parent
                    ));
                }
            }
        }
    }
    // 引用目标必须是声明过、且自身不是引用行的菜单（深度 = 1，不链式引用）
    let mut codes_by_app: HashMap<(String, String), bool> = HashMap::new();
    for dataset in datasets {
        for menu in &dataset.menus {
            codes_by_app.insert((menu.a.clone(), menu.c.clone()), menu.r.is_some());
        }
    }
    for dataset in datasets {
        for menu in &dataset.menus {
            let Some(raw) = menu.r.as_deref().map(str::trim).filter(|r| !r.is_empty()) else {
                continue;
            };
            let Some((src_app, src_code)) = raw.split_once('/') else {
                continue; // 格式错误上面已报
            };
            // 来源必须是独立应用：聚合应用的菜单自己就是拼出来的入口，再被引用就是
            // 把别人的拼装结果当成页面（深度恒为 1，链式语义在这里就被挡掉）。
            if let Some((kind, _)) = app_meta.get(src_app)
                && *kind != 1
            {
                errors.push(format!(
                    "菜单引用的来源应用不是独立应用：{}/{} → {raw}（kind={kind}）",
                    menu.a, menu.t
                ));
                continue;
            }
            match codes_by_app.get(&(src_app.to_string(), src_code.to_string())) {
                None => errors.push(format!(
                    "菜单引用的目标未声明：{}/{} → {}",
                    menu.a, menu.t, raw
                )),
                Some(true) => errors.push(format!(
                    "菜单引用的目标本身是引用行（只允许一层）：{}/{} → {}",
                    menu.a, menu.t, raw
                )),
                Some(false) => {}
            }
        }
    }

    // 路由
    let mut route_keys: HashSet<(String, String, String)> = HashSet::new();
    let mut deny_urls: HashSet<(String, String)> = HashSet::new();
    for dataset in datasets {
        for route in &dataset.routes {
            let method = route.m.to_ascii_uppercase();
            if !method.chars().all(|c| c.is_ascii_alphabetic()) || method.is_empty() {
                errors.push(format!("非法 HTTP 方法：{}", route.m));
            }
            if !route.p.starts_with('/') || route.p.chars().count() > 200 {
                errors.push(format!(
                    "路由路径必须以 / 开头且不超过 200 字符：{}",
                    route.p
                ));
            }
            if !POLICIES.contains(&route.a.as_str()) {
                errors.push(format!("访问策略非法：{} {} {}", method, route.p, route.a));
            }
            let shape = route_shape(&route.p);
            if !route_keys.insert((dataset.svc.clone(), method.clone(), shape.clone())) {
                errors.push(format!(
                    "路由形状重复：{} {} {}",
                    dataset.svc, method, shape
                ));
            }
            if route.a == "deny" || route.a == "api" {
                deny_urls.insert((method.clone(), route.p.clone()));
            }
            if route.a == "authz" {
                let Some(g) = route.g.as_deref() else {
                    errors.push(format!("authz 路由缺少分组：{} {}", method, route.p));
                    continue;
                };
                if g.len() != 9 {
                    errors.push(format!(
                        "authz 路由分组必须是第三层：{} {} → {}",
                        method, route.p, g
                    ));
                    continue;
                }
                let Some(subject) = group_names.get(g) else {
                    errors.push(format!(
                        "authz 路由分组不存在：{} {} → {}",
                        method, route.p, g
                    ));
                    continue;
                };
                let op = route
                    .o
                    .as_deref()
                    .unwrap_or_else(|| op_type_for(&method, &route.p));
                if !perm_keys.contains(&(subject.clone(), op.to_string())) {
                    errors.push(format!(
                        "权限点未声明：{} {} 需要 ({},{})",
                        method, route.p, subject, op
                    ));
                }
            } else if route.g.is_some() {
                errors.push(format!("非 authz 路由不应声明分组：{} {}", method, route.p));
            }
        }
    }

    // 白名单
    let mut wl_keys: HashSet<(String, String, String)> = HashSet::new();
    for dataset in datasets {
        for row in &dataset.whitelist {
            let method = row.m.to_ascii_uppercase();
            if row.p.contains('{') || row.p.contains('*') || !row.p.starts_with('/') {
                errors.push(format!("白名单必须是精确 URL：{} {}", method, row.p));
            }
            if !REASON_CODES.contains(&row.r.as_str()) {
                errors.push(format!(
                    "白名单理由码非法：{} {} → {}（只允许 {:?}）",
                    method, row.p, row.r, REASON_CODES
                ));
            }
            if row.s != "auto" && row.s != "manual" {
                errors.push(format!(
                    "白名单来源只能是 auto / manual：{} {}",
                    method, row.p
                ));
            }
            if !wl_keys.insert((dataset.svc.clone(), method.clone(), row.p.clone())) {
                errors.push(format!("白名单重复：{} {} {}", dataset.svc, method, row.p));
            }
            if deny_urls.contains(&(method.clone(), row.p.clone())) {
                errors.push(format!("白名单与 deny/api 路由冲突：{} {}", method, row.p));
            }
        }
    }

    errors
}

// ---------------------------------------------------------------------------
// 代码路由
// ---------------------------------------------------------------------------

fn load_code_route_file(path: &str) -> Result<Vec<(String, String)>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("读取代码路由清单 {path} 失败"))?;
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".yaml") || lower.ends_with(".yml") {
        let (file, _) = robotech::web::route_policy::parse_and_validate(&text, &[])
            .map_err(|error| anyhow!("解析 {path} 失败: {error}"))?;
        return Ok(file
            .routes
            .into_iter()
            .map(|route| (route.method.to_ascii_uppercase(), route.path))
            .collect());
    }
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('{') {
            let route: RouteRow = serde_json::from_str(line)
                .with_context(|| format!("{path} 里的 JSONL 行无法解析：{line}"))?;
            out.push((route.m.to_ascii_uppercase(), route.p));
            continue;
        }
        let mut parts = line.split_whitespace();
        let method = parts
            .next()
            .ok_or_else(|| anyhow!("{path} 行格式应为 `METHOD /path`：{line}"))?;
        let route_path = parts
            .next()
            .ok_or_else(|| anyhow!("{path} 行格式应为 `METHOD /path`：{line}"))?;
        out.push((method.to_ascii_uppercase(), route_path.to_string()));
    }
    Ok(out)
}

fn code_routes(
    datasets: &[Dataset],
    extra: &[String],
) -> Result<HashMap<String, Vec<(String, String)>>> {
    let mut map: HashMap<String, Vec<(String, String)>> = HashMap::new();
    for item in extra {
        let Some((svc, path)) = item.split_once(':') else {
            bail!("--code-routes 必须是 svc:path：{item}");
        };
        map.entry(svc.trim().to_string())
            .or_default()
            .extend(load_code_route_file(path.trim())?);
    }
    // adm-svr 的代码清单由本进程直接收集，不需要外部文件。
    // 口径必须与 `contract_gate` 一致：业务路由（宏 + `declare_route`）+ 框架路由
    // （`/{svc}/openapi.json`）+ 契约面 UI 两条（`/{svc}/swagger-ui` 与其通配），
    // 否则会把自己上报的框架路由误判成「数据声明了代码里不存在的路由」。
    //
    // UI 两条**不读部署配置**：声明是平台口径，挂不挂 UI 是部署选择（`openapi-ui`
    // 在 KV 里，本进程读不到，读到缺省 `local` 就会把两条声明判成冲突——这正是
    // 早前按配置声明导致 2 条假冲突的原因）。口径与 `check_route_declarations` 相同。
    let has_adm = datasets.iter().any(|dataset| dataset.svc == "adm-svr");
    if has_adm {
        let mut specs: Vec<(String, String)> = robotech::web::collect_route_specs()
            .into_iter()
            .map(|spec| (spec.method.to_ascii_uppercase(), spec.template.to_string()))
            .collect();
        specs.extend(
            robotech::web::gateway_route_specs("adm")
                .into_iter()
                .map(|(method, template)| (method.to_ascii_uppercase(), template)),
        );
        specs.extend(
            robotech::web::swagger_ui_specs("adm")
                .into_iter()
                .map(|(method, template)| (method.to_ascii_uppercase(), template)),
        );
        map.insert("adm-svr".to_string(), specs);
    }
    Ok(map)
}

fn diff_code_routes(
    datasets: &[Dataset],
    code: &HashMap<String, Vec<(String, String)>>,
    diff: &mut Diff,
) {
    for dataset in datasets {
        let Some(routes) = code.get(&dataset.svc) else {
            if dataset.svc != "adm-svr" {
                diff.notes.push(format!(
                    "{} 未提供代码路由清单，跳过「代码有但数据未声明」检查",
                    dataset.svc
                ));
            }
            continue;
        };
        let declared: HashSet<(String, String)> = dataset
            .routes
            .iter()
            .map(|route| (route.m.to_ascii_uppercase(), route_shape(&route.p)))
            .collect();
        let code_set: HashSet<(String, String)> = routes
            .iter()
            .map(|(method, path)| (method.clone(), route_shape(path)))
            .collect();
        for (method, shape) in &code_set {
            if !declared.contains(&(method.clone(), shape.clone())) {
                diff.code_only
                    .push(format!("{} {} {}", dataset.svc, method, shape));
            }
        }
        for (method, shape) in &declared {
            if !code_set.contains(&(method.clone(), shape.clone())) {
                diff.conflicts.push(format!(
                    "{} 数据声明了代码里不存在的路由：{} {}",
                    dataset.svc, method, shape
                ));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// 数据库读取
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct DbGroup {
    id: i64,
    tree_code: String,
    name: String,
    remark: Option<String>,
    enabled: bool,
}

#[derive(Debug, Clone)]
struct DbPerm {
    id: i64,
    group_id: i64,
    subject: String,
    op_type_code: String,
    name: String,
    enabled: bool,
}

#[derive(Debug, Clone)]
struct DbApp {
    id: i64,
    code: String,
    name: String,
    client_type: i16,
    home_url: Option<String>,
    icon: Option<String>,
    sort_order: i32,
    enabled: bool,
    /// 1 独立应用 / 2 聚合应用
    kind: i16,
}

#[derive(Debug, Clone)]
struct DbMenu {
    id: i64,
    app_id: i64,
    tree_code: String,
    code: String,
    name: String,
    path: String,
    component: Option<String>,
    link_type: i16,
    icon: Option<String>,
    keep_alive: bool,
    visible: bool,
    remark: Option<String>,
    enabled: bool,
    /// 引用来源菜单 ID：非空即引用行
    ref_menu_id: Option<i64>,
}

#[derive(Debug, Clone)]
struct DbRoute {
    id: i64,
    svc_code: String,
    method: String,
    route_shape: String,
    path_template: String,
    perm_id: Option<i64>,
    state: String,
    access_policy: String,
}

#[derive(Debug, Clone)]
struct DbUrn {
    id: i64,
    perm_id: i64,
    urn: String,
    enabled: bool,
    manual_disabled: bool,
}

#[derive(Debug, Clone)]
struct DbWl {
    id: i64,
    svc_code: String,
    method: String,
    url: String,
    reason: String,
    source: String,
    enabled: bool,
    manual_disabled: bool,
}

#[derive(Default)]
struct DbState {
    groups: HashMap<String, DbGroup>,
    perms: HashMap<(String, String), DbPerm>,
    apps: HashMap<String, DbApp>,
    menus: HashMap<(i64, String), DbMenu>,
    routes: HashMap<(String, String, String), DbRoute>,
    urns: HashMap<String, DbUrn>,
    whitelist: HashMap<(String, String, String), DbWl>,
}

async fn query(tx: &DatabaseTransaction, sql: &str) -> Result<Vec<QueryResult>> {
    tx.query_all_raw(Statement::from_string(
        DatabaseBackend::Postgres,
        sql.to_string(),
    ))
    .await
    .map_err(|error| anyhow!("SQL 查询失败：{error}\n{sql}"))
}

async fn exec(tx: &DatabaseTransaction, sql: &str, values: Vec<Value>) -> Result<()> {
    tx.execute_raw(Statement::from_sql_and_values(
        DatabaseBackend::Postgres,
        sql,
        values,
    ))
    .await
    .map_err(|error| anyhow!("SQL 执行失败：{error}\n{sql}"))?;
    Ok(())
}

async fn exec_returning_id(tx: &DatabaseTransaction, sql: &str, values: Vec<Value>) -> Result<i64> {
    let row = tx
        .query_one_raw(Statement::from_sql_and_values(
            DatabaseBackend::Postgres,
            sql,
            values,
        ))
        .await
        .map_err(|error| anyhow!("SQL 执行失败：{error}\n{sql}"))?
        .ok_or_else(|| anyhow!("插入未返回 id：{sql}"))?;
    row.try_get("", "id")
        .map_err(|error| anyhow!("读取返回 id 失败：{error}"))
}

async fn load_state(tx: &DatabaseTransaction) -> Result<DbState> {
    let mut state = DbState::default();

    for row in query(
        tx,
        "select id, tree_code, name, remark, enabled from adm_perm_group",
    )
    .await?
    {
        let group = DbGroup {
            id: row.try_get("", "id")?,
            tree_code: row.try_get("", "tree_code")?,
            name: row.try_get("", "name")?,
            remark: row.try_get("", "remark")?,
            enabled: row.try_get("", "enabled")?,
        };
        state.groups.insert(group.tree_code.clone(), group);
    }
    for row in query(
        tx,
        "select id, group_id, subject, op_type_code, name, enabled from adm_perm",
    )
    .await?
    {
        let perm = DbPerm {
            id: row.try_get("", "id")?,
            group_id: row.try_get("", "group_id")?,
            subject: row.try_get("", "subject")?,
            op_type_code: row.try_get("", "op_type_code")?,
            name: row.try_get("", "name")?,
            enabled: row.try_get("", "enabled")?,
        };
        state
            .perms
            .insert((perm.subject.clone(), perm.op_type_code.clone()), perm);
    }
    for row in query(
        tx,
        "select id, code, name, client_type, home_url, icon, sort_order, enabled, kind from adm_app",
    )
    .await?
    {
        let app = DbApp {
            id: row.try_get("", "id")?,
            code: row.try_get("", "code")?,
            name: row.try_get("", "name")?,
            client_type: row.try_get("", "client_type")?,
            home_url: row.try_get("", "home_url")?,
            icon: row.try_get("", "icon")?,
            sort_order: row.try_get("", "sort_order")?,
            enabled: row.try_get("", "enabled")?,
            kind: row.try_get("", "kind")?,
        };
        state.apps.insert(app.code.clone(), app);
    }
    for row in query(
        tx,
        "select id, app_id, tree_code, code, name, path, component, link_type, icon, \
         keep_alive, visible, remark, enabled, ref_menu_id from adm_menu",
    )
    .await?
    {
        let menu = DbMenu {
            id: row.try_get("", "id")?,
            app_id: row.try_get("", "app_id")?,
            tree_code: row.try_get("", "tree_code")?,
            code: row.try_get("", "code")?,
            name: row.try_get("", "name")?,
            path: row.try_get("", "path")?,
            component: row.try_get("", "component")?,
            link_type: row.try_get("", "link_type")?,
            icon: row.try_get("", "icon")?,
            keep_alive: row.try_get("", "keep_alive")?,
            visible: row.try_get("", "visible")?,
            remark: row.try_get("", "remark")?,
            enabled: row.try_get("", "enabled")?,
            ref_menu_id: row.try_get("", "ref_menu_id")?,
        };
        state
            .menus
            .insert((menu.app_id, menu.tree_code.clone()), menu);
    }
    for row in query(
        tx,
        "select id, svc_code, method, route_shape, path_template, perm_id, state, access_policy \
         from adm_route_registry",
    )
    .await?
    {
        let route = DbRoute {
            id: row.try_get("", "id")?,
            svc_code: row.try_get("", "svc_code")?,
            method: row.try_get("", "method")?,
            route_shape: row.try_get("", "route_shape")?,
            path_template: row.try_get("", "path_template")?,
            perm_id: row.try_get("", "perm_id")?,
            state: row.try_get("", "state")?,
            access_policy: row.try_get("", "access_policy")?,
        };
        state.routes.insert(
            (
                route.svc_code.clone(),
                route.method.clone(),
                route.route_shape.clone(),
            ),
            route,
        );
    }
    for row in query(
        tx,
        "select id, perm_id, urn, enabled, manual_disabled from adm_perm_urn",
    )
    .await?
    {
        let urn = DbUrn {
            id: row.try_get("", "id")?,
            perm_id: row.try_get("", "perm_id")?,
            urn: row.try_get("", "urn")?,
            enabled: row.try_get("", "enabled")?,
            manual_disabled: row.try_get("", "manual_disabled")?,
        };
        state.urns.insert(urn.urn.clone(), urn);
    }
    for row in query(
        tx,
        "select id, svc_code, method, url, reason, source, enabled, manual_disabled \
         from adm_authn_whitelist",
    )
    .await?
    {
        let wl = DbWl {
            id: row.try_get("", "id")?,
            svc_code: row.try_get("", "svc_code")?,
            method: row.try_get("", "method")?,
            url: row.try_get("", "url")?,
            reason: row.try_get("", "reason")?,
            source: row.try_get("", "source")?,
            enabled: row.try_get("", "enabled")?,
            manual_disabled: row.try_get("", "manual_disabled")?,
        };
        state
            .whitelist
            .insert((wl.svc_code.clone(), wl.method.clone(), wl.url.clone()), wl);
    }
    Ok(state)
}

// ---------------------------------------------------------------------------
// 应用差异
// ---------------------------------------------------------------------------

fn next_id() -> Result<i64> {
    idworker::next_id()
        .map(|id| id as i64)
        .map_err(|error| anyhow!("生成 ID 失败：{error}"))
}

fn push_change(diff: &mut Diff, entity: &str, key: impl std::fmt::Display, fields: Vec<&str>) {
    if !fields.is_empty() {
        diff.modified.push(Change {
            key: format!("{entity} {key}"),
            fields: fields.into_iter().map(str::to_string).collect(),
        });
    }
}

async fn sync_groups(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    groups: &[GroupRow],
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    for group in groups {
        match state.groups.get(&group.t) {
            Some(current) => {
                let mut fields = Vec::new();
                if current.name != group.n {
                    fields.push("name");
                }
                // 备注未在数据文件里声明时保留库里的历史值，避免把已有说明清空
                if group.rm.is_some() && current.remark != group.rm {
                    fields.push("remark");
                }
                if current.enabled != group.en {
                    fields.push("enabled");
                }
                if fields.is_empty() {
                    continue;
                }
                push_change(diff, "分组", &group.t, fields);
                if apply {
                    exec(
                        tx,
                        "update adm_perm_group set name=$1, remark=coalesce($2, remark), enabled=$3, \
                         updater_id=0, update_ms=$4 where id=$5",
                        vec![
                            group.n.clone().into(),
                            group.rm.clone().into(),
                            group.en.into(),
                            now.into(),
                            current.id.into(),
                        ],
                    )
                    .await?;
                }
            }
            None => {
                diff.created.push(format!("分组 {} {}", group.t, group.n));
                if apply {
                    let id = exec_returning_id(
                        tx,
                        "insert into adm_perm_group \
                         (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) \
                         values ($1,$2,$3,$4,$5,0,$6,0,$6) returning id",
                        vec![
                            next_id()?.into(),
                            group.t.clone().into(),
                            group.n.clone().into(),
                            group.rm.clone().into(),
                            group.en.into(),
                            now.into(),
                        ],
                    )
                    .await?;
                    state.groups.insert(
                        group.t.clone(),
                        DbGroup {
                            id,
                            tree_code: group.t.clone(),
                            name: group.n.clone(),
                            remark: group.rm.clone(),
                            enabled: group.en,
                        },
                    );
                }
            }
        }
    }
    Ok(())
}

/// 停用数据文件里没有声明的分组。
///
/// 必须排在权限点重指之后：历史上权限点挂在第四级操作叶子上，先停用叶子不会触发
/// 外键错误，但会让「重指失败」这种问题被掩盖。这里由调用方保证顺序。
async fn disable_undeclared_groups(
    tx: &DatabaseTransaction,
    state: &DbState,
    groups: &[GroupRow],
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    let declared: HashSet<&str> = groups.iter().map(|group| group.t.as_str()).collect();
    let to_disable: Vec<DbGroup> = state
        .groups
        .values()
        .filter(|group| !declared.contains(group.tree_code.as_str()) && group.enabled)
        .cloned()
        .collect();
    for group in to_disable {
        diff.deleted
            .push(format!("分组 {} {}", group.tree_code, group.name));
        if apply {
            exec(
                tx,
                "update adm_perm_group set enabled=false, updater_id=0, update_ms=$1 where id=$2",
                vec![now.into(), group.id.into()],
            )
            .await?;
        }
    }
    Ok(())
}

async fn sync_perms(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    groups: &[GroupRow],
    perms: &[PermRow],
    now: i64,
    apply: bool,
    disable_undeclared: bool,
    diff: &mut Diff,
) -> Result<()> {
    let mut group_id_by_name: HashMap<String, i64> = HashMap::new();
    for group in groups {
        if let Some(db) = state.groups.get(&group.t) {
            group_id_by_name.insert(group.n.clone(), db.id);
        }
    }

    for perm in perms {
        let Some(group_id) = group_id_by_name.get(&perm.s).copied() else {
            continue; // 校验阶段已报错
        };
        match state.perms.get(&(perm.s.clone(), perm.o.clone())) {
            Some(current) => {
                let mut fields = Vec::new();
                if current.group_id != group_id {
                    fields.push("group_id");
                }
                if current.name != perm.n {
                    fields.push("name");
                }
                if current.enabled != perm.en {
                    fields.push("enabled");
                }
                if fields.is_empty() {
                    continue;
                }
                push_change(diff, "权限点", format!("{}/{}", perm.s, perm.o), fields);
                if apply {
                    exec(
                        tx,
                        "update adm_perm set group_id=$1, name=$2, enabled=$3, \
                         updater_id=0, update_ms=$4 where id=$5",
                        vec![
                            group_id.into(),
                            perm.n.clone().into(),
                            perm.en.into(),
                            now.into(),
                            current.id.into(),
                        ],
                    )
                    .await?;
                }
            }
            None => {
                diff.created
                    .push(format!("权限点 {}/{} {}", perm.s, perm.o, perm.n));
                let mut new_id = -1;
                if apply {
                    let id = next_id()?;
                    new_id = id;
                    exec(
                        tx,
                        "insert into adm_perm \
                         (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, \
                          creater_id, create_ms, updater_id, update_ms) \
                         values ($1,$2,$3,$4,$5,10,null,$6,0,$7,0,$7)",
                        vec![
                            id.into(),
                            group_id.into(),
                            perm.s.clone().into(),
                            perm.o.clone().into(),
                            perm.n.clone().into(),
                            perm.en.into(),
                            now.into(),
                        ],
                    )
                    .await?;
                }
                state.perms.insert(
                    (perm.s.clone(), perm.o.clone()),
                    DbPerm {
                        id: new_id,
                        group_id,
                        subject: perm.s.clone(),
                        op_type_code: perm.o.clone(),
                        name: perm.n.clone(),
                        enabled: perm.en,
                    },
                );
            }
        }
    }

    let declared: HashSet<(String, String)> = perms
        .iter()
        .map(|perm| (perm.s.clone(), perm.o.clone()))
        .collect();
    let to_disable: Vec<DbPerm> = if disable_undeclared {
        state
            .perms
            .values()
            .filter(|perm| {
                !declared.contains(&(perm.subject.clone(), perm.op_type_code.clone()))
                    && perm.enabled
            })
            .cloned()
            .collect()
    } else {
        Vec::new()
    };
    for perm in to_disable {
        diff.deleted.push(format!(
            "权限点 {}/{} {}",
            perm.subject, perm.op_type_code, perm.name
        ));
        if apply {
            exec(
                tx,
                "update adm_perm set enabled=false, updater_id=0, update_ms=$1 where id=$2",
                vec![now.into(), perm.id.into()],
            )
            .await?;
        }
    }
    Ok(())
}

async fn sync_apps(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    apps: &[AppRow],
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    for app in apps {
        match state.apps.get(&app.c) {
            Some(current) => {
                let mut fields = Vec::new();
                if current.name != app.n {
                    fields.push("name");
                }
                if current.client_type != app.ct {
                    fields.push("client_type");
                }
                if current.home_url != app.hu {
                    fields.push("home_url");
                }
                if current.icon != app.ic {
                    fields.push("icon");
                }
                if current.sort_order != app.so {
                    fields.push("sort_order");
                }
                if current.enabled != app.en {
                    fields.push("enabled");
                }
                if current.kind != app.k {
                    fields.push("kind");
                }
                if fields.is_empty() {
                    continue;
                }
                push_change(diff, "应用", &app.c, fields);
                if apply {
                    exec(
                        tx,
                        "update adm_app set name=$1, client_type=$2, home_url=$3, icon=$4, \
                         sort_order=$5, enabled=$6, kind=$7, updater_id=0, update_ms=$8 where id=$9",
                        vec![
                            app.n.clone().into(),
                            app.ct.into(),
                            app.hu.clone().into(),
                            app.ic.clone().into(),
                            app.so.into(),
                            app.en.into(),
                            app.k.into(),
                            now.into(),
                            current.id.into(),
                        ],
                    )
                    .await?;
                }
            }
            None => {
                diff.created.push(format!("应用 {} {}", app.c, app.n));
                let mut new_id = -1;
                if apply {
                    let id = next_id()?;
                    new_id = id;
                    exec(
                        tx,
                        "insert into adm_app \
                         (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, kind, \
                          creater_id, create_ms, updater_id, update_ms) \
                         values ($1,$2,$3,$4,$5,$6,$7,null,$8,$9,0,$10,0,$10)",
                        vec![
                            id.into(),
                            app.c.clone().into(),
                            app.n.clone().into(),
                            app.ct.into(),
                            app.hu.clone().into(),
                            app.ic.clone().into(),
                            app.so.into(),
                            app.en.into(),
                            app.k.into(),
                            now.into(),
                        ],
                    )
                    .await?;
                }
                state.apps.insert(
                    app.c.clone(),
                    DbApp {
                        id: new_id,
                        code: app.c.clone(),
                        name: app.n.clone(),
                        client_type: app.ct,
                        home_url: app.hu.clone(),
                        icon: app.ic.clone(),
                        sort_order: app.so,
                        enabled: app.en,
                        kind: app.k,
                    },
                );
            }
        }
    }
    Ok(())
}

/// 旧菜单被新菜单复用 code/name 时，改成带 id 的唯一值，避免撞唯一约束。
fn tombstone_value(value: &str, id: i64) -> String {
    let suffix = format!("~{id}");
    let keep = 50usize.saturating_sub(suffix.chars().count());
    let mut out: String = value.chars().take(keep).collect();
    out.push_str(&suffix);
    out
}

/// 树编码的父级：`002001` → `002`；已经是顶层（3 位）返回 None。
/// 层级只由前缀长度决定，不做任何业务判断。
fn parent_tree_of(tree_code: &str) -> Option<String> {
    if tree_code.len() <= 3 || tree_code.len() % 3 != 0 {
        return None;
    }
    Some(tree_code[..tree_code.len() - 3].to_string())
}

async fn sync_menus(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    apps: &[AppRow],
    menus: &[MenuRow],
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    let mut app_id_by_code: HashMap<String, i64> = HashMap::new();
    let mut app_code_by_id: HashMap<i64, String> = HashMap::new();
    for app in apps {
        if let Some(db) = state.apps.get(&app.c) {
            app_id_by_code.insert(app.c.clone(), db.id);
            app_code_by_id.insert(db.id, app.c.clone());
        }
    }

    let declared: HashSet<(i64, String)> = menus
        .iter()
        .filter_map(|menu| app_id_by_code.get(&menu.a).map(|id| (*id, menu.t.clone())))
        .collect();
    let mut declared_fields: HashMap<i64, Vec<(&str, &str)>> = HashMap::new();
    for menu in menus {
        if let Some(app_id) = app_id_by_code.get(&menu.a).copied() {
            declared_fields
                .entry(app_id)
                .or_default()
                .push((menu.c.as_str(), menu.n.as_str()));
        }
    }

    // 菜单改编码 / 扁平化时，旧节点只会停用、不会物理删除；如果它仍占用新节点
    // 要用的 (app_id, code) 或 (app_id, name) 唯一键，直接插入/更新会撞约束。
    // 先把这些未声明的旧行改成带 id 的墓碑值，释放唯一键。
    let old_names: HashMap<i64, String> = state
        .menus
        .values()
        .map(|menu| (menu.id, menu.name.clone()))
        .collect();
    let conflicts: Vec<DbMenu> = state
        .menus
        .values()
        .filter(|db| !declared.contains(&(db.app_id, db.tree_code.clone())))
        .filter(|db| {
            declared_fields.get(&db.app_id).is_some_and(|rows| {
                rows.iter()
                    .any(|(code, name)| *code == db.code || *name == db.name)
            })
        })
        .cloned()
        .collect();
    for current in conflicts {
        let new_code = tombstone_value(&current.code, current.id);
        let new_name = tombstone_value(&current.name, current.id);
        let app_code = app_code_by_id
            .get(&current.app_id)
            .cloned()
            .unwrap_or_default();
        push_change(
            diff,
            "菜单",
            format!("{}/{}", app_code, current.tree_code),
            vec!["code", "name"],
        );
        if apply {
            exec(
                tx,
                "update adm_menu set code=$1, name=$2, updater_id=0, update_ms=$3 where id=$4",
                vec![
                    new_code.clone().into(),
                    new_name.clone().into(),
                    now.into(),
                    current.id.into(),
                ],
            )
            .await?;
        }
        if let Some(row) = state
            .menus
            .get_mut(&(current.app_id, current.tree_code.clone()))
        {
            row.code = new_code;
            row.name = new_name;
        }
    }

    // ---- 引用行解析 ----
    // 目标是「别的独立应用里、自身不是引用行」的菜单，业务键是 (appCode, menuCode)：
    // treeCode 会随菜单移动变化，code 才是稳定键（与 §7.1 的 `r` 字段一致）。
    let declared_by_code: HashMap<(&str, &str), &MenuRow> = menus
        .iter()
        .map(|menu| ((menu.a.as_str(), menu.c.as_str()), menu))
        .collect();
    let kind_of = |code: &str| -> i16 {
        apps.iter()
            .find(|app| app.c == code)
            .map(|app| app.k)
            .or_else(|| state.apps.get(code).map(|app| app.kind))
            .unwrap_or(1)
    };
    let client_type_of = |code: &str| -> Option<i16> {
        apps.iter()
            .find(|app| app.c == code)
            .map(|app| app.ct)
            .or_else(|| state.apps.get(code).map(|app| app.client_type))
    };

    /// 目标行里被引用行跟随的那 5 个字段（设计文档 §4.1），外加定位用的 id。
    struct Snapshot {
        id: i64,
        app_id: i64,
        path: String,
        component: Option<String>,
        link_type: i16,
        icon: Option<String>,
        keep_alive: bool,
        enabled: bool,
    }

    /// 一行菜单最终写库的样子：普通行全部取自数据文件；引用行后 5 个字段取自目标。
    struct Effective<'a> {
        row: &'a MenuRow,
        ref_menu_id: Option<i64>,
        path: String,
        component: Option<String>,
        link_type: i16,
        icon: Option<String>,
        keep_alive: bool,
    }

    let mut effective: Vec<Effective> = Vec::with_capacity(menus.len());
    // 第一遍：普通行，语义与引用行引入之前完全一致。
    for menu in menus.iter().filter(|menu| menu.r.is_none()) {
        effective.push(Effective {
            row: menu,
            ref_menu_id: None,
            path: menu.p.clone(),
            component: menu.cp.clone(),
            link_type: menu.lt,
            icon: menu.ic.clone(),
            keep_alive: menu.k,
        });
    }
    // 第二遍：引用行。解析不出来的一律进冲突，`--apply` 整体拒绝写入。
    for menu in menus.iter().filter(|menu| menu.r.is_some()) {
        let label = format!("{}/{}", menu.a, menu.t);
        let raw = menu.r.as_deref().unwrap_or("").trim();
        let Some((src_app, src_code)) = raw.split_once('/') else {
            diff.conflicts.push(format!(
                "菜单 {label} 引用格式非法（应为 appCode/menuCode）：{raw}"
            ));
            continue;
        };
        if kind_of(&menu.a) != 2 {
            diff.conflicts.push(format!(
                "菜单 {label} 是引用行，但应用 {} 不是聚合应用（kind=2）",
                menu.a
            ));
            continue;
        }
        if src_app == menu.a.as_str() && src_code == menu.c.as_str() {
            diff.conflicts.push(format!("菜单 {label} 不能引用自己"));
            continue;
        }
        // 来源必须是独立应用：聚合应用的菜单自己都是拼出来的入口，再被引用就是
        // 把别人的拼装结果当成本应用的页面，语义和深度都会失控（深度恒为 1）。
        if kind_of(src_app) != 1 {
            diff.conflicts.push(format!(
                "菜单 {label} 引用的来源应用 {src_app} 不是独立应用（kind=1），聚合应用的菜单不能被引用"
            ));
            continue;
        }
        if let (Some(portal_ct), Some(source_ct)) =
            (client_type_of(&menu.a), client_type_of(src_app))
            && portal_ct != source_ct
        {
            diff.conflicts.push(format!(
                "菜单 {label} 引用 {raw} 的端类型不同（{portal_ct} ≠ {source_ct}）"
            ));
            continue;
        }

        // 目标优先取本次数据文件里的声明（拿到最新的 path / component），
        // 声明里没有（比如只同步了聚合应用自己的数据目录）再退回库里的行。
        let snapshot = if let Some(target) = declared_by_code.get(&(src_app, src_code)).copied() {
            if target.r.is_some() {
                diff.conflicts.push(format!(
                    "菜单 {label} 引用的目标 {raw} 本身是引用行，只允许一层（深度 = 1）"
                ));
                continue;
            }
            let src_app_id = app_id_by_code.get(src_app).copied();
            let current = src_app_id.and_then(|id| state.menus.get(&(id, target.t.clone())));
            match (src_app_id, current) {
                (Some(app_id), Some(current)) => Some(Snapshot {
                    id: current.id,
                    app_id,
                    path: target.p.clone(),
                    component: target.cp.clone(),
                    link_type: target.lt,
                    icon: target.ic.clone(),
                    keep_alive: target.k,
                    enabled: target.en,
                }),
                _ => {
                    diff.conflicts.push(format!(
                        "菜单 {label} 引用的目标 {raw} 在库里还不存在，先把来源应用的菜单同步一遍"
                    ));
                    continue;
                }
            }
        } else {
            let Some(src_app_id) = app_id_by_code.get(src_app).copied() else {
                diff.conflicts
                    .push(format!("菜单 {label} 引用的来源应用 {src_app} 不存在"));
                continue;
            };
            match state
                .menus
                .values()
                .find(|row| row.app_id == src_app_id && row.code == src_code)
                .cloned()
            {
                Some(row) if row.ref_menu_id.is_some() => {
                    diff.conflicts.push(format!(
                        "菜单 {label} 引用的目标 {raw} 本身是引用行，只允许一层（深度 = 1）"
                    ));
                    continue;
                }
                Some(row) => Some(Snapshot {
                    id: row.id,
                    app_id: row.app_id,
                    path: row.path,
                    component: row.component,
                    link_type: row.link_type,
                    icon: row.icon,
                    keep_alive: row.keep_alive,
                    enabled: row.enabled,
                }),
                None => {
                    diff.conflicts
                        .push(format!("菜单 {label} 引用的目标 {raw} 不存在"));
                    continue;
                }
            }
        };
        let Some(snapshot) = snapshot else { continue };

        // 目标停用不拦：源恢复后引用行自动回来（不做自动停用，见 §4.3），只提示。
        if !snapshot.enabled {
            diff.notes.push(format!(
                "菜单 {label} 引用的目标 {raw} 当前已停用：/me 里会整行过滤"
            ));
        }
        // 承载壳没配入口地址：前端拼不出跨壳地址，整行不渲染（§5.5）。
        let carrying = app_code_by_id
            .get(&snapshot.app_id)
            .cloned()
            .unwrap_or_default();
        if carrying != menu.a
            && state
                .apps
                .get(&carrying)
                .and_then(|app| app.home_url.as_deref())
                .unwrap_or("")
                .is_empty()
        {
            diff.notes.push(format!(
                "菜单 {label} 引用的来源应用 {carrying} 没有 home_url：前端拼不出跳转地址，整行不渲染"
            ));
        }
        effective.push(Effective {
            row: menu,
            ref_menu_id: Some(snapshot.id),
            path: snapshot.path,
            component: snapshot.component,
            link_type: snapshot.link_type,
            icon: snapshot.icon,
            keep_alive: snapshot.keep_alive,
        });
    }

    // 「页面改目录」：同一个 tree_code 从有页面组件（component 非空）变成目录
    // （component 为空）。原页面行上的角色授权不会自动跟着走，改完树后侧栏只剩
    // 空目录、叶子页一个都没授权，用户看到的就是「这个应用没有菜单」。
    // 先记下这些 (app_id, tree_code)，菜单落库后把授权下沉到本次声明的子页。
    let mut page_to_dir: HashSet<(i64, String)> = HashSet::new();
    for eff in &effective {
        if eff.ref_menu_id.is_some() || eff.component.is_some() {
            continue;
        }
        let Some(app_id) = app_id_by_code.get(&eff.row.a).copied() else {
            continue;
        };
        if state
            .menus
            .get(&(app_id, eff.row.t.clone()))
            .is_some_and(|db| db.component.is_some())
        {
            page_to_dir.insert((app_id, eff.row.t.clone()));
        }
    }
    // 本次新建的菜单 id：创建分支写入后记下来，授权下沉时要用（dry-run 为空）
    let mut created_menu_ids: HashMap<(i64, String), i64> = HashMap::new();

    for eff in &effective {
        let menu = eff.row;
        let label = format!("{}/{}", menu.a, menu.t);
        let Some(app_id) = app_id_by_code.get(&menu.a).copied() else {
            continue;
        };
        match state.menus.get(&(app_id, menu.t.clone())) {
            Some(current) => {
                let mut fields = Vec::new();
                if current.code != menu.c {
                    fields.push("code");
                }
                if current.name != menu.n {
                    fields.push("name");
                }
                if current.path != eff.path {
                    fields.push("path");
                }
                if current.component.as_deref() != eff.component.as_deref() {
                    fields.push("component");
                }
                if current.link_type != eff.link_type {
                    fields.push("link_type");
                }
                if current.icon.as_deref() != eff.icon.as_deref() {
                    fields.push("icon");
                }
                if current.keep_alive != eff.keep_alive {
                    fields.push("keep_alive");
                }
                if current.visible != menu.v {
                    fields.push("visible");
                }
                if current.remark != menu.rm && menu.rm.is_some() {
                    fields.push("remark");
                }
                if current.enabled != menu.en {
                    fields.push("enabled");
                }
                if current.ref_menu_id != eff.ref_menu_id {
                    fields.push("ref_menu_id");
                }
                if fields.is_empty() {
                    continue;
                }
                // 引用行的 path / component 变了就是「引用漂移」，同样算修改。
                push_change(diff, "菜单", &label, fields);
                if apply {
                    exec(
                        tx,
                        "update adm_menu set code=$1, name=$2, path=$3, component=$4, \
                         link_type=$5, icon=$6, keep_alive=$7, visible=$8, \
                         remark=coalesce($9, remark), enabled=$10, ref_menu_id=$11, \
                         updater_id=0, update_ms=$12 where id=$13",
                        vec![
                            menu.c.clone().into(),
                            menu.n.clone().into(),
                            eff.path.clone().into(),
                            eff.component.clone().into(),
                            eff.link_type.into(),
                            eff.icon.clone().into(),
                            eff.keep_alive.into(),
                            menu.v.into(),
                            menu.rm.clone().into(),
                            menu.en.into(),
                            eff.ref_menu_id.into(),
                            now.into(),
                            current.id.into(),
                        ],
                    )
                    .await?;
                }
            }
            None => {
                diff.created.push(format!("菜单 {label} {}", menu.n));
                if apply {
                    let id = next_id()?;
                    exec(
                        tx,
                        "insert into adm_menu \
                         (id, app_id, tree_code, code, name, path, component, link_type, icon, \
                          keep_alive, visible, remark, enabled, ref_menu_id, creater_id, create_ms, \
                          updater_id, update_ms) \
                         values ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,0,$15,0,$15)",
                        vec![
                            id.into(),
                            app_id.into(),
                            menu.t.clone().into(),
                            menu.c.clone().into(),
                            menu.n.clone().into(),
                            eff.path.clone().into(),
                            eff.component.clone().into(),
                            eff.link_type.into(),
                            eff.icon.clone().into(),
                            eff.keep_alive.into(),
                            menu.v.into(),
                            menu.rm.clone().into(),
                            menu.en.into(),
                            eff.ref_menu_id.into(),
                            now.into(),
                        ],
                    )
                    .await?;
                    created_menu_ids.insert((app_id, menu.t.clone()), id);
                }
            }
        }
    }

    // ---- 页面改目录：把原页面的角色授权下沉到子页 ----
    // 只处理本次数据文件里「声明了子页」的目录；子页可能是本次新建（没 id，dry-run
    // 也按“全缺”计），也可能是库里已有。授权按 (menu_id, role_id) 去重补授，
    // 父行自己的授权保留不动——目录本身仍要在侧栏可见。
    if !page_to_dir.is_empty() {
        let grants: HashMap<i64, Vec<i64>> = {
            let mut map: HashMap<i64, Vec<i64>> = HashMap::new();
            for row in query(tx, "select menu_id, role_id from adm_role_menu").await? {
                map.entry(row.try_get("", "menu_id")?)
                    .or_default()
                    .push(row.try_get("", "role_id")?);
            }
            map
        };
        let mut inherited = 0usize;
        for (app_id, parent_tree) in page_to_dir.iter() {
            let Some(parent) = state.menus.get(&(*app_id, parent_tree.clone())) else {
                continue;
            };
            let Some(role_ids) = grants.get(&parent.id) else {
                continue;
            };
            for eff in effective.iter().filter(|eff| eff.ref_menu_id.is_none()) {
                let Some(child_app) = app_id_by_code.get(&eff.row.a).copied() else {
                    continue;
                };
                if child_app != *app_id {
                    continue;
                }
                // 只认直接子页（tree_code 多一段），孙子层由它自己的父级处理
                if parent_tree_of(&eff.row.t).as_deref() != Some(parent_tree.as_str()) {
                    continue;
                }
                let child_id = state
                    .menus
                    .get(&(child_app, eff.row.t.clone()))
                    .map(|db| db.id)
                    .or_else(|| {
                        created_menu_ids
                            .get(&(child_app, eff.row.t.clone()))
                            .copied()
                    });
                let already: HashSet<i64> = child_id
                    .and_then(|id| grants.get(&id))
                    .map(|roles| roles.iter().copied().collect())
                    .unwrap_or_default();
                for role_id in role_ids.iter().filter(|role| !already.contains(role)) {
                    inherited += 1;
                    let Some(child_id) = child_id else {
                        continue;
                    };
                    if apply {
                        let id = next_id()?;
                        exec(
                            tx,
                            "insert into adm_role_menu \
                             (id, menu_id, role_id, creater_id, create_ms, updater_id, update_ms) \
                             values ($1,$2,$3,0,$4,0,$4)",
                            vec![id.into(), child_id.into(), (*role_id).into(), now.into()],
                        )
                        .await?;
                    }
                }
            }
        }
        if inherited > 0 {
            diff.created.push(format!(
                "菜单授权 页面改目录：子页继承父级授权 {inherited} 行"
            ));
        }
    }

    // 只处理“声明过菜单”的应用；没写菜单文件的应用不碰库里已有菜单
    let apps_with_menu: HashSet<String> = menus.iter().map(|menu| menu.a.clone()).collect();
    let to_disable: Vec<DbMenu> = state
        .menus
        .values()
        .filter(|menu| {
            apps_with_menu
                .iter()
                .any(|code| app_id_by_code.get(code) == Some(&menu.app_id))
                && !declared.contains(&(menu.app_id, menu.tree_code.clone()))
                && menu.enabled
        })
        .cloned()
        .collect();
    for menu in to_disable {
        let name = old_names
            .get(&menu.id)
            .cloned()
            .unwrap_or_else(|| menu.name.clone());
        diff.deleted.push(format!(
            "菜单 app={} {} {}",
            menu.app_id, menu.tree_code, name
        ));
        if apply {
            exec(
                tx,
                "update adm_menu set enabled=false, updater_id=0, update_ms=$1 where id=$2",
                vec![now.into(), menu.id.into()],
            )
            .await?;
        }
    }
    Ok(())
}

async fn sync_routes(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    datasets: &[Dataset],
    group_names: &HashMap<String, String>,
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    for dataset in datasets {
        for route in &dataset.routes {
            let method = route.m.to_ascii_uppercase();
            let shape = route_shape(&route.p);
            let key = (dataset.svc.clone(), method.clone(), shape.clone());

            let perm_id = if route.a == "authz" {
                let g = route.g.as_deref().unwrap_or_default();
                let subject = group_names.get(g).cloned().unwrap_or_default();
                let op = route
                    .o
                    .clone()
                    .unwrap_or_else(|| op_type_for(&method, &route.p).to_string());
                state.perms.get(&(subject, op)).map(|perm| perm.id)
            } else {
                None
            };

            match state.routes.get(&key) {
                Some(current) => {
                    let mut fields = Vec::new();
                    if current.path_template != route.p {
                        fields.push("path_template");
                    }
                    if current.access_policy != route.a {
                        fields.push("access_policy");
                    }
                    if current.perm_id != perm_id {
                        fields.push("perm_id");
                    }
                    if current.state != "active" {
                        fields.push("state");
                    }
                    if fields.is_empty() {
                        // 状态已对齐，仍要处理 URN 启停
                    } else {
                        push_change(
                            diff,
                            "路由",
                            format!("{} {} {}", dataset.svc, method, route.p),
                            fields,
                        );
                        if apply {
                            exec(
                                tx,
                                "update adm_route_registry set path_template=$1, perm_id=$2, \
                                 state='active', access_policy=$3, last_seen_ms=$4, \
                                 updater_id=0, update_ms=$4 where id=$5",
                                vec![
                                    route.p.clone().into(),
                                    perm_id.into(),
                                    route.a.clone().into(),
                                    now.into(),
                                    current.id.into(),
                                ],
                            )
                            .await?;
                        }
                    }
                }
                None => {
                    diff.created.push(format!(
                        "路由 {} {} {} ({})",
                        dataset.svc, method, route.p, route.a
                    ));
                    if apply {
                        let id = next_id()?;
                        exec(
                            tx,
                            "insert into adm_route_registry \
                             (id, svc_code, method, route_shape, path_template, perm_id, state, \
                              access_policy, first_seen_ms, last_seen_ms, creater_id, create_ms, \
                              updater_id, update_ms) \
                             values ($1,$2,$3,$4,$5,$6,'active',$7,$8,$8,0,$8,0,$8)",
                            vec![
                                id.into(),
                                dataset.svc.clone().into(),
                                method.clone().into(),
                                shape.clone().into(),
                                route.p.clone().into(),
                                perm_id.into(),
                                route.a.clone().into(),
                                now.into(),
                            ],
                        )
                        .await?;
                    }
                }
            }

            // URN 与权限点映射
            let urn = format!("{method}:{}", route.p);
            if route.a == "authz" {
                match state.urns.get(&urn) {
                    Some(current) => {
                        if current.manual_disabled {
                            diff.notes.push(format!("URN {urn} 人工停用，保持停用"));
                        } else {
                            let mut fields = Vec::new();
                            if current.perm_id != perm_id.unwrap_or_default() {
                                fields.push("perm_id");
                            }
                            if !current.enabled {
                                fields.push("enabled");
                            }
                            if !fields.is_empty() {
                                push_change(diff, "URN", &urn, fields);
                                if apply {
                                    exec(
                                        tx,
                                        "update adm_perm_urn set perm_id=$1, enabled=true, \
                                         updater_id=0, update_ms=$2 where id=$3",
                                        vec![
                                            perm_id.unwrap_or_default().into(),
                                            now.into(),
                                            current.id.into(),
                                        ],
                                    )
                                    .await?;
                                }
                            }
                        }
                    }
                    None => {
                        diff.created.push(format!("URN {urn}"));
                        if apply {
                            exec(
                                tx,
                                "insert into adm_perm_urn \
                                 (id, perm_id, urn, enabled, manual_disabled, remark, creater_id, \
                                  create_ms, updater_id, update_ms) \
                                 values ($1,$2,$3,true,false,null,0,$4,0,$4)",
                                vec![
                                    next_id()?.into(),
                                    perm_id.unwrap_or_default().into(),
                                    urn.clone().into(),
                                    now.into(),
                                ],
                            )
                            .await?;
                        }
                    }
                }
            } else if let Some(current) = state.urns.get(&urn) {
                if current.enabled && !current.manual_disabled {
                    push_change(diff, "URN", &urn, vec!["enabled"]);
                    if apply {
                        exec(
                            tx,
                            "update adm_perm_urn set enabled=false, updater_id=0, update_ms=$1 \
                             where id=$2",
                            vec![now.into(), current.id.into()],
                        )
                        .await?;
                    }
                } else if current.manual_disabled {
                    diff.notes.push(format!("URN {urn} 人工停用，保持停用"));
                }
            }
        }

        // 本次数据里消失的路由 → stale，并停用非人工 URN
        let declared: HashSet<(String, String)> = dataset
            .routes
            .iter()
            .map(|route| (route.m.to_ascii_uppercase(), route_shape(&route.p)))
            .collect();
        let stale: Vec<DbRoute> = state
            .routes
            .values()
            .filter(|route| {
                route.svc_code == dataset.svc
                    && route.state != "stale"
                    && !declared.contains(&(route.method.clone(), route.route_shape.clone()))
            })
            .cloned()
            .collect();
        for route in stale {
            diff.deleted.push(format!(
                "路由 {} {} {}",
                route.svc_code, route.method, route.path_template
            ));
            if apply {
                exec(
                    tx,
                    "update adm_route_registry set state='stale', updater_id=0, update_ms=$1 \
                     where id=$2",
                    vec![now.into(), route.id.into()],
                )
                .await?;
            }
            let urn = format!("{}:{}", route.method, route.path_template);
            if let Some(current) = state.urns.get(&urn) {
                if current.enabled && !current.manual_disabled {
                    push_change(diff, "URN", &urn, vec!["enabled"]);
                    if apply {
                        exec(
                            tx,
                            "update adm_perm_urn set enabled=false, updater_id=0, update_ms=$1 \
                             where id=$2",
                            vec![now.into(), current.id.into()],
                        )
                        .await?;
                    }
                }
            }
        }
    }
    Ok(())
}

async fn sync_whitelist(
    tx: &DatabaseTransaction,
    state: &mut DbState,
    dataset: &Dataset,
    now: i64,
    apply: bool,
    diff: &mut Diff,
) -> Result<()> {
    for row in &dataset.whitelist {
        let method = row.m.to_ascii_uppercase();
        let key = (dataset.svc.clone(), method.clone(), row.p.clone());
        match state.whitelist.get(&key) {
            Some(current) => {
                if current.manual_disabled {
                    diff.notes.push(format!(
                        "白名单 {} {} {} 人工停用，保持停用",
                        dataset.svc, method, row.p
                    ));
                    continue;
                }
                let mut fields = Vec::new();
                if current.reason != row.r {
                    fields.push("reason");
                }
                if current.source != row.s {
                    fields.push("source");
                }
                if current.enabled != row.en {
                    fields.push("enabled");
                }
                if fields.is_empty() {
                    continue;
                }
                push_change(
                    diff,
                    "白名单",
                    format!("{} {} {}", dataset.svc, method, row.p),
                    fields,
                );
                if apply {
                    exec(
                        tx,
                        "update adm_authn_whitelist set reason=$1, source=$2, enabled=$3, \
                         updated_ms=$4 where id=$5",
                        vec![
                            row.r.clone().into(),
                            row.s.clone().into(),
                            row.en.into(),
                            now.into(),
                            current.id.into(),
                        ],
                    )
                    .await?;
                }
            }
            None => {
                diff.created
                    .push(format!("白名单 {} {} {}", dataset.svc, method, row.p));
                if apply {
                    exec(
                        tx,
                        "insert into adm_authn_whitelist \
                         (id, svc_code, method, url, reason, source, enabled, manual_disabled, \
                          created_by, created_ms, reviewed_ms, updated_ms) \
                         values ($1,$2,$3,$4,$5,$6,$7,false,'import',$8,$8,$8)",
                        vec![
                            next_id()?.into(),
                            dataset.svc.clone().into(),
                            method.clone().into(),
                            row.p.clone().into(),
                            row.r.clone().into(),
                            row.s.clone().into(),
                            row.en.into(),
                            now.into(),
                        ],
                    )
                    .await?;
                }
            }
        }
    }

    let declared: HashSet<(String, String)> = dataset
        .whitelist
        .iter()
        .map(|row| (row.m.to_ascii_uppercase(), row.p.clone()))
        .collect();
    let to_disable: Vec<DbWl> = state
        .whitelist
        .values()
        .filter(|row| {
            row.svc_code == dataset.svc
                && row.source == "auto"
                && !row.manual_disabled
                && row.enabled
                && !declared.contains(&(row.method.clone(), row.url.clone()))
        })
        .cloned()
        .collect();
    for row in to_disable {
        diff.deleted.push(format!(
            "白名单 {} {} {}",
            row.svc_code, row.method, row.url
        ));
        if apply {
            exec(
                tx,
                "update adm_authn_whitelist set enabled=false, updated_ms=$1 where id=$2",
                vec![now.into(), row.id.into()],
            )
            .await?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 快照
// ---------------------------------------------------------------------------

const SNAPSHOT_SCHEMA_VERSION: u32 = 3;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapRoute {
    urn: String,
    enabled: bool,
    access_policy: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapWhitelist {
    method: String,
    url: String,
    reason: String,
    source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    schema_version: u32,
    version: u64,
    generated_at: i64,
    routes: Vec<SnapRoute>,
    user_perms: BTreeMap<String, Vec<String>>,
    authn_whitelist: Vec<SnapWhitelist>,
    checksum: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SnapshotDigest<'a> {
    schema_version: u32,
    version: u64,
    generated_at: i64,
    routes: &'a [SnapRoute],
    user_perms: &'a BTreeMap<String, Vec<String>>,
    authn_whitelist: &'a [SnapWhitelist],
}

impl Snapshot {
    fn checksum(&self) -> Result<String> {
        let digest = SnapshotDigest {
            schema_version: self.schema_version,
            version: self.version,
            generated_at: self.generated_at,
            routes: &self.routes,
            user_perms: &self.user_perms,
            authn_whitelist: &self.authn_whitelist,
        };
        let bytes = serde_json::to_vec(&digest)?;
        Ok(hex(&Sha256::digest(&bytes)))
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

async fn build_snapshot(tx: &DatabaseTransaction, version: u64, now: i64) -> Result<Snapshot> {
    let mut perms: HashMap<i64, bool> = HashMap::new();
    for row in query(tx, "select id, enabled from adm_perm").await? {
        perms.insert(row.try_get("", "id")?, row.try_get("", "enabled")?);
    }

    let mut enabled_roles: HashSet<i64> = HashSet::new();
    for row in query(tx, "select id, enabled from adm_role").await? {
        if row.try_get::<bool>("", "enabled")? {
            enabled_roles.insert(row.try_get("", "id")?);
        }
    }

    let mut role_to_perms: HashMap<i64, HashSet<i64>> = HashMap::new();
    for row in query(tx, "select role_id, perm_id from adm_role_perm").await? {
        let role_id: i64 = row.try_get("", "role_id")?;
        let perm_id: i64 = row.try_get("", "perm_id")?;
        if !enabled_roles.contains(&role_id) {
            continue;
        }
        if perms.get(&perm_id).copied().unwrap_or(false) {
            role_to_perms.entry(role_id).or_default().insert(perm_id);
        }
    }

    let mut perm_urns: HashMap<i64, Vec<String>> = HashMap::new();
    let mut urn_enabled: HashMap<String, bool> = HashMap::new();
    for row in query(tx, "select perm_id, urn, enabled from adm_perm_urn").await? {
        let perm_id: i64 = row.try_get("", "perm_id")?;
        let urn: String = row.try_get("", "urn")?;
        let enabled: bool = row.try_get("", "enabled")?;
        urn_enabled.insert(urn.clone(), enabled);
        if enabled {
            perm_urns.entry(perm_id).or_default().push(urn);
        }
    }

    let mut user_urns: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for row in query(tx, "select role_id, user_id from adm_role_user").await? {
        let role_id: i64 = row.try_get("", "role_id")?;
        let user_id: i64 = row.try_get("", "user_id")?;
        if !enabled_roles.contains(&role_id) {
            continue;
        }
        let Some(perms) = role_to_perms.get(&role_id) else {
            continue;
        };
        let entry = user_urns.entry(user_id.to_string()).or_default();
        for perm_id in perms {
            if let Some(urns) = perm_urns.get(perm_id) {
                entry.extend(urns.iter().cloned());
            }
        }
    }
    let user_perms: BTreeMap<String, Vec<String>> = user_urns
        .into_iter()
        .map(|(user, urns)| (user, urns.into_iter().collect()))
        .collect();

    let mut routes: Vec<SnapRoute> = Vec::new();
    for row in query(
        tx,
        "select method, path_template, perm_id, state, access_policy from adm_route_registry",
    )
    .await?
    {
        let state: String = row.try_get("", "state")?;
        if state == "stale" {
            continue;
        }
        let method: String = row.try_get("", "method")?;
        let path_template: String = row.try_get("", "path_template")?;
        let perm_id: Option<i64> = row.try_get("", "perm_id")?;
        let policy: String = row.try_get("", "access_policy")?;
        let urn = format!("{method}:{path_template}");
        let enabled = if policy == "authz" {
            let perm_ok = perm_id
                .and_then(|id| perms.get(&id))
                .copied()
                .unwrap_or(false);
            perm_ok && urn_enabled.get(&urn).copied().unwrap_or(false)
        } else {
            true
        };
        routes.push(SnapRoute {
            urn,
            enabled,
            access_policy: policy,
        });
    }
    routes.sort_by(|a, b| a.urn.cmp(&b.urn));

    let mut authn_whitelist: Vec<SnapWhitelist> = Vec::new();
    for row in query(
        tx,
        "select method, url, reason, source from adm_authn_whitelist where enabled = true",
    )
    .await?
    {
        authn_whitelist.push(SnapWhitelist {
            method: row.try_get("", "method")?,
            url: row.try_get("", "url")?,
            reason: row.try_get("", "reason")?,
            source: row.try_get("", "source")?,
        });
    }
    authn_whitelist.sort_by(|a, b| {
        (a.method.as_str(), a.url.as_str()).cmp(&(b.method.as_str(), b.url.as_str()))
    });

    let mut snapshot = Snapshot {
        schema_version: SNAPSHOT_SCHEMA_VERSION,
        version,
        generated_at: now,
        routes,
        user_perms,
        authn_whitelist,
        checksum: String::new(),
    };
    snapshot.checksum = snapshot.checksum()?;
    Ok(snapshot)
}

async fn publish_snapshot(snapshot: Snapshot, prefix: &str, ttl: u64) -> Result<()> {
    let prefix = prefix.trim().trim_end_matches(':');
    let prefix = if prefix.is_empty() {
        "adm:authz"
    } else {
        prefix
    };
    let mut conn = robotech::redis::get_redis_conn()
        .map_err(|error| anyhow!("获取 Redis 连接失败：{error}"))?;
    let version: u64 = redis::cmd("INCR")
        .arg(format!("{prefix}:current"))
        .query_async(&mut conn)
        .await?;
    let mut snapshot = snapshot;
    snapshot.version = version;
    snapshot.checksum = snapshot.checksum()?;
    let json = serde_json::to_string(&snapshot)?;
    let _: () = redis::cmd("SET")
        .arg(format!("{prefix}:snapshot:{version}"))
        .arg(json)
        .arg("EX")
        .arg(ttl)
        .query_async(&mut conn)
        .await?;
    let _: i64 = redis::cmd("PUBLISH")
        .arg(format!("{prefix}:changed"))
        .arg(version)
        .query_async(&mut conn)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// 主流程
// ---------------------------------------------------------------------------

fn print_diff(diff: &Diff, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(diff)?);
        return Ok(());
    }
    println!("=== perm-sync 差异 ===");
    println!("新增 {} 条", diff.created.len());
    for item in &diff.created {
        println!("  + {item}");
    }
    println!("修改 {} 条", diff.modified.len());
    for item in &diff.modified {
        println!("  ~ {} [{}]", item.key, item.fields.join(", "));
    }
    println!("删除（停用）{} 条", diff.deleted.len());
    for item in &diff.deleted {
        println!("  - {item}");
    }
    println!("冲突 {} 条", diff.conflicts.len());
    for item in &diff.conflicts {
        println!("  ! {item}");
    }
    println!("代码有但数据未声明 {} 条", diff.code_only.len());
    for item in &diff.code_only {
        println!("  ? {item}");
    }
    if !diff.notes.is_empty() {
        println!("说明 {} 条", diff.notes.len());
        for item in &diff.notes {
            println!("  · {item}");
        }
    }
    Ok(())
}

async fn run_sync(
    tx: &DatabaseTransaction,
    datasets: &[Dataset],
    group_names: &HashMap<String, String>,
    now: i64,
    apply: bool,
    only_app: Option<&str>,
) -> Result<Diff> {
    let mut diff = Diff::default();
    let mut state = load_state(tx).await?;

    let all_groups: Vec<GroupRow> = datasets
        .iter()
        .flat_map(|dataset| dataset.groups.clone())
        .collect();
    let all_perms: Vec<PermRow> = datasets
        .iter()
        .flat_map(|dataset| dataset.perms.clone())
        .collect();

    sync_groups(tx, &mut state, &all_groups, now, apply, &mut diff).await?;
    sync_perms(
        tx,
        &mut state,
        &all_groups,
        &all_perms,
        now,
        apply,
        only_app.is_none(),
        &mut diff,
    )
    .await?;
    // 全量模式先重指权限点，再停用历史操作叶子；单应用增量模式不得把
    // 其它未提供数据目录的应用当成“已删除”，因此跳过这两个全局清理。
    if only_app.is_none() {
        disable_undeclared_groups(tx, &state, &all_groups, now, apply, &mut diff).await?;
    } else {
        diff.notes.push(format!(
            "单应用范围 {}：跳过全局组/权限停用",
            only_app.unwrap_or_default()
        ));
    }
    for dataset in datasets {
        sync_apps(tx, &mut state, &dataset.apps, now, apply, &mut diff).await?;
        sync_menus(
            tx,
            &mut state,
            &dataset.apps,
            &dataset.menus,
            now,
            apply,
            &mut diff,
        )
        .await?;
    }
    sync_routes(tx, &mut state, datasets, group_names, now, apply, &mut diff).await?;
    for dataset in datasets {
        sync_whitelist(tx, &mut state, dataset, now, apply, &mut diff).await?;
    }
    Ok(diff)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = Args::parse();

    if args.apply && !args.yes {
        bail!("--apply 必须同时给出 --yes，避免误写线上库");
    }
    if args.check_only && args.apply {
        bail!("--check-only 不能与 --apply 同时使用");
    }

    let datasets = load_dirs(&args.data_dirs)?;
    if let Some(only_app) = args.only_app.as_deref() {
        // 增量发布的单位是**仓**，不是应用：一个仓完全可以服务多个应用
        // （uiam 就是 gateway / api / settings 三个）。所以这里只要求
        // 数据目录唯一，且 only_app 是该仓声明过的应用之一；同一个仓里
        // 其余应用的组/权限/路由本来就随同一次发布一起生效，不该被切掉。
        // 跨仓的保护仍然成立——`--only-app` 会跳过全局组/权限停用，
        // 没提供数据目录的仓不会被这次发布误停。
        if datasets.len() != 1 || !datasets[0].apps.iter().any(|app| app.c == only_app) {
            bail!("--only-app 需要单个数据目录，且该目录须声明应用 {only_app}");
        }
    }
    let mut diff = Diff::default();

    let errors = validate(&datasets);
    diff.conflicts.extend(errors);

    let group_names = group_name_map(&datasets);

    // 代码清单只看「代码事实」，与部署配置无关（见 `code_routes`），所以这里一次算完：
    // 静态校验与落库前都走同一份清单，连契约面的两条 UI 路由一起比。
    let code = code_routes(&datasets, &args.code_routes)?;
    diff_code_routes(&datasets, &code, &mut diff);

    if args.check_only {
        print_diff(&diff, args.json)?;
        if diff.is_blocked() {
            bail!("静态校验发现冲突或代码有但数据未声明");
        }
        println!(
            "静态校验通过：{} 个应用数据目录，{} 条路由声明",
            datasets.len(),
            datasets
                .iter()
                .map(|dataset| dataset.routes.len())
                .sum::<usize>()
        );
        return Ok(());
    }

    // 初始化配置 / ID / 数据库 / Redis
    let config_path = args
        .config
        .as_deref()
        .expect("非 check-only 模式必须提供 --config");
    let settings = config::Config::builder()
        .add_source(File::from(PathBuf::from(config_path)))
        .build()
        .with_context(|| format!("加载配置 {config_path} 失败"))?;
    let mut app_config: AppConfig = settings
        .try_deserialize()
        .with_context(|| format!("配置 {config_path} 反序列化失败"))?;
    // 写入脚本固定用 0 号 node，避免触发注册中心自动分配
    app_config.id_worker.node = Some(0);
    setup_app_config(app_config.clone(), &None);
    robotech::app::setup_id_worker(app_config.id_worker.clone(), &None)
        .await
        .map_err(|error| anyhow!("初始化 ID 生成器失败：{error:?}"))?;
    robotech::db::setup_db_conn(app_config.db.clone(), &None)
        .await
        .map_err(|error| anyhow!("连接数据库失败：{error:?}"))?;
    let publish = args.apply || args.republish_snapshot;
    if !args.skip_snapshot && publish {
        robotech::redis::setup_redis_conn(app_config.redis.clone(), &None)
            .await
            .map_err(|error| anyhow!("连接 Redis 失败：{error:?}"))?;
    }

    // 代码路由比对已在上面（静态阶段之前）完成；那份清单与配置无关，不再重比。
    let db =
        robotech::db::get_db_conn().map_err(|error| anyhow!("获取数据库连接失败：{error:?}"))?;
    let now = wheel_rs::time_utils::now_ms() as i64;

    // dry-run 差异
    let dry = {
        let tx = db.begin().await?;
        let result = run_sync(
            &tx,
            &datasets,
            &group_names,
            now,
            false,
            args.only_app.as_deref(),
        )
        .await;
        tx.rollback().await.ok();
        result?
    };
    diff.created = dry.created;
    diff.modified = dry.modified;
    diff.deleted = dry.deleted;
    diff.notes = dry.notes;
    // 校验/代码差异保留上面的结果，再叠加同步阶段发现的冲突
    diff.conflicts.extend(dry.conflicts);

    print_diff(&diff, args.json)?;

    if diff.is_blocked() {
        if args.apply {
            bail!("存在冲突或代码有但数据未声明，拒绝写库");
        }
        eprintln!("dry-run 发现阻塞项；修复后才允许 --apply");
    }

    if args.apply {
        let tx = db.begin().await?;
        let applied = run_sync(
            &tx,
            &datasets,
            &group_names,
            now,
            true,
            args.only_app.as_deref(),
        )
        .await?;
        tx.commit().await?;
        println!(
            "已写入：新增 {} / 修改 {} / 删除 {}",
            applied.created.len(),
            applied.modified.len(),
            applied.deleted.len()
        );
    }

    // 快照：写文件随时可做；写 Redis 只在 `--apply` / `--republish-snapshot` 时做
    if args.snapshot_out.is_some() || (!args.skip_snapshot && publish) {
        let tx = db.begin().await?;
        let snapshot = build_snapshot(&tx, 0, now).await?;
        tx.rollback().await.ok();
        if let Some(path) = &args.snapshot_out {
            std::fs::write(path, serde_json::to_string_pretty(&snapshot)?)
                .with_context(|| format!("写出快照 {path} 失败"))?;
            println!("快照已写出：{path}（checksum={}）", snapshot.checksum);
        }
        if !args.skip_snapshot && publish {
            let prefix = app_config.auth.authz_key_prefix.clone();
            let ttl = app_config.auth.authz_snapshot_ttl_secs.max(1);
            publish_snapshot(snapshot, &prefix, ttl).await?;
            println!("已刷新 Redis 权限快照");
        } else {
            println!("dry-run：未写 Redis 快照（落库请加 --apply）");
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// 测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn app_row(code: &str, kind: i16) -> AppRow {
        AppRow {
            c: code.to_string(),
            n: code.to_string(),
            ct: 1,
            hu: None,
            ic: None,
            so: 100,
            en: true,
            k: kind,
            g: "001".to_string(),
        }
    }

    fn group_row() -> GroupRow {
        GroupRow {
            t: "001".to_string(),
            n: "平台管理".to_string(),
            rm: None,
            en: true,
        }
    }

    fn menu_row(app: &str, component: Option<&str>, reference: Option<&str>) -> MenuRow {
        MenuRow {
            a: app.to_string(),
            t: "001".to_string(),
            c: "entry".to_string(),
            n: "入口".to_string(),
            p: "/entry".to_string(),
            cp: component.map(str::to_string),
            lt: 1,
            ic: None,
            v: true,
            k: false,
            en: true,
            rm: None,
            r: reference.map(str::to_string),
        }
    }

    fn dataset(menus: Vec<MenuRow>, components: Option<PageComponents>) -> Dataset {
        Dataset {
            svc: "adm-svr".to_string(),
            apps: vec![app_row("adm", 1)],
            groups: vec![group_row()],
            perms: Vec::new(),
            routes: Vec::new(),
            whitelist: Vec::new(),
            menus,
            components,
        }
    }

    #[test]
    fn component_must_be_declared_by_the_shell() {
        let errors = validate(&[dataset(
            vec![menu_row("adm", Some("users"), None)],
            Some(PageComponents {
                app: "adm".to_string(),
                components: vec!["dashboard".to_string()],
            }),
        )]);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("页面组件不在承载壳的清单里")),
            "应报组件未登记，实际：{errors:?}"
        );
    }

    #[test]
    fn declared_component_passes() {
        let errors = validate(&[dataset(
            vec![menu_row("adm", Some("users"), None)],
            Some(PageComponents {
                app: "adm".to_string(),
                components: vec!["users".to_string()],
            }),
        )]);
        assert!(
            !errors
                .iter()
                .any(|error| error.contains("页面组件不在承载壳的清单里")),
            "组件已登记不该报错，实际：{errors:?}"
        );
    }

    /// 引用行的 component 是来源菜单的快照，由来源应用那一份清单负责，不在这里判。
    #[test]
    fn reference_row_skips_component_check() {
        let errors = validate(&[dataset(
            vec![menu_row("adm", Some("jobs"), Some("jobx/jobs"))],
            Some(PageComponents {
                app: "adm".to_string(),
                components: vec!["dashboard".to_string()],
            }),
        )]);
        assert!(
            !errors
                .iter()
                .any(|error| error.contains("页面组件不在承载壳的清单里")),
            "引用行不该被组件清单卡住，实际：{errors:?}"
        );
    }

    /// 来源必须是独立应用：把聚合应用的菜单引进来等于引用别人的拼装结果。
    #[test]
    fn reference_source_must_be_standalone() {
        let mut data = dataset(
            vec![
                menu_row("jobx2", Some("jobs"), None),
                menu_row("portal", Some("jobs"), Some("jobx2/entry")),
            ],
            None,
        );
        data.apps = vec![app_row("portal", 2), app_row("jobx2", 2)];
        let errors = validate(&[data]);
        assert!(
            errors.iter().any(|error| error.contains("不是独立应用")),
            "引用聚合应用的菜单应报冲突，实际：{errors:?}"
        );
    }

    /// 没有清单就完全不校验：老数据目录不该因为新增这条规则就跑不起来。
    #[test]
    fn missing_manifest_means_no_check() {
        let errors = validate(&[dataset(vec![menu_row("adm", Some("whatever"), None)], None)]);
        assert!(
            !errors.iter().any(|error| error.contains("页面组件")),
            "无清单时不该报组件问题，实际：{errors:?}"
        );
    }
}
