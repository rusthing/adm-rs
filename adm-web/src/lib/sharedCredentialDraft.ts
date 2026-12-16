import type { SharedCredentialBaseline } from "@/lib/appAccessWriteContract";

export interface SharedDraftState {
  appId: string;
  initializedAppId: string | null;
  usernameDirty: boolean;
  baseline: SharedCredentialBaseline | null;
  appliedBaselineKey: string;
}

export type SharedBaselineTransition =
  | { kind: "first-init"; baseline: SharedCredentialBaseline | null; baselineKey: string }
  | { kind: "unchanged" }
  | { kind: "draft-conflict"; baselineKey: string }
  | { kind: "accept"; baseline: SharedCredentialBaseline | null; baselineKey: string };

export function sharedBaselineKey(
  baseline: SharedCredentialBaseline | null,
): string {
  return baseline ? `${baseline.id}:${baseline.version}` : "";
}

/**
 * 后台 refetch 的基线推进规则：
 * - 首次初始化允许回填用户名；
 * - 用户名未编辑时跟随服务端；
 * - 有未提交修改且旧基线存在时，不静默替换 baseline，等待管理员明确选择；
 * - 新响应没有 baseline 时也不得把旧 baseline 当成仍有效。
 */
export function nextSharedBaselineTransition(
  state: Pick<SharedDraftState, "appId" | "initializedAppId" | "usernameDirty" | "baseline" | "appliedBaselineKey">,
  next: SharedCredentialBaseline | null,
): SharedBaselineTransition {
  const baselineKey = sharedBaselineKey(next);
  if (state.initializedAppId !== state.appId) {
    return { kind: "first-init", baseline: next, baselineKey };
  }
  if (baselineKey === state.appliedBaselineKey) return { kind: "unchanged" };
  if (state.usernameDirty) {
    return { kind: "draft-conflict", baselineKey };
  }
  return { kind: "accept", baseline: next, baselineKey };
}
