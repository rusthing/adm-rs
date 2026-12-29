-- 首页配置整体回收（2026-12-29）：各端首页改为前端写死，不再支持按角色 / 全局配置首页。
--
-- 背景：首页原本由 adm_dashboard / adm_dashboard_widget 与 widget 目录
--   （adm_widget_type / adm_widget_endpoint）驱动，并配套「首页配置」菜单、
--   4 个权限点（首页配置 查询/修改/删除 + widget 数据 查询）、8 条路由与
--   5 条免授权白名单。现在配置化整体删除：adm-web 首页按本端业务写死，
--   其它前端同样各自写死，配置表与相关种子/权限/路由/白名单一并回收。
--
-- 做法（全部语句幂等，新库执行也安全）：
--   1. 四张配置表与受影响的菜单 / 权限 / 分组 / 路由 / 白名单行先原样备份到
--      bak_20261229_*，再删除（先子后父），最后 drop 四张配置表；
--   2. 回退见 migrations/rollback/20261229_drop-dashboard-config-rollback.sql。

-- 1. 备份四张配置表
create table if not exists bak_20261229_adm_dashboard as table adm_dashboard;
create table if not exists bak_20261229_adm_dashboard_widget as table adm_dashboard_widget;
create table if not exists bak_20261229_adm_widget_type as table adm_widget_type;
create table if not exists bak_20261229_adm_widget_endpoint as table adm_widget_endpoint;

-- 2. 备份受影响的权限数据（菜单 / 权限点 / 分组 / 角色绑定 / URN）
create table if not exists bak_20261229_dashboard_menu as
select * from adm_menu where component = 'dashboard-config' or code = 'dashboard-config';
create table if not exists bak_20261229_dashboard_role_menu as
select * from adm_role_menu
 where menu_id in (select id from adm_menu where component = 'dashboard-config' or code = 'dashboard-config');
create table if not exists bak_20261229_dashboard_menu_perm as
select * from adm_menu_perm
 where menu_id in (select id from adm_menu where component = 'dashboard-config' or code = 'dashboard-config')
    or perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
create table if not exists bak_20261229_dashboard_perm as
select * from adm_perm where subject in ('首页配置', 'widget 数据');
create table if not exists bak_20261229_dashboard_perm_urn as
select * from adm_perm_urn where perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
create table if not exists bak_20261229_dashboard_role_perm as
select * from adm_role_perm where perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
create table if not exists bak_20261229_dashboard_perm_group as
select * from adm_perm_group
 where tree_code in ('001005003', '001005013')
    or tree_code like '001005003%'
    or tree_code like '001005013%'
    or id in (2022, 2023, 3118, 3119, 3120, 3121);

-- 3. 备份受影响的接口登记与白名单行
create table if not exists bak_20261229_dashboard_route_registry as
select * from adm_route_registry
 where path_template like '/adm/dashboard/%' or path_template = '/adm/widget-data/{endpoint}';
create table if not exists bak_20261229_dashboard_authn_whitelist as
select * from adm_authn_whitelist
 where url like '/adm/dashboard/%' or url = '/adm/widget-data/{endpoint}';

-- 4. 删除首页配置菜单与角色菜单绑定
delete from adm_role_menu
 where menu_id in (select id from adm_menu where component = 'dashboard-config' or code = 'dashboard-config');
delete from adm_menu_perm
 where menu_id in (select id from adm_menu where component = 'dashboard-config' or code = 'dashboard-config');
delete from adm_menu
 where component = 'dashboard-config' or code = 'dashboard-config';

-- 5. 删除首页配置 / widget 数据权限点及其所有绑定（先子表后主表）
delete from adm_role_perm where perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
delete from adm_menu_perm where perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
delete from adm_perm_urn where perm_id in (select id from adm_perm where subject in ('首页配置', 'widget 数据'));
delete from adm_perm where subject in ('首页配置', 'widget 数据');

-- 6. 删除权限分组：三级主体（001005003 首页配置 / 001005013 widget 数据）连同四级操作类型
delete from adm_perm_group
 where tree_code in ('001005003', '001005013')
    or tree_code like '001005003%'
    or tree_code like '001005013%'
    or id in (2022, 2023, 3118, 3119, 3120, 3121);

-- 7. 删除路由登记与免授权白名单
delete from adm_route_registry
 where path_template like '/adm/dashboard/%' or path_template = '/adm/widget-data/{endpoint}';
delete from adm_authn_whitelist
 where url like '/adm/dashboard/%' or url = '/adm/widget-data/{endpoint}';

-- 8. 配置表先子后父
drop table if exists adm_dashboard_widget;
drop table if exists adm_widget_endpoint;
drop table if exists adm_widget_type;
drop table if exists adm_dashboard;