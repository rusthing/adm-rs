-- 组织岗位任职（adm_org_user_role）：某人在某组织担任某岗位。
--
-- 为什么需要这张表：
--   * `adm_role_user` 只有 (user_id, role_id)，没有组织维度；
--   * `adm_role_org_scope` 只有 (role_id, org_id)，没有把人绑到具体组织。
-- 两者 join 出来是「任何持有该角色的人 × 范围内任何组织」，无法表达
-- 「财务部主管只审财务部」。OA 审批人的口径是「这个组织的这个岗位由谁在任」，
-- 必须把 组织 × 人 × 岗位 绑成一个三元组。
--
-- 同时补权限点：四级主体分组 001002005「组织岗位」下的 5 个操作，
-- 以及 25 条与 `/adm/org-user-role` 路由一一对应的精确 URN。
--
-- 权限点 id 一律 `max(id)+1` 动态分配、按 (subject, op_type_code) 幂等命中，
-- 不写死固定 id：本仓已有多个增量迁移各自写死 650 之类的 id，全新库上会互相
-- 撞车并靠 `on conflict do nothing` 静默丢行，这里不再增加同类隐患。
-- 迁移可重复执行。

create table if not exists adm_org_user_role (
    id         bigint not null,
    org_id     bigint not null,
    user_id    bigint not null,
    role_id    bigint not null,
    creater_id bigint not null,
    create_ms  bigint not null,
    updater_id bigint not null,
    update_ms  bigint not null,
    constraint pk_adm_org_user_role primary key (id),
    constraint adm_org_user_role_pk unique (id),
    constraint ak_org_id_and_user_id_and_role_id_adm_org_user_role
        unique (org_id, user_id, role_id),
    constraint fk_org_id__from__adm_org foreign key (org_id)
        references adm_org (id) on update restrict on delete restrict,
    constraint fk_user_id__from__adm_user foreign key (user_id)
        references adm_user (id) on update restrict on delete restrict,
    constraint fk_role_id__from__adm_role foreign key (role_id)
        references adm_role (id) on update restrict on delete restrict
);

create index if not exists ie1_adm_org_user_role on adm_org_user_role (org_id);
create index if not exists ie2_adm_org_user_role on adm_org_user_role (user_id);
create index if not exists ie3_adm_org_user_role on adm_org_user_role (role_id);

comment on table adm_org_user_role is '组织岗位任职：某人在某组织担任某岗位';
comment on column adm_org_user_role.org_id is '组织 ID，(org_id, user_id, role_id) 唯一';
comment on column adm_org_user_role.user_id is '用户 ID，(org_id, user_id, role_id) 唯一';
comment on column adm_org_user_role.role_id is '岗位（角色）ID，(org_id, user_id, role_id) 唯一';

-- ---------- 权限分组：001002005 组织岗位 ----------

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005', '组织岗位', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005001', '新增', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005001');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005002', '修改', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005002');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005003', '删除', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005003');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005004', '查询', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005004');

insert into adm_perm_group
    (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_group),
       '001002005005', '同步', null, true, 0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_group where tree_code = '001002005005');

-- ---------- 权限点 ----------

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002005'),
       '组织岗位', 'query', '查询组织岗位', 10, null, true,
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm where subject = '组织岗位' and op_type_code = 'query');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002005'),
       '组织岗位', 'add', '新增组织岗位', 10, null, true,
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm where subject = '组织岗位' and op_type_code = 'add');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002005'),
       '组织岗位', 'modify', '修改组织岗位', 10, null, true,
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm where subject = '组织岗位' and op_type_code = 'modify');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002005'),
       '组织岗位', 'del', '删除组织岗位', 10, null, true,
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm where subject = '组织岗位' and op_type_code = 'del');

insert into adm_perm
    (id, group_id, subject, op_type_code, name, sort_order, remark, enabled,
     creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm),
       (select id from adm_perm_group where tree_code = '001002005'),
       '组织岗位', 'sync', '同步组织岗位', 10, null, true,
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm where subject = '组织岗位' and op_type_code = 'sync');

-- ---------- 精确 URN（与路由一一对应） ----------

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'del'),
       'DELETE:/adm/org-user-role', true, '删除组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/org-user-role');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'sync'),
       'DELETE:/adm/org-user-role/sync/{id}', true, '同步组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/org-user-role/sync/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'del'),
       'DELETE:/adm/org-user-role/{id}', true, '删除组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'DELETE:/adm/org-user-role/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/count', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/count');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/ex/{id}', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/ex/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/list', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/list');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/list-ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/list-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/page', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/page');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/page-ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/page-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/ex/{id}', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/ex/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/list', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/list');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/list-ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/list-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/page', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/page');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/page-ex', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/page-ex');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/search/{id}', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/search/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'query'),
       'GET:/adm/org-user-role/{id}', true, '查询组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'GET:/adm/org-user-role/{id}');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'add'),
       'POST:/adm/org-user-role', true, '新增组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/org-user-role');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'add'),
       'POST:/adm/org-user-role/save', true, '新增组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/org-user-role/save');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'sync'),
       'POST:/adm/org-user-role/sync', true, '同步组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/org-user-role/sync');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'add'),
       'POST:/adm/org-user-role/upsert', true, '新增组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'POST:/adm/org-user-role/upsert');

insert into adm_perm_urn
    (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_perm_urn),
       (select id from adm_perm where subject = '组织岗位' and op_type_code = 'modify'),
       'PUT:/adm/org-user-role', true, '修改组织岗位',
       0, 1797868800000, 0, 1797868800000
where not exists (select 1 from adm_perm_urn where urn = 'PUT:/adm/org-user-role');

-- ---------- 角色绑定：平台管理员 / 系统管理员 / 系统组默认可维护 ----------

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'query'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'add'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'modify'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'del'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       1, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'sync'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 1 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'query'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'add'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'modify'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'del'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       2, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'sync'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 2 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       5, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'query'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 5 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       5, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'add'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 5 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       5, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'modify'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 5 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       5, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'del'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 5 and rp.perm_id = p.id
);

insert into adm_role_perm
    (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) + 1 from adm_role_perm),
       5, p.id, 0, 1797868800000, 0, 1797868800000
from adm_perm p
where p.subject = '组织岗位' and p.op_type_code = 'sync'
  and not exists (
    select 1 from adm_role_perm rp where rp.role_id = 5 and rp.perm_id = p.id
);

-- ---------- 一次性承接旧模型的样例数据 ----------
--
-- 旧解析口径是 `adm_role_user`（谁持有角色）× `adm_role_org_scope`（角色作用于哪些
-- 组织）两张表 join。切换事实源后，旧表里已经成对的组合若不过渡，现存流程会立刻
-- 找不到审批人，因此这里把「旧口径下本来就成立的组合」复制一份进来。
--
-- 只做一次搬运，不保留双读：旧两张表从此不参与主管解析，避免两个事实源长期分叉。
-- 真正的部门主管仍须按「组织 × 人 × 岗位」维护，这里的行只保证切换当天不断流。
insert into adm_org_user_role
    (id, org_id, user_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_org_user_role)
         + row_number() over (order by s.org_id, ru.user_id, s.role_id),
       s.org_id, ru.user_id, s.role_id, 0, 1797868800000, 0, 1797868800000
from adm_role_org_scope s
join adm_role_user ru on ru.role_id = s.role_id
join adm_org o on o.id = s.org_id and o.enabled = true
join adm_user u on u.id = ru.user_id and u.enabled = true
where not exists (
    select 1 from adm_org_user_role t
     where t.org_id = s.org_id and t.user_id = ru.user_id and t.role_id = s.role_id
);
