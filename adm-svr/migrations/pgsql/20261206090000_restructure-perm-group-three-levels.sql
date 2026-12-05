-- 权限分组改为三层：权限点从第四级“操作叶子”重指到第三级“主体分组”，
-- 然后停用 141 个操作叶子（只停用，不物理删除）。
--
-- 顺序不能反：adm_perm.group_id 的外键 fk_group_id__from__adm_perm_group
-- 是 ON DELETE RESTRICT，并且权限点必须先在第三级分组上落位，叶子才允许停用。
-- 本迁移可重复执行：重指只命中仍挂在叶子上的行，停用是幂等的。

-- 1) 重指：把每一条仍挂在 12 位 tree_code 叶子上的权限点，指到其 9 位父分组。
update adm_perm p
   set group_id   = parent.id,
       updater_id = 0,
       update_ms  = (extract(epoch from now()) * 1000)::bigint
  from adm_perm_group leaf
  join adm_perm_group parent
    on parent.tree_code = left(leaf.tree_code, length(leaf.tree_code) - 3)
 where p.group_id = leaf.id
   and length(leaf.tree_code) = 12;

-- 2) 安全闸门：重指后若仍有权限点挂在叶子上，立即中止，绝不继续停用。
do $$
begin
    if exists (
        select 1
          from adm_perm p
          join adm_perm_group g on g.id = p.group_id
         where length(g.tree_code) = 12
    ) then
        raise exception '仍有权限点挂在第四级操作叶子上，分组迁移中止';
    end if;
end $$;

-- 3) 停用全部操作叶子（历史 141 个）。enabled=false 仅观察，不删除。
update adm_perm_group
   set enabled    = false,
       updater_id = 0,
       update_ms  = (extract(epoch from now()) * 1000)::bigint
 where length(tree_code) = 12;

-- 4) 名称回填为中文：仅处理仍是“主体-操作码”的历史名字。
--    与 perm-sync 的命名规则保持一致；已改过的名字不覆盖。
update adm_perm p
   set name       = case p.op_type_code
                        when 'reset_password' then '重置' || p.subject || '口令'
                        when 'unlock'         then '解锁' || p.subject
                        when 'add'            then '新增' || p.subject
                        when 'modify'         then '修改' || p.subject
                        when 'del'            then '删除' || p.subject
                        when 'query'          then '查询' || p.subject
                        when 'sync'           then '同步' || p.subject
                        when 'reorder'        then '排序' || p.subject
                        when 'import'         then '导入' || p.subject
                        when 'export'         then '导出' || p.subject
                        else p.subject || '-' || p.op_type_code
                    end,
       updater_id = 0,
       update_ms  = (extract(epoch from now()) * 1000)::bigint
 where p.name = p.subject || '-' || p.op_type_code;
