-- 外部服务路由权限分组种子。
--
-- 这棵子树此前只由 `perm_group_catalog` 在运行时补齐，没有进入迁移种子；
-- 为了让「重建库」与代码目录、上报默认分组完全一致，这里把同一批分组
-- 固化进种子。`ON CONFLICT DO NOTHING` 兼容已在运行中由旧逻辑创建的库。
--
-- 结构与历史种子一致：根 001 平台管理 → 领域 001007 外部服务路由 →
-- 主体（认证 / 任务计划 / 任务记录 / 任务分组）→ 操作。
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4001, '001007', '外部服务路由', '外部服务（adm 认证 / jobx 任务调度）', true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4002, '001007001', '认证', 'adm_svr：登录、登出、口令与身份自助接口', true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4011, '001007001001', '新增', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4014, '001007001004', '查询', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4003, '001007002', '任务计划', 'jobx_svr：任务定义、手动触发与总览', true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4021, '001007002001', '新增', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4022, '001007002002', '修改', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4023, '001007002003', '删除', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4024, '001007002004', '查询', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4025, '001007002005', '同步', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4004, '001007003', '任务记录', 'jobx_svr：执行记录与 worker 领取', true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4031, '001007003001', '新增', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4032, '001007003002', '修改', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4033, '001007003003', '删除', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4034, '001007003004', '查询', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4035, '001007003005', '同步', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4005, '001007004', '任务分组', 'jobx_svr：任务分组树', true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4041, '001007004001', '新增', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4042, '001007004002', '修改', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4043, '001007004003', '删除', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4044, '001007004004', '查询', NULL, true, 0, 1796500000, 0, 1796500000);
INSERT INTO public.adm_perm_group (id, tree_code, name, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (4045, '001007004005', '同步', NULL, true, 0, 1796500000, 0, 1796500000)
ON CONFLICT DO NOTHING;
