import { safeInternalPath } from "@/lib/utils";

/**
 * 独立业务端 401 后会把同源应用地址放进 returnUrl。只允许明确登记的应用
 * base，避免登录页变成任意站内路径跳转器；新增应用时在此显式登记。
 */
const CROSS_APP_RETURN_BASES = ["/smw-web/"] as const;
const KNOWN_APP_BASES = [
  "/adm-rs-web/", "/pong-web/", "/smw-web/", "/jobx-web/", "/dtw-web/",
  "/syn-web/", "/oss-web/", "/msg-web/", "/alarm-web/", "/dbz-web/",
  "/dcc-web/", "/ieh-web/", "/uiam-web/",
] as const;

function matchesBase(path: string, base: string): boolean {
  return path === base.slice(0, -1) || path.startsWith(base);
}

export interface LoginReturnTarget { path: string; crossApp: boolean }

export function commitLoginReturn(
  target: LoginReturnTarget,
  navigate: (path: string, options: { replace: true }) => void,
  assign: (path: string) => void,
): void {
  if (target.crossApp) assign(target.path);
  else navigate(target.path, { replace: true });
}

export function resolveLoginReturn(raw: string | null | undefined): LoginReturnTarget {
  const fallback = { path: "/", crossApp: false };
  const path = safeInternalPath(raw);
  if (!path || path.split(/[?#]/)[0] === "/login") return fallback;
  const crossApp = CROSS_APP_RETURN_BASES.some((base) => matchesBase(path, base));
  if (crossApp) return { path, crossApp: true };
  const admBase = "/adm-rs-web/";
  if (matchesBase(path, admBase)) {
    const route = path.slice(admBase.length - 1);
    return { path: route || "/", crossApp: false };
  }
  // 未登记的其他应用不能交给 adm BrowserRouter；未知 *-web 前缀也保守拒绝。
  if (KNOWN_APP_BASES.some((base) => matchesBase(path, base)) || /^\/[^/]*-web(?:[^/]*)?(?:\/|$)/.test(path)) {
    return fallback;
  }
  return { path, crossApp: false };
}
