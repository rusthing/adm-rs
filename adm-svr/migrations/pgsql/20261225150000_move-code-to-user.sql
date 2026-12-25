-- 用户编码：把「编码类型 + 编码」从人员档案（adm_person）移到用户账号（adm_user），
-- 编码类型字典 adm_person_code_type 整体改名为 adm_user_code_type（用户编码类型）。
--
-- 语义：
--   adm_user.code_type_id 关联 adm_user_code_type，code 是该账号在对应类型下的业务编号
--   （工号 / 学号 / 外协编号……）；(code_type_id, code) 唯一（AK）。
--   人员档案 adm_person 不再持有 code_type_id / code，也不再有指向编码类型的外键与唯一约束。
--
-- 存量数据：
--   1. 先把旧 adm_person 上有编码（或编码类型）的行全量备份到 adm_person_code_bak_20261225，
--      保留 person_id / code_type_id / code 与解析出的目标 user_id，供回溯与核对；
--   2. 目标用户按以下优先级解析：adm_user.person_id = adm_person.id（多账号取 id 最小的一个），
--      找不到再按 adm_user.id = adm_person.id 兜底；
--   3. code_type_id 保留原值（为空不猜测），只回填到编码列为空的用户；
--   4. 找不到对应用户的人员编码只留在备份表里，不丢数据也不强行造账号。
--
-- 元数据：
--   权限分组 2005、权限点 72~76、URN、路由登记、菜单 1006/1011 全部原地改名，
--   保留已有角色绑定（adm_role_perm / adm_role_menu）；不用删旧建新。
--   初始化密码配置里的 person_code / {personCode} 同步改为 user_code / {userCode}。

-- 1. 编码类型字典表改名，约束与索引同步对齐新模型
alter table adm_person_code_type rename to adm_user_code_type;

alter table adm_user_code_type
   rename constraint pk_adm_person_code_type to pk_adm_user_code_type;
alter table adm_user_code_type
   rename constraint ak_name_adm_person_code_type to ak_name_adm_user_code_type;
alter index adm_person_code_type_pk rename to adm_user_code_type_pk;

comment on table adm_user_code_type is
'用户编码类型
有工号、学号等';

-- 2. 备份旧人员编码并解析目标用户
create table if not exists adm_person_code_bak_20261225 (
    person_id    INT8        not null primary key,
    code_type_id INT8        null,
    code         VARCHAR(50) null,
    user_id      INT8        null
);

insert into adm_person_code_bak_20261225 (person_id, code_type_id, code, user_id)
select p.id,
       p.code_type_id,
       p.code,
       coalesce(
           (select min(u.id) from adm_user u where u.person_id = p.id),
           (select u.id from adm_user u where u.id = p.id)
       )
  from adm_person p
 where p.code is not null
    or p.code_type_id is not null
on conflict (person_id) do update
   set code_type_id = excluded.code_type_id,
       code = excluded.code,
       user_id = excluded.user_id;

-- 3. adm_user 增加编码类型与编码两列
alter table adm_user add column if not exists code_type_id INT8 null;
alter table adm_user add column if not exists code VARCHAR(50) null;

comment on column adm_user.code_type_id is
'用户编码类型 ID
关联 adm_user_code_type；为空表示该用户没有工号/学号';

comment on column adm_user.code is
'编码
工号、学号等业务编号，含义由 code_type_id 决定
(code_type_id, code) 唯一（AK）
@len 1..=50
@check is_code';

-- 4. 回填到用户账号（仅回填当前两列都为空的用户）
update adm_user u
   set code_type_id = b.code_type_id,
       code = b.code
  from adm_person_code_bak_20261225 b
 where b.user_id = u.id
   and u.code is null
   and u.code_type_id is null;

-- 5. 移除人员档案上的旧编码列、旧唯一约束、旧外键与旧外键索引
alter table adm_person
   drop constraint if exists fk_code_type_id__from__adm_person_code_type;
alter table adm_person
   drop constraint if exists ak_code_type_id_and_code_adm_person;
drop index if exists relationship_12_fk;

alter table adm_person drop column if exists code_type_id;
alter table adm_person drop column if exists code;

-- 6. 用户账号补齐唯一约束、外键与外键索引
alter table adm_user
   add constraint ak_code_type_id_and_code_adm_user unique (code_type_id, code);

create index if not exists relationship_12_fk on adm_user (code_type_id);

alter table adm_user
   add constraint fk_code_type_id__from__adm_user_code_type foreign key (code_type_id)
      references adm_user_code_type (id)
      on delete restrict on update restrict;

-- 7. 权限数据原地改名：分组 / 权限点 / URN / 路由登记
update adm_perm_group
   set name = '用户编码类型',
       remark = 'adm_user_code_type：用户编码类型字典',
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where id = 2005;

update adm_perm
   set subject = '用户编码类型',
       name = replace(name, '人员编码类型', '用户编码类型'),
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where group_id = 2005
   and subject = '人员编码类型';

update adm_perm_urn
   set urn = replace(urn, '/adm/person-code-type', '/adm/user-code-type'),
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where perm_id in (select id from adm_perm where group_id = 2005)
   and urn like '%/adm/person-code-type%';

update adm_route_registry
   set path_template = replace(path_template, '/adm/person-code-type', '/adm/user-code-type'),
       route_shape = replace(route_shape, '/adm/person-code-type', '/adm/user-code-type'),
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where path_template like '/adm/person-code-type%'
    or route_shape like '/adm/person-code-type%';

-- 8. 菜单改名：人员编码类型 → 用户编码类型，页面路径 /person-code-types → /user-code-types
update adm_menu
   set code = 'user-code-types',
       name = '用户编码类型',
       path = '/user-code-types',
       component = 'user-code-types',
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where app_id = 1
   and code = 'person-code-types';

update adm_menu
   set remark = replace(remark, '人员编码类型', '用户编码类型'),
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where remark like '%人员编码类型%';

-- 9. 初始化密码规则选项：旧 mode / 占位符迁移到新命名
update adm_option
   set value = 'user_code',
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where code = 'init_password_mode'
   and value = 'person_code';

update adm_option
   set value = replace(value, '{personCode}', '{userCode}'),
       update_ms = (extract(epoch from now()) * 1000)::bigint
 where code = 'init_password_template'
   and value like '%{personCode}%';