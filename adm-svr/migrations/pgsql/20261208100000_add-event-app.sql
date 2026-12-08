-- 补齐 event（事件中心）的应用目录行。
--
-- 背景：事件中心把「报警中心只上报事件、消息中心只管模板与投递」之间那段生命周期
-- 接了过来（实例、确认 / 处理完成、超时提醒、静默、通知记录）。event-web 的静态站与
-- uiam 的联邦渲染器都已具备，但目录里没有这一行，uiam 桌面按目录渲染时就永远看不到
-- 它——内置清单只在目录拉取失败时兜底，不会和目录做并集。
--
-- code 必须与 uiam 的渲染器键一致（'event' → event-web/event-app），改 code 等于让它
-- 消失；home_url 同时是「联邦加载失败 → 独立打开」的出口。
-- kind 用默认的 1（独立应用）：它有自己的菜单树（事件实例 / 通知记录 / 静默规则）。
-- sort_order 取 45，排在 alarm(40) 与 dbz(50) 之间——桌面上紧跟着报警中心，符合
-- 「报警 → 事件 → 通知」的阅读顺序。

insert into adm_app (id, code, name, client_type, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_app),
    'event',
    '事件中心',
    1,
    '/event-web/',
    null,
    45,
    '事件实例、状态流转、通知记录与静默规则',
    true,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_app where code = 'event'
);
