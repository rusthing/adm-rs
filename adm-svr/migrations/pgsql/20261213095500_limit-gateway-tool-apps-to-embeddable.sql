-- 收敛网关工具应用的首批范围。
--
-- 20261213090000 一次登记了 10 个入口。上线前通过真实响应确认：
-- - Adminer 返回 X-Frame-Options: deny，桌面窗口的 iframe 会被浏览器拒绝；
-- - Redis Insight 的 RI_PROXY_PATH=/redisweb，静态资源使用 /redisweb/... 绝对路径，
--   与网关现有 /redis-web + StripPrefix 的入口不一致，直接嵌入会白屏。
--
-- 这两项待打开方式或网关路径单独处理后再登记。本迁移只移除它们及平台管理员的
-- 默认授权，不影响其余 8 个入口，也不删除任何工具自身的数据或配置。
-- 已有人工授权若指向这两个应用，也随应用入口一并移除，避免留下不可见的孤立范围。

begin;

delete from adm_role_app_scope
where app_id in (
    select id from adm_app where code in ('adminer', 'redis-web')
);

delete from adm_app
where code in ('adminer', 'redis-web');

commit;
