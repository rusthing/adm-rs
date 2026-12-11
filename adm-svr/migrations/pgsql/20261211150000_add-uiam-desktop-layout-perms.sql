-- uiam 默认/角色桌面布局管理权限。
--
-- 个人桌面仍只要求登录；拥有“桌面布局/query”的角色可以读取默认/角色布局和
-- 最小角色选项，拥有“桌面布局/modify”的角色可以保存布局。初始授予角色 1、2，
-- 不授予角色 3、4、5，也不修改任何菜单或现有角色绑定。
--
-- 本迁移独立于历史权限结构迁移，可在全新库与已上线库重复执行。
-- 权限点按 20261206090000 后的三层模型直接挂在三级主体分组。

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001005014', '桌面布局', 'uiam 默认与角色桌面布局', true,
       0, 1796918400000, 0, 1796918400000
where not exists (select 1 from adm_perm_group where tree_code = '001005014');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001005014'),
       '桌面布局', 'query', '查询桌面布局', 10, null, true,
       0, 1796918400000, 0, 1796918400000
where not exists (select 1 from adm_perm where subject = '桌面布局' and op_type_code = 'query');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001005014'),
       '桌面布局', 'modify', '修改桌面布局', 20, null, true,
       0, 1796918400000, 0, 1796918400000
where not exists (select 1 from adm_perm where subject = '桌面布局' and op_type_code = 'modify');

-- adm 角色选项：只给桌面布局编辑器提供 id/name，不要求完整角色查询权限。
insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '桌面布局' and op_type_code = 'query'),
       'GET:/adm/role/options/desktop-layout', true, '桌面布局角色选项',
       0, 1796918400000, 0, 1796918400000
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/role/options/desktop-layout'
);

-- 以下两条 uiam URN 同时用于 /adm/auth/me 与 uiam-svr 服务内鉴权。
-- 刻意不写入 adm_route_registry：uiam 尚未全量接入网关权限注册，不能只登记
-- 少量 /uiam 路由而让网关把其余 uiam 接口视为“未受控”。
insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '桌面布局' and op_type_code = 'query'),
       'GET:/uiam/widgets/layout/manage', true, '读取默认/角色桌面布局',
       0, 1796918400000, 0, 1796918400000
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/uiam/widgets/layout/manage'
);

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '桌面布局' and op_type_code = 'modify'),
       'PUT:/uiam/widgets/layout', true, '保存默认/角色桌面布局',
       0, 1796918400000, 0, 1796918400000
where not exists (
    select 1 from adm_perm_urn where urn = 'PUT:/uiam/widgets/layout'
);

-- 角色 1、2：查询 + 修改。按 (role_id, perm_id) 幂等，不覆盖后续人工授权调整。
insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1796918400000, 0, 1796918400000
from adm_perm p
where p.subject = '桌面布局' and p.op_type_code = 'query'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1796918400000, 0, 1796918400000
from adm_perm p
where p.subject = '桌面布局' and p.op_type_code = 'modify'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1796918400000, 0, 1796918400000
from adm_perm p
where p.subject = '桌面布局' and p.op_type_code = 'query'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1796918400000, 0, 1796918400000
from adm_perm p
where p.subject = '桌面布局' and p.op_type_code = 'modify'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);
