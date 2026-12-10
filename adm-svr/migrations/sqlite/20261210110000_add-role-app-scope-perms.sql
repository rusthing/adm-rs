-- 角色应用范围（adm_role_app_scope）权限点：主体分组 + 5 个操作 + 25 条精确 URN。
-- 新增 CRUD 路由来自 /adm/role-app-scope，权限数据以 data/*.jsonl 为准；
-- 本迁移保证全新库与已上线库都能立即按权限点授权，重复执行安全。
-- 权限点挂在三级主体分组 001003007（角色与授权下），与 data/perm.jsonl 对齐。
insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4046, '001003007', '角色应用范围', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4047, '001003007001', '新增', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007001');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4048, '001003007002', '修改', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007002');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4049, '001003007003', '删除', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007003');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4050, '001003007004', '查询', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007004');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 4051, '001003007005', '同步', null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm_group where tree_code = '001003007005');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 650, 4046, '角色应用范围', 'query', '查询角色应用范围', 10, null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm where id = 650);

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 651, 4046, '角色应用范围', 'add', '新增角色应用范围', 10, null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm where id = 651);

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 652, 4046, '角色应用范围', 'modify', '修改角色应用范围', 10, null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm where id = 652);

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 653, 4046, '角色应用范围', 'del', '删除角色应用范围', 10, null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm where id = 653);

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select 654, 4046, '角色应用范围', 'sync', '同步角色应用范围', 10, null, true, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_perm where id = 654);

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    653,
    'DELETE:/adm/role-app-scope',
    true,
    '删除角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/role-app-scope');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    654,
    'DELETE:/adm/role-app-scope/sync/{id}',
    true,
    '同步角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/role-app-scope/sync/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    653,
    'DELETE:/adm/role-app-scope/{id}',
    true,
    '删除角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/role-app-scope/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/count',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/count');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/ex/{id}',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/ex/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/list',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/list');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/list-ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/list-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/page',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/page');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/page-ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/page-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/ex/{id}',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/ex/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/list',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/list');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/list-ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/list-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/page',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/page');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/page-ex',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/page-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/search/{id}',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/search/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    650,
    'GET:/adm/role-app-scope/{id}',
    true,
    '查询角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/role-app-scope/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    651,
    'POST:/adm/role-app-scope',
    true,
    '新增角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/role-app-scope');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    651,
    'POST:/adm/role-app-scope/save',
    true,
    '新增角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/role-app-scope/save');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    654,
    'POST:/adm/role-app-scope/sync',
    true,
    '同步角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/role-app-scope/sync');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    651,
    'POST:/adm/role-app-scope/upsert',
    true,
    '新增角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/role-app-scope/upsert');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    652,
    'PUT:/adm/role-app-scope',
    true,
    '修改角色应用范围',
    0,
    1796200000000,
    0,
    1796200000000
where not exists (select 1 from adm_perm_urn where urn = 'PUT:/adm/role-app-scope');

-- 平台管理员 / 系统管理员 / 系统组默认能维护应用范围，避免 authz enforce 下新接口无人可用。
insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92401, 1, 650, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 1 and perm_id = 650);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92402, 1, 651, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 1 and perm_id = 651);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92403, 1, 652, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 1 and perm_id = 652);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92404, 1, 653, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 1 and perm_id = 653);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92405, 1, 654, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 1 and perm_id = 654);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92406, 2, 650, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 2 and perm_id = 650);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92407, 2, 651, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 2 and perm_id = 651);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92408, 2, 652, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 2 and perm_id = 652);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92409, 2, 653, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 2 and perm_id = 653);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92410, 2, 654, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 2 and perm_id = 654);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92411, 5, 650, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 5 and perm_id = 650);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92412, 5, 651, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 5 and perm_id = 651);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92413, 5, 652, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 5 and perm_id = 652);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92414, 5, 653, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 5 and perm_id = 653);

insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select 92415, 5, 654, 0, 1796200000000, 0, 1796200000000
where not exists (select 1 from adm_role_perm where role_id = 5 and perm_id = 654);
