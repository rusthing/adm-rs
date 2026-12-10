-- 应用目录：adm_app 增加联邦远程模块坐标（与 pgsql 版同义，MySQL 方言）
--
-- remote_name / remote_module / remote_entry 三列全填才按联邦加载，否则按 home_url 打开。
-- 存量 10 个联邦应用回填真实坐标，值与 uiam-web/vite.config.ts 的 remotes 对应。

alter table adm_app
    add column remote_name VARCHAR(100) null comment '联邦远程模块名，与子应用 federation.name 一致，如 msg-web',
    add column remote_module VARCHAR(100) null comment '联邦导出模块名，如 msg-app（完整 id 为 remote_name/remote_module）',
    add column remote_entry VARCHAR(200) null comment '联邦模块入口 remoteEntry.js 地址，站内路径或完整 http(s)';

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
