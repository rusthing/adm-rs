-- 手工回滚：仅在迁移 20261229100000_drop-dashboard-config.sql 已执行、且
-- bak_20261229_* 备份表仍存在时使用；执行前请确认 adm-svr 已回退到支持首页配置的版本。
--
-- 该脚本把「首页配置」回收迁移删掉的数据原样放回：
--   1. 重建四张配置表（结构按模型 DDL，数据来自备份）；
--   2. 恢复首页配置菜单、权限分组、权限点、URN、角色绑定；
--   3. 恢复路由登记与免授权白名单行。
-- 全部按备份表恢复，不重新造种子；备份表不存在时对应 insert 会直接报错中止。

begin;

-- 1. 重建四张配置表（先父后子）
create table if not exists adm_widget_type (
   id                   INT8                 not null,
   code                 VARCHAR(32)          not null,
   name                 VARCHAR(64)          not null,
   default_service      VARCHAR(32)          not null,
   default_endpoint     VARCHAR(64)          not null,
   description          VARCHAR(255)         null,
   default_params       TEXT                 null,
   default_perm_urn     VARCHAR(128)         null,
   default_scope_aware  BOOL                 not null default false,
   sort_order           INT4                 not null default 0,
   enabled              BOOL                 not null default true,
   creater_id           INT8                 not null default 0,
   create_ms            INT8                 not null default 0,
   updater_id           INT8                 not null default 0,
   update_ms            INT8                 not null default 0,
   constraint PK_ADM_WIDGET_TYPE primary key (id),
   constraint AK_CODE_ADM_WIDGET_TYPE unique (code)
);

create table if not exists adm_widget_endpoint (
   id                   INT8                 not null,
   service              VARCHAR(32)          not null,
   endpoint             VARCHAR(64)          not null,
   name                 VARCHAR(64)          not null,
   method               VARCHAR(8)           not null default 'POST',
   params_hint          VARCHAR(255)         null,
   enabled              BOOL                 not null default true,
   note                 VARCHAR(255)         null,
   sort_order           INT4                 not null default 0,
   creater_id           INT8                 not null default 0,
   create_ms            INT8                 not null default 0,
   updater_id           INT8                 not null default 0,
   update_ms            INT8                 not null default 0,
   constraint PK_ADM_WIDGET_ENDPOINT primary key (id),
   constraint AK_SERVICE_AND_ENDPOINT_ADM_WIDGET_ENDPOINT unique (service, endpoint)
);

create table if not exists adm_dashboard (
   id                   INT8                 not null,
   role_id              INT8                 null,
   name                 VARCHAR(64)          not null,
   remark               VARCHAR(255)         null,
   enabled              BOOL                 not null default true,
   creater_id           INT8                 not null default 0,
   create_ms            INT8                 not null default 0,
   updater_id           INT8                 not null default 0,
   update_ms            INT8                 not null default 0,
   constraint PK_ADM_DASHBOARD primary key (id)
);

create table if not exists adm_dashboard_widget (
   id                   INT8                 not null,
   dashboard_id         INT8                 not null,
   widget_type          VARCHAR(32)          not null,
   title                VARCHAR(64)          not null,
   service              VARCHAR(32)          not null,
   endpoint             VARCHAR(64)          not null,
   params               TEXT                 null,
   perm_urn             VARCHAR(128)         null,
   scope_aware          BOOL                 not null default false,
   sort_order           INT4                 not null default 0,
   enabled              BOOL                 not null default true,
   creater_id           INT8                 not null default 0,
   create_ms            INT8                 not null default 0,
   updater_id           INT8                 not null default 0,
   update_ms            INT8                 not null default 0,
   constraint PK_ADM_DASHBOARD_WIDGET primary key (id)
);

create index if not exists dashboard_role_FK on adm_dashboard (role_id);
create index if not exists Relationship_34_FK on adm_dashboard_widget (dashboard_id);
create index if not exists Relationship_35_FK on adm_dashboard_widget (widget_type);

alter table adm_dashboard
   add constraint fk_role_id__from__adm_role foreign key (role_id)
      references adm_role (id) on delete restrict on update restrict;
alter table adm_dashboard_widget
   add constraint fk_dashboard_id__from__adm_dashboard foreign key (dashboard_id)
      references adm_dashboard (id) on delete restrict on update restrict;
alter table adm_dashboard_widget
   add constraint fk_widget_type__from__adm_widget_type foreign key (widget_type)
      references adm_widget_type (code) on delete restrict on update restrict;

insert into adm_widget_type select * from bak_20261229_adm_widget_type;
insert into adm_widget_endpoint select * from bak_20261229_adm_widget_endpoint;
insert into adm_dashboard select * from bak_20261229_adm_dashboard;
insert into adm_dashboard_widget select * from bak_20261229_adm_dashboard_widget;

-- 2. 恢复菜单 / 权限分组 / 权限点 / URN / 角色绑定
insert into adm_menu select * from bak_20261229_dashboard_menu;
insert into adm_role_menu select * from bak_20261229_dashboard_role_menu;
insert into adm_perm_group select * from bak_20261229_dashboard_perm_group;
insert into adm_perm select * from bak_20261229_dashboard_perm;
insert into adm_perm_urn select * from bak_20261229_dashboard_perm_urn;
insert into adm_role_perm select * from bak_20261229_dashboard_role_perm;
insert into adm_menu_perm select * from bak_20261229_dashboard_menu_perm;

-- 3. 恢复路由登记与免授权白名单
insert into adm_route_registry select * from bak_20261229_dashboard_route_registry;
insert into adm_authn_whitelist select * from bak_20261229_dashboard_authn_whitelist;

commit;
