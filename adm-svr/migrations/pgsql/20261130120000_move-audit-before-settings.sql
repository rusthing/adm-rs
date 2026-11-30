-- 审计日志前移到系统配置之前：只交换两棵子树的 tree_code 前缀，id 与所有按 id 建立的
-- 关联（role_menu / role_perm 等）保持不变。
-- 三段式交换：先把系统配置挪到临时前缀，避免 (app_id, tree_code) / tree_code 唯一约束冲突。

-- 菜单：004（系统配置） ↔ 005（审计日志）
UPDATE public.adm_menu
SET tree_code = '099' || substr(tree_code, 4), update_ms = 1795860000
WHERE app_id = 1 AND tree_code LIKE '004%';

UPDATE public.adm_menu
SET tree_code = '004' || substr(tree_code, 4), update_ms = 1795860000
WHERE app_id = 1 AND tree_code LIKE '005%';

UPDATE public.adm_menu
SET tree_code = '005' || substr(tree_code, 4), update_ms = 1795860000
WHERE app_id = 1 AND tree_code LIKE '099%';

-- 权限分组：001004（系统配置） ↔ 001005（审计日志）
UPDATE public.adm_perm_group
SET tree_code = '001099' || substr(tree_code, 7), update_ms = 1795860000
WHERE tree_code LIKE '001004%';

UPDATE public.adm_perm_group
SET tree_code = '001004' || substr(tree_code, 7), update_ms = 1795860000
WHERE tree_code LIKE '001005%';

UPDATE public.adm_perm_group
SET tree_code = '001005' || substr(tree_code, 7), update_ms = 1795860000
WHERE tree_code LIKE '001099%';
