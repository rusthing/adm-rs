-- 幂等补齐 GET:/adm/app/directory 的权限 URN。
-- 背景：该种子行曾被追加进已上线的 20261202140000 迁移，历史迁移不得再改；
-- 本迁移独立承载，已存在（手工补插或重复执行）则跳过。
insert into adm_perm_urn (id, perm_id, urn, enabled, remark, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_perm_urn),
    58,
    'GET:/adm/app/directory',
    true,
    '应用目录',
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_perm_urn where urn = 'GET:/adm/app/directory'
);
