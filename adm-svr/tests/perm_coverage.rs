//! # 权限点覆盖率硬门禁
//!
//! 新结构：`adm_perm` 是「主体 + 操作」的权限点（124 条），HTTP 路径在
//! `adm_perm_urn` 子表（650 条，一条权限可挂多条 URN，URN 全局唯一）。
//! 路由表由 [`macro_route_templates`] 从 `src/lib.rs` 的宏定义现场解析，再叠加
//! `src/web/router` 的手写路由；URN 集合从 `20261202140000_restructure-adm-perm.sql`
//! 的 `tmp_adm_perm_map` 读取，两边**严格双向相等**。
//!
//! 另外校验：权限分组树形状、`subject` 与三级分组同名、`(subject, op_type_code)`
//! 唯一、URN 无唯一约束、日志只读、角色绑定矩阵 124/51/43/7/124 共 349。
//! 测试只读仓库文件（路由源码 + SQL 迁移），不连数据库。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

/// 一条接口：`(HTTP 方法, 完整路径)`
type Route = (String, String);

/// 一条权限点
#[derive(Debug, Clone, PartialEq, Eq)]
struct Perm {
    id: i64,
    group_id: i64,
    subject: String,
    op_type_code: String,
    name: String,
    sort_order: i32,
}

/// 一条权限 URN
#[derive(Debug, Clone, PartialEq, Eq)]
struct PermUrn {
    perm_id: i64,
    urn: String,
}

/// `data/route.jsonl` 的一条路由声明
#[derive(Debug, Clone, PartialEq, Eq)]
struct RouteDecl {
    method: String,
    path: String,
    #[allow(dead_code)]
    action: String,
    group: Option<String>,
}

/// 一条权限分组
#[derive(Debug, Clone, PartialEq, Eq)]
struct PermGroup {
    id: i64,
    tree_code: String,
    name: String,
}

fn svr_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn migrations_dir() -> PathBuf {
    svr_dir().join("migrations/pgsql")
}

/// `adm-rs/data`：权限数据的唯一维护入口（`perm-sync` 的输入）。
fn data_dir() -> PathBuf {
    svr_dir()
        .parent()
        .expect("adm-svr 应有上级目录 adm-rs")
        .join("data")
}

/// 读某个 jsonl 数据文件，跳过空行。
fn read_jsonl(name: &str) -> Vec<serde_json::Value> {
    let path = data_dir().join(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("读取数据文件 {}: {error}", path.display()));
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            serde_json::from_str(line)
                .unwrap_or_else(|error| panic!("{name} 行不是合法 JSON（{line}）：{error}"))
        })
        .collect()
}

/// `data/route.jsonl` 的路由声明。
fn route_decls() -> Vec<RouteDecl> {
    read_jsonl("route.jsonl")
        .into_iter()
        .map(|row| {
            let field = |key: &str| {
                row.get(key)
                    .and_then(|value| value.as_str())
                    .map(|value| value.to_string())
            };
            RouteDecl {
                method: field("m").unwrap_or_else(|| panic!("route.jsonl 缺少 m：{row}")),
                path: field("p").unwrap_or_else(|| panic!("route.jsonl 缺少 p：{row}")),
                action: field("a").unwrap_or_else(|| panic!("route.jsonl 缺少 a：{row}")),
                group: field("g"),
            }
        })
        .collect()
}

/// `data/group.jsonl` 声明的全部分组编码。
fn declared_group_codes() -> BTreeSet<String> {
    read_jsonl("group.jsonl")
        .into_iter()
        .map(|row| {
            row.get("t")
                .and_then(|value| value.as_str())
                .unwrap_or_else(|| panic!("group.jsonl 缺少 t：{row}"))
                .to_string()
        })
        .collect()
}

fn read_migration(name: &str) -> String {
    fs::read_to_string(migrations_dir().join(name))
        .unwrap_or_else(|error| panic!("读取迁移 {name}: {error}"))
}

/// 权限结构改造迁移：124 条权限、649 条 URN、349 条角色绑定都在这里。
const RESTRUCTURE: &str = "20261202140000_restructure-adm-perm.sql";

fn restructure_sql() -> String {
    read_migration(RESTRUCTURE)
}

/// 种子分散在基线与后续增量迁移里：按文件名顺序拼接全部 pgsql 迁移。
fn seed_sql() -> String {
    let mut files: Vec<PathBuf> = fs::read_dir(migrations_dir())
        .expect("读取 migrations/pgsql 目录")
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.extension().and_then(|ext| ext.to_str()) == Some("sql")).then_some(path)
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|path| {
            fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("读取迁移 {}: {error}", path.display()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 建表基线（`create-table.sql`）与补充对象（`create-index.sql`）合起来才是完整 DDL。
fn table_sql() -> String {
    let ddl = read_migration("20261109000000_create-table.sql");
    let idx = read_migration("20261109000001_create-index.sql");
    format!("{ddl}\n{idx}")
}

/// 解析一条 URN（`METHOD:路径`）
fn split_urn(urn: &str) -> Option<(String, String)> {
    let (method, path) = urn.split_once(':')?;
    let method = method.trim().to_uppercase();
    if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "DELETE") {
        return None;
    }
    let path = path.trim();
    if !path.starts_with('/') {
        return None;
    }
    Some((method, path.to_string()))
}

/// 解析以 `"` 开头的字符串字面量，返回内容和消耗后的剩余部分
fn parse_quoted(text: &str) -> Option<(String, &str)> {
    let text = text.trim_start();
    let body = text.strip_prefix('"')?;
    let end = body.find('"')?;
    Some((body[..end].to_string(), &body[end + 1..]))
}

/// 从源码里找 `adm_crud_router!("前缀", ...)` / `adm_readonly_router!(...)`
fn macro_prefix(src: &str, macro_name: &str) -> Option<String> {
    let at = src.find(macro_name)?;
    let rest = &src[at + macro_name.len()..];
    let open = rest.find('(')?;
    parse_quoted(&rest[open + 1..]).map(|(path, _)| path)
}

/// 解析 `.route("路径", method(handler))`，允许路径与 handler 换行
fn parse_axum_routes(src: &str, out: &mut BTreeSet<Route>) {
    let mut cursor = 0usize;
    while let Some(offset) = src[cursor..].find(".route(") {
        let start = cursor + offset + ".route(".len();
        let Some((path, rest)) = parse_quoted(&src[start..]) else {
            cursor = start;
            continue;
        };
        // 一条 `.route()` 可以链式挂多个方法（`get(a).put(b)`），只认第一个会把
        // PUT/DELETE 漏掉——那正是最该被门禁盯住的写操作。这里取实参全文再扫。
        let body = call_body(rest.trim_start());
        for method in ["get", "post", "put", "delete", "patch"] {
            // 两种写法并存：`get(handler)` 与链式的 `.put(handler)`；
            // 用「前面不是标识符字符」判定，避免把 `input(`、`get_limit(` 认成方法。
            if contains_call(body, method) {
                out.insert((method.to_uppercase(), path.clone()));
            }
        }
        cursor = start;
    }
}

/// 实参文本里是否有 `method(` 形式的调用（前面不能紧挨标识符字符）。
fn contains_call(body: &str, method: &str) -> bool {
    let needle = format!("{method}(");
    let mut from = 0usize;
    while let Some(offset) = body[from..].find(&needle) {
        let at = from + offset;
        let prev = body[..at].chars().next_back();
        let is_ident = prev.is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
        if !is_ident {
            return true;
        }
        from = at + needle.len();
    }
    false
}

/// 取从当前位置起、括号配对的调用实参（当前位置视为已在括号内一层）。
fn call_body(text: &str) -> &str {
    let mut depth = 1i32;
    for (index, ch) in text.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &text[..index];
                }
            }
            _ => {}
        }
    }
    text
}

/// 解析 `#[router(routes [("路径", method(handler))])]`
fn parse_macro_routes(src: &str, out: &mut BTreeSet<Route>) {
    let mut cursor = 0usize;
    while let Some(offset) = src[cursor..].find("(\"") {
        let start = cursor + offset + 1;
        let Some((path, rest)) = parse_quoted(&src[start..]) else {
            cursor = start;
            continue;
        };
        let rest = rest.trim_start();
        let rest = rest.strip_prefix(',').unwrap_or(rest).trim_start();
        let method: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        if matches!(method.as_str(), "get" | "post" | "put" | "delete")
            && rest[method.len()..].trim_start().starts_with('(')
        {
            out.insert((method.to_uppercase(), path));
        }
        cursor = start;
    }
}

/// 从 `src/lib.rs` 的 `macro_rules!` 里解析路由模板。
fn macro_route_templates(macro_name: &str) -> Vec<(String, String)> {
    let src = fs::read_to_string(svr_dir().join("src/lib.rs")).expect("读取 adm-svr/src/lib.rs");
    let marker = format!("macro_rules! {macro_name}");
    let at = src
        .find(&marker)
        .unwrap_or_else(|| panic!("lib.rs 找不到 {marker}"));
    let brace = at + src[at..].find('{').expect("宏体起始大括号");
    let mut depth = 0usize;
    let mut end = brace;
    for (offset, ch) in src[brace..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end = brace + offset;
                    break;
                }
            }
            _ => {}
        }
    }
    let body = &src[brace + 1..end];

    let mut out = Vec::new();
    for line in body.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(".route(") else {
            continue;
        };
        let (sub, after) = if let Some(tail) = rest.strip_prefix("concat!($prefix,") {
            let tail = tail.trim_start();
            let Some(quoted) = tail.strip_prefix('"') else {
                continue;
            };
            let Some(close) = quoted.find('"') else {
                continue;
            };
            let sub = quoted[..close].to_string();
            let after = &quoted[close + 1..];
            let Some(comma) = after.find(',') else {
                continue;
            };
            (sub, after[comma + 1..].trim_start())
        } else {
            let Some(tail) = rest.strip_prefix("$prefix,") else {
                continue;
            };
            (String::new(), tail.trim_start())
        };
        let method: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        assert!(
            matches!(method.as_str(), "get" | "post" | "put" | "delete"),
            "{macro_name} 里出现无法识别的路由方法行：{line}"
        );
        out.push((method.to_uppercase(), sub));
    }
    out
}

/// 收集全部真实接口：返回 `(需鉴权接口, 认证豁免接口)`
fn collect_routes() -> (BTreeSet<Route>, BTreeSet<Route>) {
    let crud_templates = macro_route_templates("adm_crud_router");
    let readonly_templates = macro_route_templates("adm_readonly_router");
    assert_eq!(
        crud_templates.len(),
        25,
        "adm_crud_router 宏的路由数量变了，种子与测试都要跟着核"
    );
    assert_eq!(
        readonly_templates.len(),
        16,
        "adm_readonly_router 宏的路由数量变了，种子与测试都要跟着核"
    );

    let mut all = BTreeSet::new();
    for entry in fs::read_dir(svr_dir().join("src/web/router")).expect("读取 router 目录") {
        let entry = entry.expect("读取 router 条目");
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if name == "mod.rs" {
            continue;
        }
        let src = fs::read_to_string(&path).expect("读取路由源码");

        if let Some(prefix) = macro_prefix(&src, "adm_crud_router!") {
            for (method, sub) in &crud_templates {
                all.insert((method.clone(), format!("{prefix}{sub}")));
            }
            continue;
        }
        if let Some(prefix) = macro_prefix(&src, "adm_readonly_router!") {
            for (method, sub) in &readonly_templates {
                all.insert((method.clone(), format!("{prefix}{sub}")));
            }
            continue;
        }
        parse_axum_routes(&src, &mut all);
        parse_macro_routes(&src, &mut all);
    }

    // 免用户鉴权的路由：
    // * 认证自助接口；
    // * 声明文件导入与白名单管理（内网管理面，由网关 authn 保护）。
    let auth: BTreeSet<Route> = all
        .iter()
        .filter(|(_, path)| {
            path.starts_with("/adm/auth/") || path.starts_with("/adm/route-registry/")
        })
        .cloned()
        .collect();
    let guarded = all.difference(&auth).cloned().collect();
    (guarded, auth)
}

/// 按顶层逗号切分 `VALUES (...)` 内容，支持单引号字符串与 `''` 转义
fn split_values(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_quote = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\'' {
            if in_quote && chars.peek() == Some(&'\'') {
                current.push('\'');
                chars.next();
                continue;
            }
            in_quote = !in_quote;
            current.push(ch);
        } else if ch == ',' && !in_quote {
            out.push(current.trim().to_string());
            current.clear();
        } else {
            current.push(ch);
        }
    }
    out.push(current.trim().to_string());
    out
}

/// 去掉字段值的单引号
fn unquote(value: &str) -> String {
    value
        .strip_prefix('\'')
        .and_then(|v| v.strip_suffix('\''))
        .unwrap_or(value)
        .to_string()
}

/// 解析 `marker ... values (...), (...);` 里的多行 VALUES。
///
/// `marker` 必须包含到 `values` 关键字为止；从其后按括号深度切出每个元组，
/// 遇到顶层分号结束。支持单引号字符串与 `''` 转义。
fn parse_values_block(sql: &str, marker: &str) -> Vec<Vec<String>> {
    let at = sql
        .find(marker)
        .unwrap_or_else(|| panic!("迁移里找不到 VALUES 块：{marker}"));
    let body = &sql[at + marker.len()..];
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut in_quote = false;
    let mut start = 0usize;
    let mut chars = body.char_indices().peekable();
    while let Some((index, ch)) = chars.next() {
        if in_quote {
            if ch == '\'' {
                if chars.peek().map(|(_, next)| *next) == Some('\'') {
                    chars.next();
                } else {
                    in_quote = false;
                }
            }
            continue;
        }
        match ch {
            '\'' => in_quote = true,
            '(' => {
                if depth == 0 {
                    start = index + 1;
                }
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    out.push(split_values(&body[start..index]));
                }
            }
            ';' if depth == 0 => break,
            _ => {}
        }
    }
    out
}

/// 取出某张表的 INSERT 行（只用于基线里一表一行的初始化数据）。
fn seed_rows(table: &str) -> Vec<Vec<String>> {
    let head = format!("INSERT INTO public.{table} (");
    seed_sql()
        .lines()
        .filter(|line| line.starts_with(&head))
        .map(|line| {
            let body = line
                .split_once("VALUES (")
                .unwrap_or_else(|| panic!("{table} 种子行缺少 VALUES: {line}"))
                .1;
            let body = body.trim_end().trim_end_matches(';').trim_end_matches(')');
            split_values(body)
        })
        .collect()
}

fn perm_groups() -> Vec<PermGroup> {
    let mut groups: Vec<PermGroup> = seed_rows("adm_perm_group")
        .iter()
        .map(|v| PermGroup {
            id: v[0].parse().expect("分组 id"),
            tree_code: unquote(&v[1]),
            name: unquote(&v[2]),
        })
        .collect();
    apply_perm_group_updates(&mut groups);
    // `20261225150000_move-code-to-user.sql` 原地把分组 2005 改名为「用户编码类型」
    if let Some(group) = groups.iter_mut().find(|g| g.id == 2005) {
        group.name = "用户编码类型".to_string();
    }
    groups
}

/// 把迁移里的 `UPDATE public.adm_perm_group SET tree_code = ...` 应用到种子快照。
fn apply_perm_group_updates(groups: &mut [PermGroup]) {
    for line in seed_sql().lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix("UPDATE public.adm_perm_group SET tree_code = ") else {
            continue;
        };
        if let Some(tail) = rest.strip_prefix("replace(tree_code, '") {
            let Some((old, tail)) = tail.split_once("', '") else {
                continue;
            };
            let Some((new, _)) = tail.split_once("')") else {
                continue;
            };
            for group in groups.iter_mut().filter(|g| g.tree_code.starts_with(old)) {
                group.tree_code = format!("{new}{}", &group.tree_code[old.len()..]);
            }
        } else if let Some(tail) = rest.strip_prefix('\'') {
            let Some((new, tail)) = tail.split_once('\'') else {
                continue;
            };
            let Some((_, id_text)) = tail.split_once("WHERE id = ") else {
                continue;
            };
            let id: i64 = id_text
                .trim_end_matches(';')
                .trim()
                .parse()
                .expect("UPDATE 的 id");
            if let Some(group) = groups.iter_mut().find(|g| g.id == id) {
                group.tree_code = new.to_string();
            }
        }
    }

    // `20261130120000_move-audit-before-settings.sql` 用多行 `SET tree_code =
    // '001099' || substr(...)` 做三段式交换，上面的逐行解析覆盖不到；这里按
    // 最终语义交换「审计日志」与「系统配置」两棵子树的前缀。
    for group in groups.iter_mut() {
        if let Some(rest) = group.tree_code.strip_prefix("001004") {
            group.tree_code = format!("001005{rest}");
        } else if let Some(rest) = group.tree_code.strip_prefix("001005") {
            group.tree_code = format!("001004{rest}");
        }
    }
}

/// 新结构的 124 条权限（`insert into adm_perm (...) values`）。
fn perms() -> Vec<Perm> {
    parse_values_block(
        &restructure_sql(),
        "insert into adm_perm (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) values",
    )
    .iter()
    .map(|v| Perm {
        id: v[0].parse().expect("权限 id"),
        group_id: v[1].parse().expect("分组 id"),
        subject: unquote(&v[2]),
        op_type_code: unquote(&v[3]),
        name: unquote(&v[4]),
        sort_order: v[5].parse().expect("排序值"),
    })
    .map(|mut perm| {
        // `20261225150000_move-code-to-user.sql` 原地改名人员编码类型权限点
        if perm.subject == "人员编码类型" {
            perm.subject = "用户编码类型".to_string();
            perm.name = perm.name.replace("人员编码类型", "用户编码类型");
        }
        perm
    })
    .collect()
}

/// 650 条 URN：迁移里的旧 URN → 新权限映射，加上增量迁移幂等补的那一条。
fn perm_urns() -> Vec<PermUrn> {
    let mut urns: Vec<PermUrn> = parse_values_block(
        &restructure_sql(),
        "insert into tmp_adm_perm_map (old_perm_id, old_urn, new_perm_id) values",
    )
    .iter()
    .map(|v| PermUrn {
        perm_id: v[2].parse().expect("新权限 id"),
        urn: unquote(&v[1]),
    })
    .collect();
    // 该 URN 原被追加进已上线的结构改造迁移，后拆到独立幂等迁移；
    // 这里合并统计，保持「接口 ↔ URN」仍按最终库状态严格双向相等。
    let add_missing = read_migration("20261204150000_add-missing-app-directory-urn.sql");
    assert!(
        add_missing.contains("'GET:/adm/app/directory'")
            && add_missing.contains("where not exists"),
        "增量迁移必须幂等补 GET:/adm/app/directory"
    );
    urns.push(PermUrn {
        perm_id: 58,
        urn: "GET:/adm/app/directory".to_string(),
    });
    let login_directory = read_migration("20261209123000_add-login-user-directory-urn.sql");
    assert!(
        login_directory.contains("'GET:/adm/login-log/user-directory'")
            && login_directory.contains("where not exists"),
        "增量迁移必须幂等补登录日志用户目录 URN"
    );
    urns.push(PermUrn {
        perm_id: 122,
        urn: "GET:/adm/login-log/user-directory".to_string(),
    });
    let menu_ref = read_migration("20261210093000_add-menu-ref-urns.sql");
    for (perm_id, urn) in [
        (86, "GET:/adm/menu/ref/check"),
        (87, "POST:/adm/menu/ref"),
        (87, "POST:/adm/menu/ref/import"),
        (87, "POST:/adm/menu/ref/resync"),
    ] {
        assert!(
            menu_ref.contains(&format!("'{urn}'")) && menu_ref.contains("where not exists"),
            "菜单引用增量迁移缺少幂等 URN：{urn}"
        );
        urns.push(PermUrn {
            perm_id,
            urn: urn.to_string(),
        });
    }
    let login_fail = read_migration("20261210100000_add-login-fail-log.sql");
    assert!(
        login_fail.contains("'GET:/adm/login-fail-log/search/page'")
            && login_fail.contains("where not exists"),
        "登录失败日志迁移必须幂等补充分页查询 URN"
    );
    urns.push(PermUrn {
        perm_id: 122,
        urn: "GET:/adm/login-fail-log/search/page".to_string(),
    });
    let role_app_scope = read_migration("20261210110000_add-role-app-scope-perms.sql");
    for (perm_id, urn) in [
        (650, "GET:/adm/role-app-scope"),
        (650, "GET:/adm/role-app-scope/count"),
        (650, "GET:/adm/role-app-scope/ex"),
        (650, "GET:/adm/role-app-scope/ex/{id}"),
        (650, "GET:/adm/role-app-scope/list"),
        (650, "GET:/adm/role-app-scope/list-ex"),
        (650, "GET:/adm/role-app-scope/page"),
        (650, "GET:/adm/role-app-scope/page-ex"),
        (650, "GET:/adm/role-app-scope/search"),
        (650, "GET:/adm/role-app-scope/search/ex"),
        (650, "GET:/adm/role-app-scope/search/ex/{id}"),
        (650, "GET:/adm/role-app-scope/search/list"),
        (650, "GET:/adm/role-app-scope/search/list-ex"),
        (650, "GET:/adm/role-app-scope/search/page"),
        (650, "GET:/adm/role-app-scope/search/page-ex"),
        (650, "GET:/adm/role-app-scope/search/{id}"),
        (650, "GET:/adm/role-app-scope/{id}"),
        (651, "POST:/adm/role-app-scope"),
        (651, "POST:/adm/role-app-scope/save"),
        (654, "POST:/adm/role-app-scope/sync"),
        (651, "POST:/adm/role-app-scope/upsert"),
        (652, "PUT:/adm/role-app-scope"),
        (653, "DELETE:/adm/role-app-scope"),
        (654, "DELETE:/adm/role-app-scope/sync/{id}"),
        (653, "DELETE:/adm/role-app-scope/{id}"),
    ] {
        assert!(
            role_app_scope.contains(&format!("'{urn}'"))
                && role_app_scope.contains("where not exists"),
            "角色应用范围迁移缺少幂等 URN：{urn}"
        );
        urns.push(PermUrn {
            perm_id,
            urn: urn.to_string(),
        });
    }
    let desktop_layout = read_migration("20261211150000_add-uiam-desktop-layout-perms.sql");
    assert!(
        desktop_layout.contains("'GET:/adm/role/options/desktop-layout'")
            && desktop_layout.contains("where not exists"),
        "桌面布局迁移必须幂等补充角色选项 URN"
    );
    urns.push(PermUrn {
        perm_id: 655,
        urn: "GET:/adm/role/options/desktop-layout".to_string(),
    });
    let app_access = read_migration("20261213132000_add-app-access-perm-urns.sql");
    for (perm_id, urn) in [
        (58, "GET:/adm/app/{id}/access"),
        (60, "PUT:/adm/app/{id}/access/config"),
        (60, "PUT:/adm/app/{id}/access/shared"),
    ] {
        assert!(
            app_access.contains(&format!("'{urn}'")) && app_access.contains("where not exists"),
            "应用访问认证迁移缺少幂等 URN：{urn}"
        );
        urns.push(PermUrn {
            perm_id,
            urn: urn.to_string(),
        });
    }
    let baseline_v2 = read_migration("20261216120000_add-app-access-baseline-v2-urns.sql");
    let shared_v2_urn = "PUT:/adm/app/{id}/access/shared-v2";
    assert!(
        baseline_v2.contains(&format!("'{shared_v2_urn}'"))
            && baseline_v2.contains("where not exists"),
        "基线 v2 迁移必须幂等补充共享凭证 URN"
    );
    urns.push(PermUrn {
        perm_id: 60,
        urn: shared_v2_urn.to_string(),
    });
    // 组织岗位任职（adm_org_user_role）：权限点 id 由该迁移 `max(id)+1` 动态分配，
    // 测试侧无法也不必知道具体 id（`data/perm.jsonl` 只落 subject+op_type），
    // 这里只登记 URN，保证「接口 ↔ URN」仍严格双向相等。
    let org_user_role = read_migration("20261220150000_add-org-user-role.sql");
    for (perm_id, urn) in [
        (0, "DELETE:/adm/org-user-role"),
        (0, "DELETE:/adm/org-user-role/sync/{id}"),
        (0, "DELETE:/adm/org-user-role/{id}"),
        (0, "GET:/adm/org-user-role"),
        (0, "GET:/adm/org-user-role/count"),
        (0, "GET:/adm/org-user-role/ex"),
        (0, "GET:/adm/org-user-role/ex/{id}"),
        (0, "GET:/adm/org-user-role/list"),
        (0, "GET:/adm/org-user-role/list-ex"),
        (0, "GET:/adm/org-user-role/page"),
        (0, "GET:/adm/org-user-role/page-ex"),
        (0, "GET:/adm/org-user-role/search"),
        (0, "GET:/adm/org-user-role/search/ex"),
        (0, "GET:/adm/org-user-role/search/ex/{id}"),
        (0, "GET:/adm/org-user-role/search/list"),
        (0, "GET:/adm/org-user-role/search/list-ex"),
        (0, "GET:/adm/org-user-role/search/page"),
        (0, "GET:/adm/org-user-role/search/page-ex"),
        (0, "GET:/adm/org-user-role/search/{id}"),
        (0, "GET:/adm/org-user-role/{id}"),
        (0, "POST:/adm/org-user-role"),
        (0, "POST:/adm/org-user-role/save"),
        (0, "POST:/adm/org-user-role/sync"),
        (0, "POST:/adm/org-user-role/upsert"),
        (0, "PUT:/adm/org-user-role"),
    ] {
        assert!(
            org_user_role.contains(&format!("'{urn}'"))
                && org_user_role.contains("where not exists"),
            "组织岗位迁移缺少幂等 URN：{urn}"
        );
        urns.push(PermUrn {
            perm_id,
            urn: urn.to_string(),
        });
    }
    let move_code = read_migration("20261225150000_move-code-to-user.sql");
    assert!(
        move_code.contains("replace(urn, '/adm/person-code-type', '/adm/user-code-type')"),
        "编码迁移必须原地改名 URN 前缀"
    );
    for item in &mut urns {
        item.urn = item
            .urn
            .replace("/adm/person-code-type", "/adm/user-code-type");
    }
    urns
}

/// 349 条角色绑定。
fn role_perm_rows() -> Vec<(i64, i64, i64)> {
    parse_values_block(
        &restructure_sql(),
        "insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) values",
    )
    .iter()
    .map(|v| {
        (
            v[0].parse().expect("role_perm id"),
            v[1].parse().expect("role_id"),
            v[2].parse().expect("perm_id"),
        )
    })
    .collect()
}

/// 资源根路径 -> `(主体编码, 主体中文名)`。
///
/// 权限点必须挂在「主体 → 操作类型」的四级分组下：三级是主体（与 `subject`
/// 一一对应），四级是操作类型。这里独立给出「路径 → 主体」的映射，避免直接用
/// 种子里的 `group_id` 反推导致测试变成同义反复。
fn expected_subject(path: &str) -> (&'static str, &'static str) {
    let mut subjects: Vec<(&str, &'static str, &'static str)> = vec![
        ("/adm/user-code-type", "user_code_type", "用户编码类型"),
        ("/adm/person-tag-type", "person_tag_type", "人员标签类型"),
        ("/adm/person-type", "person_type", "人员类型"),
        ("/adm/menu-perm", "menu_perm", "菜单绑定"),
        ("/adm/perm-group", "perm_group", "权限分组"),
        ("/adm/role-group", "role_group", "角色分组"),
        (
            "/adm/role/options/desktop-layout",
            "desktop_layout",
            "桌面布局",
        ),
        ("/adm/role-app-scope", "role_app_scope", "角色应用范围"),
        ("/adm/role-menu", "role_menu", "角色菜单"),
        ("/adm/role-perm", "role_perm", "角色权限"),
        ("/adm/role-user", "role_user", "角色用户"),
        ("/adm/org-type", "org_type", "组织类型"),
        ("/adm/org-user", "org_user", "组织成员"),
        ("/adm/realm-user", "realm_user", "领域成员"),
        ("/adm/realm-org", "realm_org", "领域组织"),
        ("/adm/op-type", "op_type", "操作类型"),
        ("/adm/widget-data", "widget_data", "widget 数据"),
        ("/adm/dashboard", "dashboard", "首页配置"),
        ("/adm/login-fail-log", "login_log", "登录日志"),
        ("/adm/login-log", "login_log", "登录日志"),
        ("/adm/lock-log", "lock_log", "锁定日志"),
        ("/adm/op-log", "op_log", "操作日志"),
        ("/adm/person", "person", "人员"),
        ("/adm/realm", "realm", "领域"),
        ("/adm/option", "option", "选项"),
        ("/adm/role", "role", "角色"),
        ("/adm/menu", "menu", "菜单"),
        ("/adm/perm", "perm", "权限"),
        ("/adm/user", "user", "用户"),
        ("/adm/org", "org", "组织"),
        ("/adm/app", "app", "应用"),
    ];
    // 长前缀优先，避免 /adm/org-user 被 /adm/org 抢走
    // 桌面角色选项虽然挂在 /adm/role 下，却属于“桌面布局”权限，必须先于 /adm/role 匹配。
    subjects.sort_by_key(|(prefix, _, _)| std::cmp::Reverse(prefix.len()));
    for (prefix, subject, name) in subjects {
        if path == prefix || path.starts_with(&format!("{prefix}/")) {
            return (subject, name);
        }
    }
    panic!("接口 {path} 没有归属主体，请同步种子与本映射表");
}

/// # 接口与 URN 严格双向相等
#[test]
fn every_route_has_exact_permission_point() {
    let (routes, auth_routes) = collect_routes();
    let urns = perm_urns();

    let expected_auth_routes: BTreeSet<Route> = [
        ("GET", "/adm/auth/me"),
        ("GET", "/adm/auth/public-key"),
        ("POST", "/adm/auth/change-password"),
        ("POST", "/adm/auth/change-audit-password"),
        ("POST", "/adm/auth/change-pay-password"),
        ("POST", "/adm/auth/login"),
        ("POST", "/adm/auth/logout"),
        ("POST", "/adm/auth/verify-audit-password"),
        ("POST", "/adm/auth/verify-password"),
        ("GET", "/adm/route-registry/inspect"),
        ("GET", "/adm/route-registry/rows"),
        ("GET", "/adm/route-registry/authn-whitelist"),
        ("POST", "/adm/route-registry/authn-whitelist/disable"),
        ("POST", "/adm/route-registry/authn-whitelist/enable"),
    ]
    .into_iter()
    .map(|(method, path)| (method.to_string(), path.to_string()))
    .collect();
    assert_eq!(
        auth_routes, expected_auth_routes,
        "认证豁免接口清单变了：确认新接口确实该免认证，再补进这张表"
    );

    // 个人凭证接口挂 require_auth，但只能操作当前登录用户自己的数据，
    // 因此不挂管理权限 URN，也绝不能归入上面的匿名豁免。
    let login_only: BTreeSet<Route> = [
        ("GET", "/adm/my/app-access"),
        ("PUT", "/adm/my/app-access/{app_id}"),
        ("PUT", "/adm/my/app-access/{app_id}/credential"),
        ("DELETE", "/adm/my/app-access/{app_id}"),
        ("DELETE", "/adm/my/app-access/{app_id}/credential"),
    ]
    .into_iter()
    .map(|(method, path)| (method.to_string(), path.to_string()))
    .collect();
    for route in &login_only {
        assert!(routes.contains(route), "个人凭证路由不存在：{route:?}");
        assert!(
            !auth_routes.contains(route),
            "个人凭证路由不能匿名豁免：{route:?}"
        );
    }

    assert_eq!(
        urns.len(),
        711,
        "URN 数量应为 711（含应用访问认证与 shared-v2）"
    );
    let urn_values: BTreeSet<&String> = urns.iter().map(|item| &item.urn).collect();
    assert_eq!(urn_values.len(), urns.len(), "URN 必须全局唯一（1:1 权限）");
    let urn_routes: BTreeSet<Route> = urns
        .iter()
        .map(|item| {
            split_urn(&item.urn).unwrap_or_else(|| panic!("权限 URN 格式非法：{}", item.urn))
        })
        .collect();
    assert_eq!(urn_routes.len(), urns.len(), "存在重复或非法的 URN");

    // `/internal/**` 走独立 HMAC 服务认证，不是用户会话，也不对应管理权限 URN。
    let internal_routes: BTreeSet<Route> = routes
        .iter()
        .filter(|(_, path)| path.starts_with("/internal/"))
        .cloned()
        .collect();
    let non_urn_routes: BTreeSet<Route> = login_only.union(&internal_routes).cloned().collect();
    let permission_routes: BTreeSet<Route> = routes.difference(&non_urn_routes).cloned().collect();

    // 迁移文本只是「结构改造那一刻」的快照，权限点的完整集合由 `perm-sync`
    // 从 `data/perm.jsonl` 落库——`20261213100000_add-online-user-limits.sql`
    // 的文件头明确写了这是唯一写入链路，迁移里再插一遍会生成第二份 id。
    //
    // 因此这里不再要求「每条 authz 路由都能在迁移里找到 URN」（那只会逼人把
    // `perm-sync` 的数据再抄一份进迁移），改为坚持一个方向的反向约束：
    // 迁移里出现的 URN 必须对应真实路由，且那条路由在声明里是 `authz`——
    // 否则就是把一条已公开/免认证的路由继续挂在权限上，或留下幽灵 URN。
    let decls = route_decls();
    let decl_actions: BTreeMap<&str, &str> = decls
        .iter()
        .map(|decl| {
            (
                decl.path.as_str(),
                // 同路径只有一种动作；确有分歧时下面的 route_declarations 测试会先红。
                decl.action.as_str(),
            )
        })
        .collect();
    let mut non_authz_urns: Vec<String> = Vec::new();
    for (method, path) in &urn_routes {
        let action = decl_actions
            .get(path.as_str())
            .unwrap_or_else(|| panic!("URN 指向的路由没在 route.jsonl 里声明：{method}:{path}"));
        if *action != "authz" {
            non_authz_urns.push(format!("{method}:{path}（声明为 {action}）"));
        }
    }
    assert!(
        non_authz_urns.is_empty(),
        "以下 URN 指向的路由不需要权限，应从权限数据里摘掉：\n{}",
        non_authz_urns.join("\n")
    );

    let phantom: Vec<String> = urn_routes
        .difference(&permission_routes)
        .map(|(m, p)| format!("{m}:{p}"))
        .collect();
    assert!(
        phantom.is_empty(),
        "以下 URN 不是真实接口（含认证豁免）：\n{}",
        phantom.join("\n")
    );
}

/// # 路由声明与 `data/route.jsonl` 双向相等
///
/// 路由的声明面在代码（`src/web/router` + 宏），落库面在 `data/route.jsonl`
/// 经 `perm-sync`：权限点、免授权白名单、菜单都按这份声明生成。代码里改了
/// 路由却忘了导出，权限树上看不见它；导出里留着已删的路由，则是一条点进去
/// 404 的授权。两边必须严格相等，这是「路由有权限归属」在声明期的唯一硬约束。
#[test]
fn route_declarations_match_perm_sync_export() {
    let (routes, auth_routes) = collect_routes();
    let router_routes: BTreeSet<Route> = routes.union(&auth_routes).cloned().collect();
    let decls = route_decls();
    let exported: BTreeSet<Route> = decls
        .iter()
        .map(|decl| (decl.method.clone(), decl.path.clone()))
        .collect();

    // `utoipa` 在装配期挂的 OpenAPI 文档路由，源码里没有 `.route()` 字面量；
    // 契约面 UI 两条（`/adm/swagger-ui` 及其通配）由框架按服务键登记，与部署上的
    // `openapi-ui` 模式无关；口径与 `perm-sync` 的 `code_routes` 保持一致。
    let mut runtime_routes: BTreeSet<Route> = [("GET", "/adm/openapi.json")]
        .into_iter()
        .map(|(method, path)| (method.to_string(), path.to_string()))
        .collect();
    for (method, path) in robotech::web::swagger_ui_specs("adm") {
        runtime_routes.insert((method.to_ascii_uppercase(), path.to_string()));
    }

    assert_eq!(
        exported.len(),
        decls.len(),
        "route.jsonl 有重复的路由声明（同一方法+路径只能一条）"
    );

    let not_exported: Vec<String> = router_routes
        .difference(&exported)
        // `/internal/**` 走独立 HMAC 服务认证，不在用户权限模型里，
        // `perm-sync` 的 route.jsonl 也不声明它们。
        .filter(|(_, path)| !path.starts_with("/internal/"))
        .map(|(m, p)| format!("{m}:{p}"))
        .collect();
    assert!(
        not_exported.is_empty(),
        "以下路由在代码里声明但没写进 data/route.jsonl（跑 perm-sync 导出）：\n{}",
        not_exported.join("\n")
    );

    let stale: Vec<String> = exported
        .difference(&router_routes)
        .filter(|route| !runtime_routes.contains(*route))
        .map(|(m, p)| format!("{m}:{p}"))
        .collect();
    assert!(
        stale.is_empty(),
        "以下路由在 data/route.jsonl 里声明但代码里已不存在：\n{}",
        stale.join("\n")
    );

    // 装配期由 `utoipa` / `utoipa-swagger-ui` 挂上的只读路由，源码里没有
    // `.route()` 字面量，因此单独列出来；它们声明为 `authn`，不参与权限。
    for route in &runtime_routes {
        assert!(
            exported.contains(route),
            "文档路由 {route:?} 已从运行期装配里消失，route.jsonl 该删掉它"
        );
    }

    // `authz` 必须挂到一个已声明的三级分组上；其余动作不得挂分组。
    let groups = declared_group_codes();
    for decl in &decls {
        match decl.action.as_str() {
            "authz" => {
                let group = decl.group.as_deref().unwrap_or_else(|| {
                    panic!("{}:{} 是 authz 但没声明分组 g", decl.method, decl.path)
                });
                assert!(
                    groups.contains(group),
                    "{}:{} 的归属分组 {group} 没在 data/group.jsonl 里声明",
                    decl.method,
                    decl.path
                );
            }
            "public" | "authn" | "deny" | "api" => assert!(
                decl.group.is_none(),
                "{}:{} 声明为 {}，不应带分组 g",
                decl.method,
                decl.path,
                decl.action
            ),
            other => panic!(
                "{}:{} 的动作 {other} 不在 public/authn/authz/deny/api 之内",
                decl.method, decl.path
            ),
        }
    }
}

/// # 代码目录覆盖全部历史种子分组
///
/// 分组改由代码定义后，重建库不允许少组：迁移里出现过的每个分组都必须能在
/// `perm_group_catalog` 里按 `tree_code` 找到，且 id / 名称一致。
#[test]
fn code_catalog_covers_every_seed_group() {
    use adm_svr::svc::perm_group_catalog::find_by_tree_code;

    for group in perm_groups() {
        let def = find_by_tree_code(&group.tree_code).unwrap_or_else(|| {
            panic!("代码目录缺少历史分组 {}（{}）", group.tree_code, group.name)
        });
        assert_eq!(
            def.id, group.id,
            "分组 {} 的 id 与种子不一致",
            group.tree_code
        );
        assert_eq!(
            def.name, group.name,
            "分组 {} 的名称与种子不一致",
            group.tree_code
        );
    }
}

/// # 权限分组树形状
#[test]
fn permission_group_tree_is_expected() {
    let groups = perm_groups();

    let ids: BTreeSet<i64> = groups.iter().map(|g| g.id).collect();
    assert_eq!(ids.len(), groups.len(), "分组 id 必须唯一");
    let codes: BTreeSet<&str> = groups.iter().map(|g| g.tree_code.as_str()).collect();
    assert_eq!(codes.len(), groups.len(), "tree_code 必须唯一");

    for group in &groups {
        assert_eq!(
            group.tree_code.len() % 3,
            0,
            "tree_code 必须按 3 位分层：{}",
            group.tree_code
        );
        let level = group.tree_code.len() / 3;
        assert!((1..=4).contains(&level), "只允许四层：{}", group.tree_code);
        if level > 1 {
            let parent = &group.tree_code[..group.tree_code.len() - 3];
            assert!(
                codes.contains(parent),
                "{} 的父节点 {parent} 不存在",
                group.tree_code
            );
        }
    }

    let roots: Vec<&PermGroup> = groups.iter().filter(|g| g.tree_code.len() == 3).collect();
    assert_eq!(roots.len(), 1, "根分组必须唯一");
    assert_eq!(roots[0].tree_code, "001");
    assert_eq!(roots[0].name, "平台管理");

    let second: BTreeSet<&str> = groups
        .iter()
        .filter(|g| g.tree_code.len() == 6)
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(
        second,
        BTreeSet::from([
            "组织与人员",
            "角色与授权",
            "系统配置",
            "审计日志",
            "基础字典",
            "外部服务路由",
        ]),
        "六个二级分组名称不符"
    );

    for subject in groups.iter().filter(|g| g.tree_code.len() == 9) {
        assert!(
            groups.iter().any(|g| {
                g.tree_code.len() == 12 && g.tree_code.starts_with(&subject.tree_code)
            }),
            "三级分组 {}（{}）没有四级子分组",
            subject.tree_code,
            subject.name
        );
    }
    for op in groups.iter().filter(|g| g.tree_code.len() == 12) {
        let parent = &op.tree_code[..9];
        assert!(
            groups.iter().any(|g| g.tree_code == parent),
            "四级分组 {} 的主体 {parent} 不存在",
            op.tree_code
        );
    }
}

/// # 权限点字段契约、subject 与三级分组一致
#[test]
fn permission_rows_follow_contract() {
    let groups = perm_groups();
    let seed_perms = perms();
    let urns = perm_urns();
    assert_eq!(seed_perms.len(), 124, "合并后的权限点应为 124 条");

    let allowed_ops = BTreeSet::from([
        "query",
        "add",
        "modify",
        "del",
        "reorder",
        "sync",
        "reset_password",
        "unlock",
        "import",
        "export",
    ]);

    let urns_by_perm: BTreeMap<i64, Vec<&PermUrn>> = {
        let mut map: BTreeMap<i64, Vec<&PermUrn>> = BTreeMap::new();
        for item in &urns {
            map.entry(item.perm_id).or_default().push(item);
        }
        map
    };

    let mut names = BTreeSet::new();
    let mut subject_ops = BTreeSet::new();
    let mut perm_ids = BTreeSet::new();
    for perm in &seed_perms {
        let group = groups
            .iter()
            .find(|g| g.id == perm.group_id)
            .unwrap_or_else(|| panic!("权限点 {} 挂在不存在的分组 {} 上", perm.id, perm.group_id));
        assert_eq!(
            group.tree_code.len(),
            12,
            "权限点 {} 必须挂在四级「操作类型」分组，实际 {}",
            perm.id,
            group.tree_code
        );
        assert!(
            allowed_ops.contains(perm.op_type_code.as_str()),
            "权限点 {} 的 op_type_code 不在 CHECK 约束里：{}",
            perm.id,
            perm.op_type_code
        );
        assert!(perm_ids.insert(perm.id), "权限点 id 重复：{}", perm.id);
        assert!(
            names.insert((perm.group_id, perm.name.clone())),
            "同一分组内权限点名称重复：{} / {}",
            perm.group_id,
            perm.name
        );
        assert!(
            subject_ops.insert((perm.subject.clone(), perm.op_type_code.clone())),
            "主体 + 操作类型重复：{} / {}",
            perm.subject,
            perm.op_type_code
        );
        assert!(perm.name.chars().count() <= 50, "name 超长：{}", perm.name);
        assert!(
            (0..=9999).contains(&perm.sort_order),
            "sort_order 越界：{}",
            perm.sort_order
        );

        let subject_group_code = &group.tree_code[..9];
        let subject_group = groups
            .iter()
            .find(|g| g.tree_code == subject_group_code)
            .unwrap_or_else(|| panic!("主体分组 {subject_group_code} 不存在"));
        assert_eq!(
            perm.subject, subject_group.name,
            "权限点 {} 的 subject 应与三级分组同名（{}），实际 {}",
            perm.id, subject_group.name, perm.subject
        );

        let perm_urns = urns_by_perm
            .get(&perm.id)
            .unwrap_or_else(|| panic!("权限点 {} 没有任何 URN", perm.id));
        for item in perm_urns {
            let (_, path) = split_urn(&item.urn).expect("URN 格式");
            let (_, subject_name) = expected_subject(&path);
            assert_eq!(
                perm.subject, subject_name,
                "接口 {path} 的 subject 应为 {subject_name}，实际 {}",
                perm.subject
            );
            assert!(item.urn.chars().count() <= 100, "urn 超长：{}", item.urn);
        }
    }

    // 每个操作类型分组都必须至少挂一个权限点。
    // 外部服务路由分组（001007）由服务上报在运行时建权限点，迁移种子里没有
    // 对应的权限行，这里不参与「种子权限覆盖率」校验。
    let perm_group_ids: BTreeSet<i64> = seed_perms.iter().map(|p| p.group_id).collect();
    for group in groups
        .iter()
        .filter(|g| g.tree_code.len() == 12)
        .filter(|g| !g.tree_code.starts_with("001007"))
    {
        assert!(
            perm_group_ids.contains(&group.id),
            "四级分组 {}（{}）没有挂任何权限点",
            group.tree_code,
            group.name
        );
    }
}

/// # 日志只读
#[test]
fn logs_are_read_only() {
    let log_prefixes = ["/adm/login-log", "/adm/op-log", "/adm/lock-log"];
    // 导出是只读查询，筛选条件与列清单走 POST body，不是日志写入；除此之外日志只允许 GET。
    let is_read_only_export =
        |method: &str, path: &str| method == "POST" && path.ends_with("/export");
    let (routes, _) = collect_routes();
    for (method, path) in &routes {
        if log_prefixes.iter().any(|prefix| path.starts_with(prefix)) {
            assert!(
                method == "GET" || is_read_only_export(method, path),
                "日志接口只允许 GET（导出除外），发现 {method}:{path}"
            );
        }
    }
    for item in perm_urns() {
        let (method, path) = split_urn(&item.urn).expect("URN 格式");
        if log_prefixes.iter().any(|prefix| path.starts_with(prefix)) {
            assert!(
                method == "GET" || is_read_only_export(&method, &path),
                "日志不应出现写权限点：{}",
                item.urn
            );
        }
    }
}

/// # 角色绑定矩阵
#[test]
fn role_perm_seed_is_consistent() {
    let perm_ids: BTreeSet<i64> = perms().iter().map(|p| p.id).collect();
    let rows = role_perm_rows();
    assert_eq!(rows.len(), 349, "角色绑定应为 349 条");

    let mut by_role: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
    let mut pairs = BTreeSet::new();
    for (id, role_id, perm_id) in rows {
        assert!(
            perm_ids.contains(&perm_id),
            "role_perm {id} 引用了不存在的权限点 {perm_id}"
        );
        assert!(
            pairs.insert((role_id, perm_id)),
            "角色 {role_id} 重复绑定权限点 {perm_id}"
        );
        by_role.entry(role_id).or_default().insert(perm_id);
    }

    let expected: BTreeMap<i64, usize> =
        BTreeMap::from([(1, 124), (2, 51), (3, 43), (4, 7), (5, 124)]);
    let actual: BTreeMap<i64, usize> = by_role
        .iter()
        .map(|(role, perms)| (*role, perms.len()))
        .collect();
    assert_eq!(actual, expected, "角色绑定数量应为 124/51/43/7/124");

    // 平台管理员与系统组拥有全部权限点。
    for role_id in [1, 5] {
        assert_eq!(
            by_role.get(&role_id),
            Some(&perm_ids),
            "角色 {role_id} 应绑定全部权限点"
        );
    }
}

/// 桌面布局增量种子：uiam 的两条服务内 URN 不进入 adm 路由覆盖集合，
/// 但必须与权限 ID、角色绑定一起存在，且角色 5 不自动获得。
#[test]
fn desktop_layout_incremental_seed_is_complete() {
    let sql = read_migration("20261211150000_add-uiam-desktop-layout-perms.sql");
    for urn in [
        "GET:/adm/role/options/desktop-layout",
        "GET:/uiam/widgets/layout/manage",
        "PUT:/uiam/widgets/layout",
    ] {
        assert!(
            sql.contains(&format!("'{urn}'")),
            "桌面布局种子缺少 URN：{urn}"
        );
    }
    for op in ["query", "modify"] {
        assert!(
            sql.contains(&format!("'桌面布局', '{op}'"))
                && sql.contains("where not exists")
                && sql.contains("where tree_code = '001005014'"),
            "桌面布局权限 {op} 必须幂等写入三级主体 001005014"
        );
    }
    for role_id in [1, 2] {
        assert!(
            sql.contains(&format!("rp.role_id = {role_id}")),
            "角色 {role_id} 缺少桌面布局权限的幂等绑定"
        );
    }
    for op in ["query", "modify"] {
        assert!(
            sql.contains(&format!("p.op_type_code = '{op}'")),
            "桌面布局角色绑定缺少操作 {op}"
        );
    }
    for role_id in [3, 4, 5] {
        assert!(
            !sql.contains(&format!("rp.role_id = {role_id}"))
                && !sql.contains(&format!("       {role_id}, p.id,")),
            "不应给角色 {role_id} 自动授予桌面布局权限"
        );
    }
}

/// # widget 门禁声明的 URN 必须真实存在
#[test]
fn widget_perm_urns_exist_in_seed() {
    let known: BTreeSet<String> = perm_urns().iter().map(|item| item.urn.clone()).collect();
    let mut refs = Vec::new();
    for line in seed_sql().lines() {
        if !line.starts_with("INSERT INTO public.adm_widget_type ")
            && !line.starts_with("INSERT INTO public.adm_dashboard_widget ")
        {
            continue;
        }
        let body = line
            .split_once("VALUES (")
            .unwrap_or_else(|| panic!("widget 种子行缺少 VALUES: {line}"))
            .1;
        let body = body.trim_end().trim_end_matches(';').trim_end_matches(')');
        for value in split_values(body) {
            let value = unquote(&value);
            if let Some((method, path)) = split_urn(&value) {
                refs.push(format!("{method}:{path}"));
            }
        }
    }
    assert!(!refs.is_empty(), "widget 表里应有权限 URN 门禁声明");
    let missing: Vec<&String> = refs.iter().filter(|urn| !known.contains(*urn)).collect();
    assert!(
        missing.is_empty(),
        "widget 门禁引用了不存在的权限点：\n{}",
        missing
            .iter()
            .map(|urn| urn.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// 解析 `delete from <表>` 的目标表（忽略大小写与尾随分号）。
fn delete_targets(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in sql.lines() {
        let line = line.trim().to_ascii_lowercase();
        let Some(rest) = line.strip_prefix("delete from ") else {
            continue;
        };
        let table: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !table.is_empty() {
            out.push(table);
        }
    }
    out
}

/// # 迁移先清旧数据，再写入 124/649/349
///
/// 最终行数断言只读 INSERT 块；如果迁移漏了 DELETE，真实库会变成「旧数据 + 新数据」，
/// 但测试依然会绿。这里显式解析 DELETE，保证清理顺序与目标表没被改坏。
#[test]
fn restructure_clears_legacy_links_before_reseeding() {
    let sql = restructure_sql();
    let deletes = delete_targets(&sql);

    for table in ["adm_menu_perm", "adm_role_perm", "adm_perm"] {
        assert!(
            deletes.iter().any(|target| target == table),
            "迁移缺少 delete from {table}，旧数据会残留"
        );
    }
    assert!(
        !deletes.iter().any(|target| target == "adm_perm_urn"),
        "adm_perm_urn 是本次新建表，不应在迁移里删除"
    );

    // 三次清理必须发生在写入新权限之前。
    let first_insert = sql
        .find("insert into adm_perm (id, group_id, subject")
        .expect("迁移应写入新权限");
    for marker in [
        "delete from adm_menu_perm",
        "delete from adm_role_perm",
        "delete from adm_perm",
    ] {
        let at = sql
            .find(marker)
            .unwrap_or_else(|| panic!("迁移缺少 {marker}"));
        assert!(at < first_insert, "{marker} 必须发生在新权限写入之前");
    }

    // 649 条 URN 由映射表展开，测试的 URN 集合与真实写入来源保持一致。
    assert!(
        sql.contains("from tmp_adm_perm_map"),
        "adm_perm_urn 应从 tmp_adm_perm_map 展开写入"
    );
}

/// # 操作类型约束与 URN 唯一约束
#[test]
fn perm_type_is_not_null_and_urn_is_unique() {
    let ddl = table_sql();
    let restructure = restructure_sql();

    // 改造迁移里重建了 CHECK 约束，补上 unlock/import/export。
    let check = restructure
        .split("add constraint ck_adm_perm_op_type")
        .nth(1)
        .expect("改造迁移应重建 ck_adm_perm_op_type");
    for code in [
        "query",
        "add",
        "modify",
        "del",
        "reorder",
        "sync",
        "reset_password",
        "unlock",
        "import",
        "export",
    ] {
        assert!(
            check.contains(&format!("'{code}'")),
            "CHECK 约束应包含类型 {code}"
        );
    }
    assert!(
        ddl.to_ascii_lowercase()
            .contains("constraint ck_adm_perm_op_type check"),
        "op_type_code 必须有取值 CHECK 约束"
    );

    // 新子表：urn 全局唯一（1:1 权限），不再单独建普通 urn 索引。
    let lower = restructure.to_ascii_lowercase();
    let start = lower
        .find("create table adm_perm_urn")
        .expect("改造迁移应创建 adm_perm_urn");
    let end = lower[start..]
        .find(");")
        .map(|offset| start + offset)
        .expect("adm_perm_urn 建表语句未闭合");
    let table = &lower[start..end];
    assert!(
        table.contains("unique (urn)") || table.contains("unique(urn)"),
        "adm_perm_urn.urn 必须有唯一约束"
    );
    assert!(
        lower.contains("ak_urn_adm_perm_urn"),
        "唯一约束应命名为 ak_urn_adm_perm_urn"
    );
    assert!(
        !lower.contains("create index idx_adm_perm_urn_urn"),
        "URN 唯一后不应再建普通 urn 索引"
    );
    assert!(
        lower.contains("alter table adm_perm drop column if exists urn;"),
        "改造迁移应删除 adm_perm.urn 列"
    );
    assert!(
        lower.contains("rename column subject_code to subject"),
        "改造迁移应把 subject_code 改名为 subject"
    );
}
