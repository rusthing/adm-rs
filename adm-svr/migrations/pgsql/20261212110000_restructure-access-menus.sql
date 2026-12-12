-- 角色与授权下的菜单重组：只改 tree_code，保留菜单 id 与按 id 建立的
-- role_menu / role_perm 等授权绑定，重复执行安全。
--
-- 1) 权限管理：系统配置(005007) → 角色与授权(003003)。
-- 2) 角色分组(003001)、权限分组(005006) 页面合并进各自的「管理」页内 Tab，
--    独立菜单不再展示：这里直接置 enabled=false（保留行与 id，role_menu 绑定仍在，
--    将来若恢复只改 enabled 即可）。data/menu.jsonl 里已移除这两行，perm-sync
--    也会把它们识别为「未声明」而停用，本迁移让全新库与已上线库一步到位。
-- 3) 基础字典：菜单 code 由 basic-dict 改为 data-dict、name 改为「数据字典」，
--    路径 /basic-dict → /data-dict（id 不变，component 仍为 null 的目录行）。
--    权限分组名的改名（基础字典→数据字典、dtw 数据字典→定位字典）由 perm-sync
--    依据 data/group.jsonl 原地 update name 完成，无需在此动 group_id 绑定。

UPDATE public.adm_menu
SET tree_code = '003003', update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '005007' AND code = 'permissions';

UPDATE public.adm_menu
SET enabled = false, update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '003001' AND code = 'role-groups';

UPDATE public.adm_menu
SET enabled = false, update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '005006' AND code = 'permission-groups';

UPDATE public.adm_menu
SET code = 'data-dict', name = '数据字典', path = '/data-dict', update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '006' AND code = 'basic-dict';
