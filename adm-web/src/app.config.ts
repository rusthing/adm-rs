/**
 * 应用外壳的端差异集中点。
 *
 * 同步 frontend-kit 时本文件属于各端保护文件：应用名、品牌、localStorage 键、
 * 默认首页策略可以不同；路由、鉴权和组件实现必须复用同一套。
 */
import type { AppConfig } from "@/lib/app-config";

export type { AppConfig, AuthzFallback, AuthzNotice, FullBleedMatcher } from "@/lib/app-config";

export const appConfig: AppConfig = {
  code: import.meta.env.VITE_APP_CODE?.trim() || "adm",
  scopeClass: import.meta.env.VITE_SCOPE_CLASS?.trim() || "adm-federated",
  brandName: "后台管理",
  brandSubtitle: "账号 · 角色 · 权限",
  footerName: "后台管理",
  footerDescription: "账号 · 角色 · 菜单 · 权限",
  commandBrand: "adm-web",
  shellPrefsKey: "adm.shell.collapsed",
  renderRootMenu: false,
  homePath: null,
  authzFallback: null,
  authzNotice: null,
  headerAccessory: null,
  fullBleed: null,
  brandIcon: "shield-check",
  // 多应用宿主：命令面板保留跨应用跳转
  crossShellPalette: true,
  profileLabel: "个人中心 / 修改口令",
};
