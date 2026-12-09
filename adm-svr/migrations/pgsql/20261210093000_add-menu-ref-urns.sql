-- 补齐聚合应用菜单引用接口的 4 个权限 URN。
-- 这些路由随 20261206150000_add-app-kind-and-menu-ref.sql 增加，但当时只登记了
-- data/route.jsonl，未写入 adm_perm_urn，导致权限覆盖测试和运行时鉴权缺少精确映射。
-- 归属现有菜单权限，不新增权限组、不调整菜单树：
--   86 查询：GET  /adm/menu/ref/check
--   87 新增：POST /adm/menu/ref、/adm/menu/ref/import、/adm/menu/ref/resync
--   （resync 沿用 perm-sync 已落库的菜单 POST 归类，不擅自改成 88）
-- 已由 perm-sync 或手工补过的 URN 跳过；迁移可重复执行。

-- 每条独立取当前最大 ID + 1，避免多行 insert ... select 在同一语句里
-- 共用 max(id) 导致主键冲突；URN 唯一约束同时保证重复执行安全。
insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    86,
    'GET:/adm/menu/ref/check',
    true,
    '菜单引用检查',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/menu/ref/check');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    87,
    'POST:/adm/menu/ref',
    true,
    '新增菜单引用',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/menu/ref');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    87,
    'POST:/adm/menu/ref/import',
    true,
    '导入菜单引用',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/menu/ref/import');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    87,
    'POST:/adm/menu/ref/resync',
    true,
    '重同步菜单引用',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/menu/ref/resync');
