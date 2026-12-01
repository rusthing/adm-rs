-- 补齐框架生成的 /count 与 DELETE /sync/{id} 权限点
--
-- `adm_crud_router!` 里这两条路由是随框架 `#[router(crud)]` 一起加的，但种子一直
-- 没跟上，导致 `perm_coverage` 的「接口与权限点严格双向相等」门禁长红。影响不止
-- 测试：权限配置界面里根本没有「数量查询」和「同步删除」这两项，平台管理员
-- 无法把「只读的统计接口」和「CDC 删除入口」单独授予或收回，只能连列表查询一起给。
--
-- 命名与排序对齐 20261123120000 / 20261128140000 里 person_type、person_tag_type 的
-- 既有写法：数量查询挂在「查询」四级分组、同步删除挂在「同步」四级分组。
--
-- 平台管理员（1）与系统组（5）按既有约定绑定全部权限点，其余角色不自动授予。

-- adm_perm
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (608, 3104, 'app', 'query', '数量查询', 'GET:/adm/app/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (609, 3106, 'app', 'sync', '同步删除', 'DELETE:/adm/app/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (610, 3062, 'menu', 'query', '数量查询', 'GET:/adm/menu/count', 180, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (611, 3064, 'menu', 'sync', '同步删除', 'DELETE:/adm/menu/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (612, 3068, 'menu_perm', 'query', '数量查询', 'GET:/adm/menu-perm/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (613, 3069, 'menu_perm', 'sync', '同步删除', 'DELETE:/adm/menu-perm/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (614, 3110, 'op_type', 'query', '数量查询', 'GET:/adm/op-type/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (615, 3112, 'op_type', 'sync', '同步删除', 'DELETE:/adm/op-type/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (616, 3116, 'option', 'query', '数量查询', 'GET:/adm/option/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (617, 3117, 'option', 'sync', '同步删除', 'DELETE:/adm/option/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (618, 3004, 'org', 'query', '数量查询', 'GET:/adm/org/count', 180, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (619, 3006, 'org', 'sync', '同步删除', 'DELETE:/adm/org/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (620, 3010, 'org_type', 'query', '数量查询', 'GET:/adm/org-type/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (621, 3012, 'org_type', 'sync', '同步删除', 'DELETE:/adm/org-type/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (622, 3016, 'org_user', 'query', '数量查询', 'GET:/adm/org-user/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (623, 3017, 'org_user', 'sync', '同步删除', 'DELETE:/adm/org-user/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (624, 3056, 'perm', 'query', '数量查询', 'GET:/adm/perm/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (625, 3058, 'perm', 'sync', '同步删除', 'DELETE:/adm/perm/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (626, 3050, 'perm_group', 'query', '数量查询', 'GET:/adm/perm-group/count', 180, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (627, 3052, 'perm_group', 'sync', '同步删除', 'DELETE:/adm/perm-group/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (628, 3021, 'person', 'query', '数量查询', 'GET:/adm/person/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (629, 3022, 'person', 'sync', '同步删除', 'DELETE:/adm/person/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (630, 3026, 'person_code_type', 'query', '数量查询', 'GET:/adm/person-code-type/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (631, 3028, 'person_code_type', 'sync', '同步删除', 'DELETE:/adm/person-code-type/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (632, 3088, 'realm', 'query', '数量查询', 'GET:/adm/realm/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (633, 3090, 'realm', 'sync', '同步删除', 'DELETE:/adm/realm/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (634, 3099, 'realm_org', 'query', '数量查询', 'GET:/adm/realm-org/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (635, 3100, 'realm_org', 'sync', '同步删除', 'DELETE:/adm/realm-org/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (636, 3094, 'realm_user', 'query', '数量查询', 'GET:/adm/realm-user/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (637, 3095, 'realm_user', 'sync', '同步删除', 'DELETE:/adm/realm-user/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (638, 3044, 'role', 'query', '数量查询', 'GET:/adm/role/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (639, 3046, 'role', 'sync', '同步删除', 'DELETE:/adm/role/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (640, 3038, 'role_group', 'query', '数量查询', 'GET:/adm/role-group/count', 180, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (641, 3040, 'role_group', 'sync', '同步删除', 'DELETE:/adm/role-group/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (642, 3073, 'role_menu', 'query', '数量查询', 'GET:/adm/role-menu/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (643, 3074, 'role_menu', 'sync', '同步删除', 'DELETE:/adm/role-menu/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (644, 3078, 'role_perm', 'query', '数量查询', 'GET:/adm/role-perm/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (645, 3079, 'role_perm', 'sync', '同步删除', 'DELETE:/adm/role-perm/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (646, 3083, 'role_user', 'query', '数量查询', 'GET:/adm/role-user/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (647, 3084, 'role_user', 'sync', '同步删除', 'DELETE:/adm/role-user/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (648, 3032, 'user', 'query', '数量查询', 'GET:/adm/user/count', 170, NULL, true, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_perm (id, group_id, subject_code, op_type_code, name, urn, sort_order, remark, enabled, creater_id, create_ms, updater_id, update_ms) VALUES (649, 3033, 'user', 'sync', '同步删除', 'DELETE:/adm/user/sync/{id}', 20, NULL, true, 0, 1796163000, 0, 1796163000);

-- adm_role_perm
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92282, 1, 608, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92283, 5, 608, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92284, 1, 609, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92285, 5, 609, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92286, 1, 610, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92287, 5, 610, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92288, 1, 611, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92289, 5, 611, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92290, 1, 612, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92291, 5, 612, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92292, 1, 613, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92293, 5, 613, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92294, 1, 614, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92295, 5, 614, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92296, 1, 615, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92297, 5, 615, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92298, 1, 616, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92299, 5, 616, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92300, 1, 617, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92301, 5, 617, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92302, 1, 618, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92303, 5, 618, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92304, 1, 619, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92305, 5, 619, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92306, 1, 620, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92307, 5, 620, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92308, 1, 621, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92309, 5, 621, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92310, 1, 622, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92311, 5, 622, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92312, 1, 623, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92313, 5, 623, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92314, 1, 624, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92315, 5, 624, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92316, 1, 625, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92317, 5, 625, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92318, 1, 626, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92319, 5, 626, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92320, 1, 627, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92321, 5, 627, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92322, 1, 628, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92323, 5, 628, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92324, 1, 629, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92325, 5, 629, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92326, 1, 630, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92327, 5, 630, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92328, 1, 631, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92329, 5, 631, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92330, 1, 632, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92331, 5, 632, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92332, 1, 633, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92333, 5, 633, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92334, 1, 634, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92335, 5, 634, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92336, 1, 635, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92337, 5, 635, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92338, 1, 636, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92339, 5, 636, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92340, 1, 637, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92341, 5, 637, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92342, 1, 638, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92343, 5, 638, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92344, 1, 639, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92345, 5, 639, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92346, 1, 640, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92347, 5, 640, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92348, 1, 641, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92349, 5, 641, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92350, 1, 642, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92351, 5, 642, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92352, 1, 643, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92353, 5, 643, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92354, 1, 644, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92355, 5, 644, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92356, 1, 645, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92357, 5, 645, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92358, 1, 646, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92359, 5, 646, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92360, 1, 647, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92361, 5, 647, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92362, 1, 648, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92363, 5, 648, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92364, 1, 649, 0, 1796163000, 0, 1796163000);
INSERT INTO public.adm_role_perm (id, role_id, perm_id, creater_id, create_ms, updater_id, update_ms) VALUES (92365, 5, 649, 0, 1796163000, 0, 1796163000);
