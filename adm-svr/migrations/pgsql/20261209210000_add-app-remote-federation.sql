-- 应用目录：adm_app 增加联邦远程模块坐标
--
-- 背景：uiam 桌面的联邦应用（消息中心 / 报警中心 / 同步控制台 …）此前把 remote 名、
-- 导出模块、remoteEntry.js 地址写死在 uiam-web 的编译期清单里（vite.config.ts 的
-- federation.remotes + FederationApp.tsx 的 REMOTE_LOADERS）。新增一个联邦应用必须
-- 改 uiam 前端代码并重新构建发布，adm「应用管理」只能配 iframe / 新标签页这类入口。
--
-- 这三列把「联邦模块在哪、叫什么」交给 adm 定义：
--   · remote_name   —— 模块联邦的 remote 名，与子应用 vite.config 的 federation.name 一致
--   · remote_module —— 子应用 exposes 的模块名（如 msg-web/msg-app）
--   · remote_entry  —— remoteEntry.js 地址，站内路径或完整 http(s)
--
-- 三列全部可空、无默认值：留空表示「不是联邦应用」，uiam 按 home_url 开 iframe/新标签页；
-- 填了则按 module federation 在窗口里加载，React 单例共享、与内置面板一致。
-- 三者是同一件事的三个部分，uiam 侧要求要么全填、要么全空，部分填写按未配处理。
--
-- 存量 10 个联邦应用回填真实坐标，使 adm 应用管理与实际渲染一致；但 uiam 仍优先用
-- 编译期静态表加载这些 code（见 FederationApp.tsx），所以回填只影响后台展示与新客户端，
-- 不改变现有桌面行为。只有静态表里没有的新 code 才走运行时动态注册。

alter table adm_app add column if not exists remote_name VARCHAR(100) null;
alter table adm_app add column if not exists remote_module VARCHAR(100) null;
alter table adm_app add column if not exists remote_entry VARCHAR(200) null;

comment on column adm_app.remote_name is
'联邦远程模块名
与子应用 vite.config 的 federation.name 一致，如 msg-web / adm-web
与 remote_module / remote_entry 同生共死：三列全填才按联邦加载，否则按 home_url 打开
@len 0..=100';

comment on column adm_app.remote_module is
'联邦导出模块名
子应用 exposes 里的键，如 msg-app（完整 id 为 remote_name/remote_module）
@len 0..=100';

comment on column adm_app.remote_entry is
'联邦模块入口地址
remoteEntry.js 的站内路径（以 / 开头）或完整 http(s) 地址
生产同源前缀带 -rs 的按实际填（adm-rs-web / dtw-rs-web）
@len 0..=200';

-- 存量联邦应用回填：值与 uiam-web/vite.config.ts 的 remotes、FederationApp.tsx 的
-- REMOTE_LOADERS 一一对应，改一处要同步另一处，直到静态表被移除。
update adm_app set remote_name = 'syn-web',   remote_module = 'syn-app',   remote_entry = '/syn-web/remoteEntry.js'   where code = 'syn';
update adm_app set remote_name = 'msg-web',   remote_module = 'msg-app',   remote_entry = '/msg-web/remoteEntry.js'   where code = 'msg';
update adm_app set remote_name = 'alarm-web', remote_module = 'alarm-app', remote_entry = '/alarm-web/remoteEntry.js' where code = 'alarm';
update adm_app set remote_name = 'dbz-web',   remote_module = 'dbz-app',   remote_entry = '/dbz-web/remoteEntry.js'   where code = 'dbz';
update adm_app set remote_name = 'adm-web',   remote_module = 'adm-app',   remote_entry = '/adm-rs-web/remoteEntry.js' where code = 'adm';
update adm_app set remote_name = 'dtw-web',   remote_module = 'dtw-app',   remote_entry = '/dtw-rs-web/remoteEntry.js' where code = 'dtw';
update adm_app set remote_name = 'jobx-web',  remote_module = 'jobx-app',  remote_entry = '/jobx-web/remoteEntry.js'  where code = 'jobx';
update adm_app set remote_name = 'oss-web',   remote_module = 'oss-app',   remote_entry = '/oss-web/remoteEntry.js'   where code = 'oss';
update adm_app set remote_name = 'dcc-web',   remote_module = 'dcc-app',   remote_entry = '/dcc-web/remoteEntry.js'   where code = 'dcc';
update adm_app set remote_name = 'ieh-web',   remote_module = 'ieh-app',   remote_entry = '/ieh-web/remoteEntry.js'   where code = 'ieh';
