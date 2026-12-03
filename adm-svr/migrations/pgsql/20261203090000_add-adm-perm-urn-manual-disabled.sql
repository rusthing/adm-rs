-- 逐 URN 的停用来源标记：区分人工停用与路由对账自动停用
-- 生成日期：2026-12-03
-- 语义：manual_disabled = true 时，服务重新上报同一路由不得自动把 enabled 改回 true，
--       只能由管理员在权限编辑页人工启用；自动停用（stale 对账）保持 false，可随上报恢复。
alter table adm_perm_urn
    add column manual_disabled bool not null default false;

comment on column adm_perm_urn.manual_disabled is
'是否人工停用
true 时服务路由上报不得自动恢复 enabled；只能人工再启用';
