-- 手工回滚：仅在迁移 20261202140000 已执行、且备份表存在时使用
--
-- 禁止直接 psql 执行本文件：请使用同目录 20261202_rollback-adm-perm.sh。
-- 该脚本会先探测运行中 adm 的快照结构；只要仍在返回 schemaVersion（新二进制），
-- 就直接拒绝执行，避免「只回库、不回程序」导致新二进制读到旧表结构。
--
-- 执行前请确认：bak_20261202_adm_perm / bak_20261202_adm_role_perm / bak_20261202_adm_menu_perm 存在
-- 该脚本会删除新权限、恢复旧 adm_perm（含 urn）与旧角色/菜单绑定
begin;

-- 1) 清掉新数据（先子表后主表）
delete from adm_role_perm;
delete from adm_menu_perm;
delete from adm_perm_urn;
delete from adm_perm;

-- 2) 去掉新唯一约束，subject 改回 subject_code
alter table adm_perm drop constraint if exists AK_SUBJECT_AND_OP_ADM_PERM;
alter table adm_perm rename column subject to subject_code;

-- 3) 恢复旧 adm_perm（显式列，避免列顺序变化）
alter table adm_perm add column urn varchar(100);
insert into adm_perm (
  id, group_id, subject_code, op_type_code, name, urn, sort_order, remark,
  enabled, creater_id, create_ms, updater_id, update_ms
)
select
  id, group_id, subject_code, op_type_code, name, urn, sort_order, remark,
  enabled, creater_id, create_ms, updater_id, update_ms
from bak_20261202_adm_perm;

alter table adm_perm alter column urn set not null;
alter table adm_perm add constraint AK_URN_ADM_PERM unique (urn);

-- 4) 恢复旧角色绑定与菜单按钮绑定
insert into adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms
from bak_20261202_adm_role_perm;

insert into adm_menu_perm (id, menu_id, perm_id, creater_id, create_ms, updater_id, update_ms)
select id, menu_id, perm_id, creater_id, create_ms, updater_id, update_ms
from bak_20261202_adm_menu_perm;

-- 5) 恢复路由注册表指针（有该表时）
do $do$ begin
  if to_regclass('public.bak_20261202_adm_route_registry') is not null
     and to_regclass('public.adm_route_registry') is not null then
    execute $sql$
      update adm_route_registry rr
      set perm_id = b.perm_id
      from bak_20261202_adm_route_registry b
      where b.id = rr.id
    $sql$;
  end if;
end $do$;

-- 6) 删除新子表，只回收本次迁移实际新增的分组/操作类型（bak_..._added_id 记录了插入的 ID）
drop table adm_perm_urn;
delete from adm_op_type t
using bak_20261202_adm_added_id a
where a.kind = 'op_type' and t.id = a.id;
delete from adm_perm_group g
using bak_20261202_adm_added_id a
where a.kind = 'perm_group' and g.id = a.id;
drop table if exists bak_20261202_adm_added_id;

-- 7) 校验后再删除备份表；先保留，确认无误后手工执行：
-- drop table bak_20261202_adm_perm;
-- drop table bak_20261202_adm_role_perm;
-- drop table bak_20261202_adm_menu_perm;
-- drop table if exists bak_20261202_adm_route_registry;

commit;

-- 回滚后核对：
-- select count(*) from adm_perm;          -- 期望回到 555/608
-- select count(*) from adm_role_perm;    -- 期望回到 1596/...
-- select count(*) from adm_menu_perm;    -- 期望 0
-- select count(*) from adm_role_menu;    -- 期望 74
