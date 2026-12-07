-- 把老 admin-web（柳化控股）登记成「外部应用」，让 uiam 桌面能直接打开它。
--
-- 为什么不是 kind = 1：老 admin-web 是平台之外的既有前端，页面、路由、菜单都在它
-- 自己那套里，adm 这边没有它的菜单树，也没有可引用的页面组件。硬算成独立应用，
-- 会让人以为可以在「菜单管理」里给它建树、在角色里给它授权。
--
-- 登录：admin-web 已经和 adm-web 一样接入单点登录 —— 它调用的 /adm-svr 链路认
-- adm_auth_token（同源 Cookie），用户在 uiam 登录后打开它不需要再登一次，用户数据
-- 也已经同步，不再以旧的 adm-svr 登录页作为入口。home_url 带 appSource=uiam 是
-- 告诉 admin-web「你在 uiam 外壳里」，它会隐藏自己的头部退出入口，把会话交给外壳。
--
-- 打开方式由 home_url 决定（见 uiam-web 的 apps/meta.ts）：站内路径 /admin-web/
-- 开在桌面窗口里的 iframe；将来要改成新标签页，把它换成完整 http(s) 地址即可，
-- 不需要发 uiam 的版。
--
-- 图标用 admin-web 自己的 min-logo.png，不另存一份到 uiam 的静态目录。

comment on column adm_app.kind is
'应用类型
1-独立应用（默认）：菜单树就是它的路由表，一棵树对应一个前端壳，页面组件在这一端注册
2-聚合应用：本身不产出页面组件，菜单由「引用其它应用的菜单」+「自定义内链/外链」拼装，
用户看到的是入口，点击后跳到入口所属的应用里去打开
3-外部应用：本平台之外的既有前端（如老 admin-web），没有 adm 菜单树，共享 adm 单点
登录会话（同源 adm_auth_token Cookie），不单独登录；桌面上只按 home_url 打开，站内
路径开窗口，完整 http(s) 地址开新标签页
@range 1..=3';

insert into adm_app (id, code, name, client_type, kind, home_url, icon, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms)
select
    (select coalesce(max(id), 0) + 1 from adm_app),
    'admin-web',
    '柳化控股',
    1,
    3,
    '/admin-web/?appSource=uiam',
    '/admin-web/img/min-logo.png',
    15,
    '老系统入口：生产、设备、能源等业务模块',
    true,
    0,
    (extract(epoch from now()) * 1000)::bigint,
    0,
    (extract(epoch from now()) * 1000)::bigint
where not exists (
    select 1 from adm_app where code = 'admin-web'
);