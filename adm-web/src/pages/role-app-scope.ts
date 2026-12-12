/**
 * 角色应用范围的纯派生逻辑。
 *
 * 有菜单的应用不允许独立配置：角色勾选了启用、可见菜单，应用就自动可见。
 * 全局没有任何菜单的应用才使用 `adm_role_app_scope` 手工白名单。
 */
export interface RoleAppMenuItem {
  id: string;
  appId: string;
  enabled: boolean;
  visible: boolean;
}

/** 只要应用下存在菜单记录，就归为“随菜单自动”，停用菜单也不改变其分类。 */
export function appIdsWithMenus(menus: ReadonlyArray<Pick<RoleAppMenuItem, "appId">>): Set<string> {
  return new Set(menus.map((menu) => menu.appId));
}

/** 当前角色的有效菜单授权推导出的可见应用；与后端一样只认启用且可见的菜单行。 */
export function inheritedVisibleAppIds(
  menus: ReadonlyArray<RoleAppMenuItem>,
  selectedMenuIds: ReadonlySet<string>,
): Set<string> {
  const appIds = new Set<string>();
  for (const menu of menus) {
    if (selectedMenuIds.has(menu.id) && menu.enabled && menu.visible) {
      appIds.add(menu.appId);
    }
  }
  return appIds;
}

/** 保存手工范围时，旧的菜单应用行属于应清理的历史配置。 */
export function isLegacyMenuAppScope(appId: string, menuAppIds: ReadonlySet<string>): boolean {
  return menuAppIds.has(appId);
}
