-- 补充迁移：把其余 OA 岗位角色（「总经理」等）也迁入「岗位」分组。
--
-- 20261222090000_add-position-role-group.sql 只迁移了「部门主管」；线上「管理」分组里
-- 还有「总经理」（remark 以「OA 岗位」开头）这类岗位角色，留在权限角色分组里会导致：
--   * 组织岗位任职页的岗位下拉选不到（只列「岗位」分组下的启用角色）；
--   * 服务端写入校验拒绝（role_id 必须属于「岗位」分组）。
-- 这里把按名称 / 「OA 岗位」备注识别出的岗位角色统一迁入「岗位」根分组。
--
-- 可重复执行：目标分组已有同名角色时跳过，避免撞 (group_id, name) 唯一键；
-- 目标分组不存在时不做任何修改。

with position_group as (
    select id
      from adm_role_group
     where length(tree_code) = 3
       and name = '岗位'
     order by id
     limit 1
)
update adm_role r
   set group_id = pg.id,
       update_ms = 1797912000000
  from position_group pg
 where r.group_id <> pg.id
   and (
       r.name in ('部门主管', '总经理')
       or r.remark like 'OA 岗位%'
   )
   and not exists (
       select 1
         from adm_role r3
        where r3.group_id = pg.id
          and r3.name = r.name
   );
