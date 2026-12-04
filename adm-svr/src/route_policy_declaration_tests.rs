//! 声明文件与 adm 真实注册路由的一致性校验。
//!
//! 必须放在 lib 内部：集成测试链接不到 lib 的 `ROUTE_SPEC_SLICE`（链接器会把
//! 未引用的目标文件丢掉），只有同一编译单元才能拿到真实的 686 条路由。
//! CI 依赖这些测试阻止「代码有但未声明」「声明了但代码没有」。

use robotech::web::route_policy::parse_and_validate;

const POLICY_YAML: &str = include_str!("../config/route-policies/adm-svr.yaml");

#[test]
fn 声明文件完整覆盖_adm_全部路由() {
    let specs = robotech::web::collect_route_specs();
    assert!(
        specs.len() > 600,
        "应收集到 adm 的全部路由，实际 {}",
        specs.len()
    );
    let (file, validation) = parse_and_validate(POLICY_YAML, &specs).expect("声明文件应可解析");

    assert_eq!(file.service, "adm-svr");
    assert!(
        validation.errors.is_empty(),
        "声明错误: {:?}",
        validation.errors
    );
    assert!(
        validation.code_only.is_empty(),
        "代码里有但没声明: {:?}",
        validation.code_only
    );
    assert!(
        validation.file_only.is_empty(),
        "声明了但代码里没有: {:?}",
        validation.file_only
    );
    assert!(validation.importable());
}

#[test]
fn 免授权白名单都有理由且只允许精确_url() {
    let specs = robotech::web::collect_route_specs();
    let (file, validation) = parse_and_validate(POLICY_YAML, &specs).expect("声明文件应可解析");
    assert!(
        !file.authn_whitelist.is_empty(),
        "首页统计/字典下拉/应用目录应通过白名单过渡"
    );
    assert!(
        file.authn_whitelist
            .iter()
            .all(|rule| !rule.reason.trim().is_empty()),
        "免授权条目必须写理由"
    );
    assert!(
        file.authn_whitelist
            .iter()
            .all(|rule| !rule.path.contains('{') && !rule.path.contains('*')),
        "白名单只允许无参数的精确 URL"
    );
    assert!(
        validation.errors.is_empty(),
        "白名单格式错误: {:?}",
        validation.errors
    );
}

#[test]
fn 每条_authz_路由的分组都能在目录里解析() {
    use crate::svc::op_type_for;
    use crate::svc::perm_group_catalog::resolve_leaf;

    let specs = robotech::web::collect_route_specs();
    let (file, _) = parse_and_validate(POLICY_YAML, &specs).expect("声明文件应可解析");
    for route in &file.routes {
        if route.access_policy != robotech::web::route_policy::AccessPolicy::Authz {
            continue;
        }
        let group = route
            .group
            .as_deref()
            .unwrap_or_else(|| panic!("{} {} 是 authz 路由但没有分组", route.method, route.path));
        let segments: Vec<String> = group.split('/').map(str::to_string).collect();
        let op_type = op_type_for(&route.method, &route.path);
        assert!(
            resolve_leaf(&segments, op_type).is_some(),
            "{} {} 的分组 `{group}` 不在 adm 分组目录内",
            route.method,
            route.path
        );
    }
}

#[test]
fn 认证入口是_public_或_authn_而不是_authz() {
    let specs = robotech::web::collect_route_specs();
    let (file, _) = parse_and_validate(POLICY_YAML, &specs).expect("声明文件应可解析");
    let by_path = |path: &str| {
        file.routes
            .iter()
            .find(|route| route.path == path)
            .unwrap_or_else(|| panic!("缺少认证路由声明: {path}"))
    };
    assert_eq!(
        by_path("/adm/auth/login").access_policy,
        robotech::web::route_policy::AccessPolicy::Public
    );
    assert_eq!(
        by_path("/adm/auth/me").access_policy,
        robotech::web::route_policy::AccessPolicy::Authn
    );
    assert_eq!(
        by_path("/adm/route-registry/import").access_policy,
        robotech::web::route_policy::AccessPolicy::Authn
    );
}
