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
  // 独立站外观：styles.css 里有暗色令牌，可在账号菜单里切换浅色 / 深色并记住选择
  themeSwitch: true,
  profileHints: [
    "修改口令后，已登录的其它会话仍然有效，直到过期或退出登录。",
    "手机号 / 邮箱既是联系方式也是登录方式；清除后对应登录方式立即失效。",
  ],
};
