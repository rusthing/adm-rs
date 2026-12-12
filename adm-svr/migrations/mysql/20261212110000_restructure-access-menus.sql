-- 角色与授权下的菜单重组：只改 tree_code，保留菜单 id 与授权绑定，重复执行安全。
-- 与 pgsql 版本等价，详见 pgsql/20261212110000_restructure-access-menus.sql。

UPDATE adm_menu
SET tree_code = '003003', update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '005007' AND code = 'permissions';

UPDATE adm_menu
SET enabled = false, update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '003001' AND code = 'role-groups';

UPDATE adm_menu
SET enabled = false, update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '005006' AND code = 'permission-groups';

UPDATE adm_menu
SET code = 'data-dict', name = '数据字典', path = '/data-dict', update_ms = 1797069600000
WHERE app_id = 1 AND tree_code = '006' AND code = 'basic-dict';
