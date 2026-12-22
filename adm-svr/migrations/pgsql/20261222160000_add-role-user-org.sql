-- 角色绑定支持指定组织范围：adm_role_user 增加可空 org_id。
--
-- 语义：
--   org_id 为空 = 全局角色绑定，角色在全部组织生效（沿用改造前的行为）
--   org_id 非空 = 该角色绑定仅在该组织及其子树内生效，多个绑定取并集
--
-- 唯一性：同一用户同一角色，全局绑定最多一个，同一组织绑定最多一个。
-- PostgreSQL 唯一约束对 NULL 不冲突，因此用两条部分唯一索引表达；
-- 索引名沿用 `ak_{列名_and_连接}_{表名}` 约定，与 DAO 的唯一键注册表对齐。
--
-- 存量行 org_id 保持为空，全部沿用全局绑定，行为与改造前一致。

alter table adm_role_user add column if not exists org_id INT8 null;

comment on table adm_role_user is
'角色用户
角色与用户的多对多授权关系；org_id 为空表示全局角色绑定（不限组织），非空表示该角色绑定仅在该组织及其子树内生效';

comment on column adm_role_user.user_id is
'用户 ID
关联 user；(user_id, role_id, org_id) 组合唯一：全局绑定最多一个（org_id IS NULL），同一组织绑定最多一个（org_id IS NOT NULL）';

comment on column adm_role_user.role_id is
'角色 ID
关联 role；(user_id, role_id, org_id) 组合唯一：全局绑定最多一个（org_id IS NULL），同一组织绑定最多一个（org_id IS NOT NULL）';

comment on column adm_role_user.org_id is
'组织 ID
关联 org；为空表示全局角色绑定（不限组织），非空表示该角色绑定仅在该组织及其子树内生效
@unique 同一用户同一角色：全局绑定最多一个（org_id IS NULL），同一组织绑定最多一个（org_id IS NOT NULL）';

-- 旧 AK (user_id, role_id) 改为部分唯一索引：全局绑定唯一
alter table adm_role_user drop constraint if exists ak_user_id_and_role_id_adm_role_user;

create unique index if not exists ak_user_id_and_role_id_adm_role_user
    on adm_role_user (user_id, role_id) where org_id is null;

-- 同一组织绑定唯一
create unique index if not exists ak_user_id_and_role_id_and_org_id_adm_role_user
    on adm_role_user (user_id, role_id, org_id) where org_id is not null;

create index if not exists role_user_org_FK on adm_role_user (org_id);

alter table adm_role_user drop constraint if exists fk_org_id__from__adm_org;
alter table adm_role_user
   add constraint fk_org_id__from__adm_org foreign key (org_id)
      references adm_org (id)
      on delete restrict on update restrict;
