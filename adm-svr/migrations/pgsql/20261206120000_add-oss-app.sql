-- 补齐 oss（对象存储）的应用目录行。
--
-- 背景：20261204112430 把 uiam 桌面原来编译期写死的应用搬进 adm_app 时漏了 oss，
-- oss-web 静态站与 uiam 的联邦渲染器都已上线，但目录里没有这一行，uiam 桌面按目录
-- 渲染时就永远看不到它（内置清单只在目录拉取失败时兜底，不会和目录做并集）。
--
-- code 必须与 uiam 的渲染器键一致（'oss' → oss-web/oss-app），改 code 等于让它消失；
-- sort_order 取 105，排在 jobx(100) 之后、api(110) 之前。

insert into adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_app),
    'oss',
    '对象存储',
    1,
    '/oss-web/',
    null,
    105,
    '存储桶、文件引用与上传下载',
    true,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_app where code = 'oss'
);