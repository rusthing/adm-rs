import { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { activeRecords } from "@/lib/active";
import { keywordMatcher } from "@/lib/keyword";
import { onlineUserApi, roleUserApi, orgUserApi, realmUserApi, userApi } from "@/lib/api";
import type { CrudColumn, CrudField, FormMode } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { listImportConfig } from "@/lib/list-import";
import { ScopePanel } from "@/components/crud/scope-panel";
import { LinkedGroupSelector } from "@/components/crud/linked-group";
import { ManagedPicker } from "@/components/picker/ManagedPicker";
import type { PickerColumn } from "@/components/picker/ManagedPicker";
import type { CrudScopeDef } from "@/components/crud/scope";
import { idInQuery, narrowToSubtrees, subtreeIds } from "@/components/crud/scope";
import {
  Badge,
  Button,
  Checkbox,
  CopyButton,
  ErrorBlock,
  Input,
  Select,
  Spinner,
  StatCard,
  StatCardRow,
} from "@/components/ui/primitives";
import { RowActionsMenu } from "@/components/ui/row-actions-menu";
import { Drawer, Modal, useConfirm, useToast } from "@/components/ui/overlay";
import { OptionButtons } from "@/components/ui/OptionButtons";
import { AvatarPicker, ThirdPartyAvatars, UserAvatar } from "@/components/ui/user-avatar";
import { sm3 } from "@/lib/sm3";
import { useAuth } from "@/auth/AuthContext";
import { validateEmail, validateMobile } from "@/lib/validate";
import type {
  AdmInitPasswordRuleVo,
  AdmInitPasswordVo,
  AdmOrgUserVo,
  AdmOrgVo,
  AdmPersonVo,
  AdmRealmOrgVo,
  AdmRealmUserVo,
  AdmRealmVo,
  AdmUserVo,
  FormValues,
  PageQuery,
} from "@/lib/types";
import {
  optionKeys,
  useAllUserCodeTypeOptions,
  useOrgOptions,
  useOrgUserBindings,
  usePersonOptions,
  useRealmOptions,
  useRealmOrgBindings,
  useRealmUserBindings,
  useRoleGroupOptions,
  useRoleOptions,
  useUserCodeTypeOptions,
  useUserOptions,
} from "@/lib/queries";
import { formatMs, shortId, cn } from "@/lib/utils";
import {
  Clock,
  Gauge,
  KeyRound,
  Lock,
  LockOpen,
  LogOut,
  Plus,
  ShieldCheck,
  Trash2,
  UserCog,
  Users,
  UserX,
  X,
} from "lucide-react";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** 一个角色在当前用户上的生效范围草稿：全局，或指定若干组织（含子树）。 */
interface RoleScopeDraft {
  global: boolean;
  orgIds: string[];
}

function UserRolesDrawer({
  user,
  onClose,
  onSaved,
}: {
  user: AdmUserVo | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const open = Boolean(user);
  const toast = useToast();
  const queryClient = useQueryClient();
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [scopes, setScopes] = useState<Map<string, RoleScopeDraft>>(new Map());
  const [pickerRole, setPickerRole] = useState<string | null>(null);
  const [pickerSelected, setPickerSelected] = useState<Set<string>>(new Set());
  const [pickerKeyword, setPickerKeyword] = useState("");
  const [saving, setSaving] = useState(false);

  const bindingsQuery = useQuery({
    queryKey: ["role-user", "by-user", user?.id],
    queryFn: () => roleUserApi.list({ userId: user!.id }),
    enabled: open,
  });
  const rolesQuery = useRoleOptions(open);
  const groupsQuery = useRoleGroupOptions(open);
  const orgsQuery = useOrgOptions(open);

  // 切换用户时先清空勾选与范围草稿，避免沿用上一位用户的状态。
  useEffect(() => {
    setSelected(new Set());
    setScopes(new Map());
    setPickerRole(null);
  }, [user?.id]);

  useEffect(() => {
    if (!bindingsQuery.data) return;
    const nextSelected = new Set<string>();
    const nextScopes = new Map<string, RoleScopeDraft>();
    for (const binding of bindingsQuery.data) {
      nextSelected.add(binding.roleId);
      const current = nextScopes.get(binding.roleId) ?? { global: false, orgIds: [] };
      if (!binding.orgId) {
        // 全局绑定优先于同角色的组织绑定，界面上只展示全局
        current.global = true;
        current.orgIds = [];
      } else if (!current.global && !current.orgIds.includes(binding.orgId)) {
        current.orgIds.push(binding.orgId);
      }
      nextScopes.set(binding.roleId, current);
    }
    setSelected(nextSelected);
    setScopes(nextScopes);
  }, [bindingsQuery.data]);

  const roles = rolesQuery.data ?? [];
  const bindings = bindingsQuery.data ?? [];
  const orgs = useMemo(
    () => [...(orgsQuery.data ?? [])].sort((a, b) => a.treeCode.localeCompare(b.treeCode)),
    [orgsQuery.data],
  );
  const orgById = useMemo(() => new Map(orgs.map((org) => [org.id, org])), [orgs]);
  const selectedRoles = useMemo(() => roles.filter((role) => selected.has(role.id)), [roles, selected]);

  const toggle = (roleId: string) => {
    const willSelect = !selected.has(roleId);
    setSelected((current) => {
      const next = new Set(current);
      if (willSelect) next.add(roleId);
      else next.delete(roleId);
      return next;
    });
    setScopes((current) => {
      const next = new Map(current);
      if (willSelect) {
        if (!next.has(roleId)) next.set(roleId, { global: true, orgIds: [] });
      } else {
        next.delete(roleId);
      }
      return next;
    });
  };

  /** 按分组批量勾选 / 清空角色。 */
  const setMany = (ids: string[], checked: boolean) => {
    setSelected((current) => {
      const next = new Set(current);
      for (const id of ids) {
        if (checked) next.add(id);
        else next.delete(id);
      }
      return next;
    });
    setScopes((current) => {
      const next = new Map(current);
      for (const id of ids) {
        if (checked) {
          if (!next.has(id)) next.set(id, { global: true, orgIds: [] });
        } else {
          next.delete(id);
        }
      }
      return next;
    });
  };

  const setScopeMode = (roleId: string, global: boolean) => {
    setScopes((current) => {
      const next = new Map(current);
      const existing = next.get(roleId) ?? { global: true, orgIds: [] };
      next.set(roleId, global ? { global: true, orgIds: [] } : { global: false, orgIds: existing.orgIds });
      return next;
    });
  };

  const removeOrg = (roleId: string, orgId: string) => {
    setScopes((current) => {
      const next = new Map(current);
      const existing = next.get(roleId) ?? { global: false, orgIds: [] };
      next.set(roleId, { global: false, orgIds: existing.orgIds.filter((id) => id !== orgId) });
      return next;
    });
  };

  const openPicker = (roleId: string) => {
    const existing = scopes.get(roleId);
    setPickerRole(roleId);
    setPickerSelected(new Set(existing?.orgIds ?? []));
    setPickerKeyword("");
  };

  const applyPicker = () => {
    if (!pickerRole) return;
    setScopes((current) => {
      const next = new Map(current);
      next.set(pickerRole, { global: false, orgIds: [...pickerSelected] });
      return next;
    });
    setPickerRole(null);
  };

  const pickerOrgs = useMemo(() => {
    // 本地筛选与后端关键字同口径：空白分隔多关键字 AND、不区分大小写
    const matches = keywordMatcher(pickerKeyword);
    return orgs.filter((org) => matches([org.name, org.fullName, org.code].filter(Boolean).join("\n")));
  }, [orgs, pickerKeyword]);

  const save = async () => {
    if (!user) return;
    const desired: { roleId: string; orgId: string | null }[] = [];
    for (const roleId of selected) {
      const scope = scopes.get(roleId) ?? { global: true, orgIds: [] };
      if (scope.global) {
        desired.push({ roleId, orgId: null });
      } else if (scope.orgIds.length === 0) {
        const role = roles.find((item) => item.id === roleId);
        toast.error(`角色「${role?.name ?? roleId}」指定了组织范围，请至少选择一个组织`);
        return;
      } else {
        for (const orgId of scope.orgIds) desired.push({ roleId, orgId });
      }
    }
    const keyOf = (binding: { roleId: string; orgId?: string | null }) =>
      `${binding.roleId}:${binding.orgId ?? ""}`;
    const existingKeys = new Set(bindings.map(keyOf));
    const desiredKeys = new Set(desired.map(keyOf));
    const added = desired.filter((binding) => !existingKeys.has(keyOf(binding)));
    const removed = bindings.filter((binding) => !desiredKeys.has(keyOf(binding)));
    if (added.length === 0 && removed.length === 0) {
      toast.success("角色绑定没有变化");
      onClose();
      return;
    }
    setSaving(true);
    try {
      await Promise.all([
        ...added.map((binding) =>
          roleUserApi.add({ userId: user.id, roleId: binding.roleId, orgId: binding.orgId }),
        ),
        ...removed.map((binding) => roleUserApi.remove(binding.id)),
      ]);
      toast.success(`已更新「${user.name}」的角色（新增 ${added.length}，移除 ${removed.length}）`);
      await queryClient.invalidateQueries({ queryKey: ["role-user"] });
      await queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      onSaved();
      onClose();
    } catch (error) {
      // 差异是逐条提交的，可能部分成功；回到服务端真实绑定，避免界面与库不一致。
      await bindingsQuery.refetch();
      toast.error(error instanceof Error ? error.message : "保存角色失败，已重新读取当前绑定");
    } finally {
      setSaving(false);
    }
  };

  const pickerRoleName = roles.find((role) => role.id === pickerRole)?.name ?? "";

  return (
    <>
      <Drawer
      open={open}
      onClose={onClose}
      title={`分配角色 · ${user?.name ?? ""}`}
      description="勾选角色后可在下方指定生效组织（不指定即全局）；保存时只提交改动。"
      width="w-full max-w-[880px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button
            variant="primary"
            onClick={() => void save()}
            disabled={
              saving ||
              bindingsQuery.isLoading ||
              rolesQuery.isLoading ||
              groupsQuery.isLoading ||
              orgsQuery.isLoading
            }
          >
            {saving ? "保存中…" : `保存（${selected.size} 个角色）`}
          </Button>
        </>
      }
    >
      {bindingsQuery.isLoading || rolesQuery.isLoading || groupsQuery.isLoading || orgsQuery.isLoading ? (
        <Spinner />
      ) : roles.length === 0 ? (
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-warn">
          还没有角色数据。请先到「角色管理」创建角色，再回来分配。
        </div>
      ) : (
        <>
          <LinkedGroupSelector
            groups={groupsQuery.data ?? []}
            items={roles}
            selectedIds={selected}
            onToggle={toggle}
            onSetMany={setMany}
            renderItem={(role) => {
              const scope = scopes.get(role.id);
              const scopeLabel = !selected.has(role.id)
                ? null
                : !scope || scope.global
                  ? "全局"
                  : scope.orgIds.length > 0
                    ? `${scope.orgIds.length} 个组织`
                    : "待选组织";
              return (
                <span className="flex flex-wrap items-baseline gap-x-2">
                  {role.name}
                  {scopeLabel ? (
                    <span className="rounded-full border border-line bg-sunken px-1.5 text-[11px] text-muted">
                      {scopeLabel}
                    </span>
                  ) : null}
                </span>
              );
            }}
            leftTitle="角色分组"
            rightTitle="角色"
            leftHint="勾选分组即勾选它和所有子分组下的角色；点名称只切换右侧展示范围。"
            rightHint="选中分组以下按真实层级展开；没有子分组时直接平铺角色。"
            emptyText="该分组下暂无角色。"
          />
          {selectedRoles.length > 0 ? (
            <div className="mt-3 flex max-h-[42%] min-h-0 shrink-0 flex-col overflow-hidden rounded-xl border border-line bg-surface">
              <div className="flex shrink-0 items-center gap-1.5 border-b border-line px-3 py-2 text-[12.5px] font-semibold text-ink">
                <ShieldCheck size={13} className="text-muted" /> 角色生效组织
                <span className="ml-auto text-[11px] font-normal text-muted">
                  不指定组织即全局生效；指定后只在该组织及其子树生效
                </span>
              </div>
              <div className="flex min-h-0 flex-1 flex-col gap-1.5 overflow-y-auto p-2">
                {selectedRoles.map((role) => {
                  const scope = scopes.get(role.id) ?? { global: true, orgIds: [] };
                  return (
                    <div key={role.id} className="rounded-lg border border-line/80 px-2.5 py-2">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[12.5px] font-medium text-ink">{role.name}</span>
                        <div className="ml-auto inline-flex overflow-hidden rounded-md border border-line text-[12px]">
                          <button
                            type="button"
                            onClick={() => setScopeMode(role.id, true)}
                            className={cn(
                              "px-2 py-0.5 transition-colors",
                              scope.global ? "bg-accent text-white" : "bg-surface text-ink-soft hover:bg-row-hover",
                            )}
                          >
                            全局
                          </button>
                          <button
                            type="button"
                            onClick={() => setScopeMode(role.id, false)}
                            className={cn(
                              "border-l border-line px-2 py-0.5 transition-colors",
                              !scope.global ? "bg-accent text-white" : "bg-surface text-ink-soft hover:bg-row-hover",
                            )}
                          >
                            指定组织
                          </button>
                        </div>
                      </div>
                      {scope.global ? (
                        <p className="mt-1 text-[12px] text-muted">不限组织，角色在全部组织生效。</p>
                      ) : (
                        <div className="mt-1.5 flex flex-wrap items-center gap-1.5">
                          {scope.orgIds.length === 0 ? (
                            <span className="text-[12px] text-warn">还没有选择组织</span>
                          ) : (
                            scope.orgIds.map((orgId) => {
                              const org = orgById.get(orgId);
                              return (
                                <span
                                  key={orgId}
                                  className="inline-flex items-center gap-1 rounded-full border border-line bg-surface px-2 py-0.5 text-[12px] text-ink-soft"
                                >
                                  {org?.fullName ?? org?.name ?? orgId}
                                  <button
                                    type="button"
                                    onClick={() => removeOrg(role.id, orgId)}
                                    className="text-muted hover:text-danger"
                                    aria-label="移除组织"
                                  >
                                    <X size={11} />
                                  </button>
                                </span>
                              );
                            })
                          )}
                          <Button variant="ghost" size="sm" onClick={() => openPicker(role.id)}>
                            选择组织
                          </Button>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          ) : null}
        </>
      )}
      </Drawer>
        <Modal
          open={Boolean(pickerRole)}
          onClose={() => setPickerRole(null)}
          title={`选择生效组织 · ${pickerRoleName}`}
          description="可多选；绑定对该组织及其所有子部门生效。"
          width="max-w-[560px]"
          footer={
            <>
              <Button variant="ghost" onClick={() => setPickerRole(null)}>
                取消
              </Button>
              <Button variant="primary" onClick={applyPicker}>
                确定（已选 {pickerSelected.size}）
              </Button>
            </>
          }
        >
          <div className="flex min-h-0 flex-col gap-2">
            <Input
              value={pickerKeyword}
              onChange={(event) => setPickerKeyword(event.target.value)}
              placeholder="搜索组织名称或编码"
            />
            <div className="max-h-[360px] overflow-y-auto rounded-lg border border-line p-1">
              {pickerOrgs.length === 0 ? (
                <p className="px-2 py-6 text-center text-[12.5px] text-muted">没有匹配的组织。</p>
              ) : (
                pickerOrgs.map((org) => (
                  <Checkbox
                    key={org.id}
                    checked={pickerSelected.has(org.id)}
                    onChange={(checked) =>
                      setPickerSelected((current) => {
                        const next = new Set(current);
                        if (checked) next.add(org.id);
                        else next.delete(org.id);
                        return next;
                      })
                    }
                    className="w-full rounded-md px-2 py-1.5 hover:bg-row-hover"
                    label={
                      <span className="flex min-w-0 flex-1 items-baseline gap-2">
                        <span
                          className="truncate text-[12.5px] text-ink-soft"
                          style={{ paddingLeft: `${Math.max(0, Math.floor(org.treeCode.length / 3) - 1) * 14}px` }}
                        >
                          {org.name}
                        </span>
                        <span className="ml-auto truncate text-[11px] text-muted">{org.fullName}</span>
                      </span>
                    }
                  />
                ))
              )}
            </div>
          </div>
        </Modal>
    </>
  );
}

/** 树层级：treeCode 每层 3 位，深度 0 为根。 */
function orgDepth(treeCode: string): number {
  return Math.max(0, Math.floor(treeCode.length / 3) - 1);
}

/**
 * 「关联已有账号」：从已有账号里多选，加入领域或加入指定组织的任职。
 * 不新建账号；加入组织时补建 realm_user，保证用户在该领域 tab 下也能看到。
 */
function AddUsersModal({
  open,
  onClose,
  users,
  persons,
  realms,
  activeRealm,
  orgs,
  realmOrgBindings,
  realmUserBindings,
  orgUserBindings,
  loading,
}: {
  open: boolean;
  onClose: () => void;
  users: AdmUserVo[];
  persons: Map<string, { name: string }>;
  realms: AdmRealmVo[];
  activeRealm: string | null;
  orgs: AdmOrgVo[];
  realmOrgBindings: AdmRealmOrgVo[];
  realmUserBindings: AdmRealmUserVo[];
  orgUserBindings: AdmOrgUserVo[];
  loading: boolean;
}) {
  const toast = useToast();
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<"realm" | "org">("realm");
  const [realmId, setRealmId] = useState("");
  const [orgId, setOrgId] = useState("");
  const [keyword, setKeyword] = useState("");
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setMode("realm");
    setRealmId(activeRealm ?? realms[0]?.id ?? "");
    setOrgId("");
    setKeyword("");
    setSelected(new Set());
    // 只响应「打开」，弹窗内的领域/组织选择不因列表刷新被重置。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  /** 该领域绑定的组织（含子树）；没有绑定关系时退回全量，避免无从选择。 */
  const realmOrgs = useMemo(() => {
    if (!realmId) return orgs;
    const roots = realmOrgBindings
      .filter((binding) => binding.realmId === realmId)
      .map((binding) => binding.orgId);
    return roots.length > 0 ? narrowToSubtrees(orgs, roots) : orgs;
  }, [orgs, realmId, realmOrgBindings]);

  // 切领域后，原组织不在新领域里就清空，避免提交到不一致的领域/组织组合。
  useEffect(() => {
    if (orgId && !realmOrgs.some((org) => org.id === orgId)) setOrgId("");
  }, [orgId, realmOrgs]);

  const realmUserBound = useMemo(() => {
    const bound = new Set<string>();
    for (const binding of realmUserBindings) {
      if (binding.realmId === realmId) bound.add(binding.userId);
    }
    return bound;
  }, [realmId, realmUserBindings]);

  const orgUserBound = useMemo(() => {
    const bound = new Set<string>();
    for (const binding of orgUserBindings) {
      if (binding.realmId === realmId && binding.orgId === orgId) bound.add(binding.userId);
    }
    return bound;
  }, [orgId, orgUserBindings, realmId]);

  const candidates = useMemo(() => {
    const matches = keywordMatcher(keyword);
    return users.filter((user) => {
      if (mode === "realm" && realmUserBound.has(user.id)) return false;
      if (mode === "org" && (!orgId || orgUserBound.has(user.id))) return false;
      const person = user.personId ? persons.get(user.personId) : undefined;
      return matches(
        [user.name, user.nickName, user.mobile, user.email, person?.name].filter(Boolean).join("\n"),
      );
    });
  }, [keyword, mode, orgUserBound, persons, realmUserBound, users]);

  const toggle = (id: string) =>
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const switchMode = (next: string) => {
    setMode(next === "org" ? "org" : "realm");
    setSelected(new Set());
  };

  const confirm = async () => {
    const ids = [...selected];
    if (ids.length === 0) return;
    if (!realmId) {
      toast.error("请先选择领域");
      return;
    }
    if (mode === "org" && !orgId) {
      toast.error("请先选择组织");
      return;
    }
    setSaving(true);
    try {
      if (mode === "realm") {
        await Promise.all(ids.map((userId) => realmUserApi.add({ realmId, userId })));
      } else {
        const inRealm = new Set(realmUserBound);
        for (const userId of ids) {
          if (!inRealm.has(userId)) await realmUserApi.add({ realmId, userId });
          await orgUserApi.add({ realmId, orgId, userId });
        }
      }
      toast.success(
        mode === "realm" ? `已把 ${ids.length} 个用户加入领域` : `已把 ${ids.length} 个用户加入组织`,
      );
      onClose();
    } catch (error) {
      toast.error(
        error instanceof Error
          ? error.message
          : mode === "realm"
            ? "部分用户加入领域失败，请刷新后确认"
            : "部分用户加入组织失败，请刷新后确认",
      );
    } finally {
      // 可能部分成功：统一刷新绑定，保持界面与库一致。
      await queryClient.invalidateQueries({ queryKey: optionKeys.realmUser });
      await queryClient.invalidateQueries({ queryKey: optionKeys.orgUser });
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="关联已有账号"
      description="从已有账号中选择，加入领域或指定组织；不会新建账号。"
      width="max-w-[720px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button
            variant="primary"
            onClick={() => void confirm()}
            disabled={
              saving ||
              loading ||
              selected.size === 0 ||
              !realmId ||
              (mode === "org" && !orgId)
            }
          >
            {saving ? "提交中…" : `添加（${selected.size}）`}
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <OptionButtons
          ariaLabel="添加方式"
          value={mode}
          onChange={switchMode}
          options={[
            { value: "realm", label: "加入领域" },
            { value: "org", label: "加入组织" },
          ]}
        />

        <div className="flex flex-wrap items-center gap-3">
          <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
            领域
            <Select
              value={realmId}
              onChange={(event) => {
                setRealmId(event.target.value);
                setSelected(new Set());
              }}
              className="h-8 w-auto min-w-[160px] text-[12.5px]"
            >
              {realms.length === 0 && <option value="">还没有领域</option>}
              {realms.map((realm) => (
                <option key={realm.id} value={realm.id}>
                  {realm.name}
                </option>
              ))}
            </Select>
          </label>

          {mode === "org" && (
            <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
              组织
              <Select
                value={orgId}
                onChange={(event) => {
                  setOrgId(event.target.value);
                  setSelected(new Set());
                }}
                className="h-8 w-auto min-w-[200px] text-[12.5px]"
              >
                <option value="">请选择组织</option>
                {realmOrgs.map((org) => (
                  <option key={org.id} value={org.id}>
                    {`${"　".repeat(orgDepth(org.treeCode))}${org.name}`}
                  </option>
                ))}
              </Select>
            </label>
          )}
        </div>

        <Input
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          placeholder="搜索登录名 / 昵称 / 手机号 / 用户编码"
          className="h-8 text-[12.5px]"
        />

        <div className="max-h-[300px] overflow-auto rounded-lg border border-line">
          {loading ? (
            <div className="px-3 py-8">
              <Spinner label="用户加载中…" />
            </div>
          ) : candidates.length === 0 ? (
            <p className="px-3 py-8 text-center text-[12.5px] text-muted">
              {mode === "org" && !orgId ? "请先选择组织。" : "没有可添加的用户。"}
            </p>
          ) : (
            candidates.map((user) => {
              const person = user.personId ? persons.get(user.personId) : undefined;
              return (
                <label
                  key={user.id}
                  className="flex cursor-pointer items-center gap-2 border-b border-line/70 px-3 py-2 transition-colors last:border-b-0 hover:bg-row-hover"
                >
                  <Checkbox
                    checked={selected.has(user.id)}
                    onChange={() => toggle(user.id)}
                    label={undefined}
                  />
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-1.5">
                      <span className="truncate font-medium text-ink">{user.name}</span>
                    </span>
                    <span className="block truncate text-[11px] text-muted">
                      {user.nickName?.trim() || "--"}
                    </span>
                  </span>
                  <span className="shrink-0 text-[11px] text-muted">
                    {person ? person.name : "纯账号"}
                  </span>
                </label>
              );
            })
          )}
        </div>
        <p className="text-[12px] leading-relaxed text-muted">
          已选 {selected.size} 个用户。
          {mode === "realm"
            ? "已在该领域的用户不会重复出现。"
            : "加入组织时会同时补建该领域的用户绑定，保证领域标签下可见。"}
        </p>
      </div>
    </Modal>
  );
}

const INIT_PASSWORD_MODES = [
  { value: "fixed", label: "固定口令", hint: "所有账号都用同一个口令，最简单，但泄露后可横向登录。" },
  { value: "random", label: "随机口令", hint: "按长度与字符集随机生成，每个账号不同。" },
  { value: "login_name", label: "登录名 + 随机尾巴", hint: "形如 loginname1234。" },
  { value: "mobile_last", label: "手机号后 N 位", hint: "纯账号没填手机号时回退为随机口令。" },
  { value: "user_code", label: "用户编码 + 随机尾巴", hint: "用户没有编码时回退为随机口令。" },
  { value: "id_card_last", label: "身份证后 N 位", hint: "未实名账号回退为随机口令。" },
  { value: "pinyin", label: "姓名拼音缩写 + 随机尾巴", hint: "取自人员档案的姓名拼音缩写。" },
  { value: "template", label: "自定义模板", hint: "占位符见下方输入框说明。" },
] as const;

const INIT_PASSWORD_CHARSETS = [
  { value: "digit", label: "仅数字" },
  { value: "lower", label: "小写字母" },
  { value: "upper", label: "大写字母" },
  { value: "alpha", label: "字母" },
  { value: "alnum", label: "字母 + 数字" },
  { value: "alnum_symbol", label: "字母 + 数字 + 符号" },
] as const;

/** 账号专属同时在线上限（与「在线用户」页共用同一接口）。 */
function UserLimitModal({
  user,
  saving,
  onClose,
  onSave,
}: {
  user: AdmUserVo | null;
  saving: boolean;
  onClose: () => void;
  onSave: (userId: string, value: number | null) => void;
}) {
  const userId = user?.id ?? null;
  const query = useQuery({
    queryKey: ["online-user", "user-limit", userId],
    queryFn: () => onlineUserApi.userLimit(userId as string),
    enabled: Boolean(userId),
    staleTime: 0,
  });
  const [value, setValue] = useState("0");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!userId) return;
    setValue(String(Number(query.data?.maxOnlinePerUser ?? 0)));
    setError(null);
  }, [userId, query.dataUpdatedAt]);

  const submit = (clear: boolean) => {
    if (!userId) return;
    const parsed = Number(value);
    if (!clear && (!Number.isInteger(parsed) || parsed < 0)) {
      setError("必须是不小于 0 的整数；0 = 该账号不限制");
      return;
    }
    setError(null);
    onSave(userId, clear ? null : parsed);
  };

  const inherited = query.data?.inherited ?? true;
  return (
    <Modal
      open={Boolean(user)}
      onClose={onClose}
      title="账号专属上限"
      description={user ? `${user.name} 的同时在线会话数上限` : undefined}
      width="max-w-[440px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          {!inherited && (
            <Button variant="ghost" onClick={() => submit(true)} loading={saving}>
              恢复全局默认
            </Button>
          )}
          <Button variant="primary" onClick={() => submit(false)} loading={saving}>
            保存
          </Button>
        </>
      }
    >
      {query.isLoading ? (
        <Spinner label="读取当前上限…" />
      ) : query.isError ? (
        <ErrorBlock
          title="读取失败"
          error={query.error instanceof Error ? query.error : new Error("查询失败")}
          onRetry={() => void query.refetch()}
        />
      ) : (
        <div className="space-y-2">
          <label className="block">
            <span className="mb-1 block text-[12.5px] text-muted">该账号同时在线会话数</span>
            <Input
              value={value}
              onChange={(event) => setValue(event.target.value.trim())}
              inputMode="numeric"
              className="h-9 text-[13px]"
            />
            <span className="mt-1 block text-[11px] text-muted">
              超限顶掉该账号最早的会话；0 = 该账号不限制
            </span>
          </label>
          {error && <p className="text-[12px] text-danger">{error}</p>}
          <p className="text-[12px] text-muted">
            {inherited
              ? `当前继承全局默认 ${query.data?.maxOnlinePerUser ?? "--"}，保存后即为该账号单独指定。`
              : "该账号已有专属上限；点「恢复全局默认」可以删掉这条配置。"}
          </p>
        </div>
      )}
    </Modal>
  );
}

/** 账号专属会话有效期：硬上限 + 空闲超时，留空跟随全局默认。 */
function SessionTtlModal({
  user,
  saving,
  onClose,
  onSave,
}: {
  user: AdmUserVo | null;
  saving: boolean;
  onClose: () => void;
  onSave: (userId: string, ttlMs: number | null, idleMs: number | null) => void;
}) {
  const userId = user?.id ?? null;
  const [ttlMin, setTtlMin] = useState("");
  const [idleMin, setIdleMin] = useState("");
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!userId) return;
    setTtlMin(user?.sessionTtlMs ? String(Math.round(Number(user.sessionTtlMs) / 60000)) : "");
    setIdleMin(user?.sessionIdleMs ? String(Math.round(Number(user.sessionIdleMs) / 60000)) : "");
    setError(null);
  }, [userId, user?.sessionTtlMs, user?.sessionIdleMs]);

  const toMs = (min: string): number | null => {
    const text = min.trim();
    return text ? Number(text) * 60000 : null;
  };

  const submit = (clear: boolean) => {
    if (!userId) return;
    if (clear) {
      onSave(userId, null, null);
      return;
    }
    const ttl = ttlMin.trim();
    const idle = idleMin.trim();
    const valid = (v: string) => !v || (Number.isInteger(Number(v)) && Number(v) > 0);
    if (!valid(ttl) || !valid(idle)) {
      setError("必须留空，或填大于 0 的整数分钟");
      return;
    }
    setError(null);
    onSave(userId, toMs(ttl), toMs(idle));
  };

  const inherited = !user?.sessionTtlMs && !user?.sessionIdleMs;

  return (
    <Modal
      open={Boolean(user)}
      onClose={onClose}
      title="账号专属会话有效期"
      description={user ? `${user.name} 的会话硬上限与空闲超时` : undefined}
      width="max-w-[440px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          {!inherited && (
            <Button variant="ghost" onClick={() => submit(true)} loading={saving}>
              恢复全局默认
            </Button>
          )}
          <Button variant="primary" onClick={() => submit(false)} loading={saving}>
            保存
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <label className="block">
          <span className="mb-1 block text-[12.5px] text-muted">会话硬上限（分钟）</span>
          <Input
            value={ttlMin}
            onChange={(event) => setTtlMin(event.target.value.trim())}
            inputMode="numeric"
            className="h-9 text-[13px]"
          />
          <span className="mt-1 block text-[11px] text-muted">
            登录后连续操作的最长会话时长；留空跟随全局默认 12 小时，到点必须重新登录。
          </span>
        </label>
        <label className="block">
          <span className="mb-1 block text-[12.5px] text-muted">空闲超时（分钟）</span>
          <Input
            value={idleMin}
            onChange={(event) => setIdleMin(event.target.value.trim())}
            inputMode="numeric"
            className="h-9 text-[13px]"
          />
          <span className="mt-1 block text-[11px] text-muted">
            多久不操作即掉线；留空跟随全局默认 30 分钟，期间有操作会重新计时。
          </span>
        </label>
        {error && <p className="text-[12px] text-danger">{error}</p>}
        <p className="text-[12px] text-muted">
          {inherited
            ? "当前跟随全局默认；填写后即为该账号单独指定。"
            : "该账号已有专属配置；点「恢复全局默认」可删除这条配置。"}
        </p>
      </div>
    </Modal>
  );
}

/** 从指定领域或组织移除绑定（精确移除，不联动删除账号或人员档案）。 */
function RemoveBindingModal({
  user,
  realms,
  orgs,
  realmUserBindings,
  orgUserBindings,
  onClose,
  onRemoved,
}: {
  user: AdmUserVo | null;
  realms: AdmRealmVo[];
  orgs: AdmOrgVo[];
  realmUserBindings: AdmRealmUserVo[];
  orgUserBindings: AdmOrgUserVo[];
  onClose: () => void;
  onRemoved: () => void;
}) {
  const open = Boolean(user);
  const toast = useToast();
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<"realm" | "org">("realm");
  const [realmId, setRealmId] = useState("");
  const [orgId, setOrgId] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    setMode("realm");
    setRealmId("");
    setOrgId("");
  }, [open, user?.id]);

  const userRealmIds = useMemo(() => {
    if (!user) return [];
    return [
      ...new Set(
        realmUserBindings
          .filter((binding) => binding.userId === user.id)
          .map((binding) => binding.realmId),
      ),
    ];
  }, [realmUserBindings, user]);
  const realmOptions = realms.filter((realm) => userRealmIds.includes(realm.id));
  const orgOptions = useMemo(() => {
    if (!user || !realmId) return [];
    const bound = new Set(
      orgUserBindings
        .filter((binding) => binding.userId === user.id && binding.realmId === realmId)
        .map((binding) => binding.orgId),
    );
    return orgs.filter((org) => bound.has(org.id));
  }, [orgUserBindings, orgs, realmId, user]);

  useEffect(() => {
    if (realmId && !userRealmIds.includes(realmId)) setRealmId("");
  }, [realmId, userRealmIds]);
  useEffect(() => {
    if (orgId && !orgOptions.some((org) => org.id === orgId)) setOrgId("");
  }, [orgId, orgOptions]);

  const remove = async () => {
    if (!user || !realmId) return;
    const binding =
      mode === "realm"
        ? realmUserBindings.find((item) => item.userId === user.id && item.realmId === realmId)
        : orgUserBindings.find(
            (item) => item.userId === user.id && item.realmId === realmId && item.orgId === orgId,
          );
    if (!binding) {
      toast.error("当前绑定已不存在，请刷新后重试");
      return;
    }
    setSaving(true);
    try {
      if (mode === "realm") await realmUserApi.remove(binding.id);
      else await orgUserApi.remove(binding.id);
      toast.success(mode === "realm" ? "已从该领域移除" : "已从该组织移除");
      await queryClient.invalidateQueries({ queryKey: optionKeys.realmUser });
      await queryClient.invalidateQueries({ queryKey: optionKeys.orgUser });
      onRemoved();
      onClose();
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "移除失败");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="从领域/组织移除"
      description={user ? `移除「${user.name}」的绑定；不会删除账号或人员档案。` : undefined}
      width="max-w-[520px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="danger" onClick={() => void remove()} loading={saving} disabled={!realmId || (mode === "org" && !orgId)}>
            移除
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <OptionButtons
          ariaLabel="移除方式"
          value={mode}
          onChange={(next) => {
            setMode(next === "org" ? "org" : "realm");
            setOrgId("");
          }}
          options={[
            { value: "realm", label: "从领域移除" },
            { value: "org", label: "从组织移除" },
          ]}
        />
        <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
          领域
          <Select value={realmId} onChange={(event) => setRealmId(event.target.value)} className="h-8 w-auto min-w-[180px] text-[12.5px]">
            <option value="">请选择该用户所在领域</option>
            {realmOptions.map((realm) => (
              <option key={realm.id} value={realm.id}>
                {realm.name}
              </option>
            ))}
          </Select>
        </label>
        {mode === "org" && (
          <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
            组织
            <Select value={orgId} onChange={(event) => setOrgId(event.target.value)} className="h-8 w-auto min-w-[220px] text-[12.5px]">
              <option value="">请选择该用户所在组织</option>
              {orgOptions.map((org) => (
                <option key={org.id} value={org.id}>
                  {`${"　".repeat(orgDepth(org.treeCode))}${org.name}`}
                </option>
              ))}
            </Select>
          </label>
        )}
        <p className="text-[12px] leading-relaxed text-muted">
          {mode === "realm"
            ? "只解除该领域的 realm_user 绑定；组织任职记录保持不变。"
            : "只解除这一个组织的 org_user 绑定；该用户的领域绑定与其它组织任职保持不变。"}
        </p>
        {realmOptions.length === 0 && (
          <p className="text-[12px] text-warn">该用户当前没有领域绑定，无法移除。</p>
        )}
      </div>
    </Modal>
  );
}

/** 初始密码生成规则配置。 */
function InitPasswordRuleModal({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const toast = useToast();
  const query = useQuery({
    queryKey: ["init-password-rule"],
    queryFn: () => userApi.initPasswordRule(),
    enabled: open,
    staleTime: 0,
  });
  const [form, setForm] = useState<AdmInitPasswordRuleVo>({
    mode: "fixed",
    fixed: "123456",
    length: "10",
    charset: "alnum",
    suffixLen: "4",
    template: "{name}{rand:4}",
  });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (open && query.data) {
      setForm(query.data);
      setError(null);
    }
    // 只在打开时回填，避免后台刷新覆盖正在编辑的内容
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, query.dataUpdatedAt]);

  const patch = (next: Partial<AdmInitPasswordRuleVo>) => setForm((value) => ({ ...value, ...next }));
  const save = async () => {
    const length = Number(form.length);
    const suffixLen = Number(form.suffixLen);
    if (!Number.isInteger(length) || length < 1 || length > 64) {
      setError("随机口令长度需在 1~64 之间");
      return;
    }
    if (!Number.isInteger(suffixLen) || suffixLen < 0 || suffixLen > 32) {
      setError("截取位数需在 0~32 之间");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      const saved = await userApi.saveInitPasswordRule({
        mode: form.mode,
        fixed: form.fixed,
        length,
        charset: form.charset,
        suffixLen,
        template: form.template,
      });
      toast.success("初始密码生成规则已保存");
      if (saved) setForm(saved);
      onClose();
    } catch (err) {
      setError(err instanceof Error ? err.message : "保存失败");
    } finally {
      setSaving(false);
    }
  };

  const modeHint = INIT_PASSWORD_MODES.find((item) => item.value === form.mode)?.hint ?? "";
  return (
    <Modal
      open={open}
      onClose={onClose}
      title="初始密码生成规则"
      description="新建账号留空口令、以及管理端重置口令时按此规则生成；生成的明文只显示一次。"
      width="max-w-[640px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" onClick={() => void save()} loading={saving}>
            保存
          </Button>
        </>
      }
    >
      {query.isLoading ? (
        <Spinner label="读取当前规则…" />
      ) : query.isError ? (
        <ErrorBlock
          title="读取失败"
          error={query.error instanceof Error ? query.error : new Error("查询失败")}
          onRetry={() => void query.refetch()}
        />
      ) : (
        <div className="space-y-3">
          <label className="block">
            <span className="mb-1 block text-[12.5px] text-muted">生成方式</span>
            <Select value={form.mode} onChange={(event) => patch({ mode: event.target.value })} className="h-9 w-full text-[12.5px]">
              {INIT_PASSWORD_MODES.map((item) => (
                <option key={item.value} value={item.value}>
                  {item.label}
                </option>
              ))}
            </Select>
            <span className="mt-1 block text-[11px] text-muted">{modeHint}</span>
          </label>

          {form.mode === "fixed" && (
            <label className="block">
              <span className="mb-1 block text-[12.5px] text-muted">固定初始口令</span>
              <Input value={form.fixed} onChange={(event) => patch({ fixed: event.target.value })} className="h-9 text-[13px]" />
              <span className="mt-1 block text-[11px] text-warn">
                按你的选择，固定口令存在 adm_option 里，能读选项的管理员可以看到明文。
              </span>
            </label>
          )}

          {(form.mode === "random" || form.mode === "template") && (
            <div className="flex flex-wrap gap-3">
              <label className="block">
                <span className="mb-1 block text-[12.5px] text-muted">随机串长度（1~64）</span>
                <Input value={form.length} onChange={(event) => patch({ length: event.target.value })} inputMode="numeric" className="h-9 w-[140px] text-[13px]" />
              </label>
              <label className="block">
                <span className="mb-1 block text-[12.5px] text-muted">字符集</span>
                <Select value={form.charset} onChange={(event) => patch({ charset: event.target.value })} className="h-9 w-[180px] text-[12.5px]">
                  {INIT_PASSWORD_CHARSETS.map((item) => (
                    <option key={item.value} value={item.value}>
                      {item.label}
                    </option>
                  ))}
                </Select>
              </label>
            </div>
          )}

          {["login_name", "mobile_last", "user_code", "id_card_last", "pinyin"].includes(form.mode) && (
            <label className="block">
              <span className="mb-1 block text-[12.5px] text-muted">截取位数 / 随机尾巴位数（0~32）</span>
              <Input value={form.suffixLen} onChange={(event) => patch({ suffixLen: event.target.value })} inputMode="numeric" className="h-9 w-[160px] text-[13px]" />
            </label>
          )}

          {form.mode === "template" && (
            <label className="block">
              <span className="mb-1 block text-[12.5px] text-muted">模板</span>
              <Input value={form.template} onChange={(event) => patch({ template: event.target.value })} className="h-9 text-[13px]" />
              <span className="mt-1 block text-[11px] leading-relaxed text-muted">
                可用占位符：{"{name} {nickName} {mobile} {userCode} {idCard} {pinyin} {userId} {rand:N}"}，例如 {"{pinyin}{rand:4}"}。
              </span>
            </label>
          )}

          {error && <p className="text-[12.5px] text-danger">{error}</p>}
        </div>
      )}
    </Modal>
  );
}

/** 生成的明文只在这里展示一次。 */
function GeneratedPasswordModal({
  value,
  onClose,
}: {
  value: AdmInitPasswordVo | null;
  onClose: () => void;
}) {
  return (
    <Modal
      open={Boolean(value)}
      onClose={onClose}
      title="初始口令已生成"
      description="请立即复制并交给用户；关闭后无法再次查看，只能重新生成。"
      width="max-w-[520px]"
      footer={
        <Button variant="primary" onClick={onClose}>
          我已保存
        </Button>
      }
    >
      {value && (
        <div className="space-y-3">
          <div className="flex items-center gap-2 rounded-lg border border-line bg-row-hover px-3 py-2.5">
            <code className="min-w-0 flex-1 break-all font-mono text-[14px] text-ink">{value.password}</code>
            <CopyButton value={value.password} label="复制初始口令" />
          </div>
          <p className="text-[12px] leading-relaxed text-muted">
            该账号已标记为「初始口令」，下次登录会被要求修改。生成方式：
            {INIT_PASSWORD_MODES.find((item) => item.value === value.mode)?.label ?? value.mode}
          </p>
        </div>
      )}
    </Modal>
  );
}

/**
 * 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/user`。
 *
 * 三套口令（登录口令 / 审核口令 / 支付口令）及其组合码一律不进导入模板：
 * 新增接口对留空的登录口令会生成随机临时口令并标记为初始口令，管理员导入后
 * 在用户管理里按「初始密码规则」重置即可；审核 / 支付口令同样留空待启用。
 */
const importConfig = listImportConfig({
  prefix: "/adm/user",
  title: "用户账号",
  columns: [
    { label: "登录名", field: "name", required: true },
    { label: "昵称", field: "nickName" },
    { label: "头像", field: "accountAvatar" },
    { label: "关联人员ID", field: "personId" },
    { label: "编码类型ID", field: "codeTypeId" },
    { label: "编码", field: "code" },
    { label: "手机号", field: "mobile" },
    { label: "邮箱", field: "email" },
    { label: "备注", field: "remark" },
    { label: "启用", field: "enabled", kind: 3 },
  ],
});

export function UsersPage() {
  const toast = useToast();
  const confirm = useConfirm();
  const queryClient = useQueryClient();
  const { session, hasPerm } = useAuth();
  const canBatchEnabled = hasPerm("POST:/adm/user/batch-enabled");
  const [batchBusy, setBatchBusy] = useState(false);
  const [roleUser, setRoleUser] = useState<AdmUserVo | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [unlockTarget, setUnlockTarget] = useState<AdmUserVo | null>(null);
  const [unlockReason, setUnlockReason] = useState("");
  const [unlocking, setUnlocking] = useState(false);
  const [limitTarget, setLimitTarget] = useState<AdmUserVo | null>(null);
  const [limitSaving, setLimitSaving] = useState(false);
  const [sessionTarget, setSessionTarget] = useState<AdmUserVo | null>(null);
  const [sessionSaving, setSessionSaving] = useState(false);
  const [removeTarget, setRemoveTarget] = useState<AdmUserVo | null>(null);
  const [ruleOpen, setRuleOpen] = useState(false);
  const [generated, setGenerated] = useState<AdmInitPasswordVo | null>(null);
  /** 统计卡选中桶：null=全部；与领域 / 组织收窄条件叠加，走服务端筛选。 */
  const [statBucket, setStatBucket] = useState<"on" | "off" | "locked" | null>(null);
  /**
   * CrudPage 回传的当前活跃筛选条件（含 extraQuery=领域/组织收窄+选中桶，再加关键字/条件行/列筛选/分组），
   * 供逐桶 count 同源叠加；null=尚未回传，先不发计数请求，避免先打一轮无条件数再打一轮。
   */
  const [statFilters, setStatFilters] = useState<PageQuery | null>(null);
  const personsQuery = usePersonOptions();
  // 表单下拉只列启用类型；列表的「编码类型 / 编码」列用全量翻名称，类型停用后已有账号仍能显示类型名。
  const allCodeTypesQuery = useAllUserCodeTypeOptions();
  const codeTypesQuery = useUserCodeTypeOptions();

  /** personId → 人员档案姓名。 */
  const personById = useMemo(() => {
    const map = new Map<string, { name: string }>();
    for (const person of personsQuery.data ?? []) {
      map.set(person.id, { name: person.name });
    }
    return map;
  }, [personsQuery.data]);

  const codeTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const type of allCodeTypesQuery.data ?? []) map.set(type.id, type.name);
    return map;
  }, [allCodeTypesQuery.data]);

  // ---- 领域 tab：领域多于一个时顶部切换，按 realm_user 绑定收窄用户 ----
  const realmsQuery = useRealmOptions();
  const realms = realmsQuery.data ?? [];
  const [realmTab, setRealmTab] = useState<string | null>(null);
  const showRealmTabs = realms.length > 1;
  const realmUserBindings = useRealmUserBindings();
  const activeRealm = realmTab && realms.some((realm) => realm.id === realmTab) ? realmTab : null;

  // ---- 左侧组织树：组织非空即展示，选中组织（含子组织）按 org_user 绑定收窄用户 ----
  const orgsQuery = useOrgOptions();
  const orgs = orgsQuery.data ?? [];
  const [orgSelected, setOrgSelected] = useState<string | null>(null);
  const orgUserBindings = useOrgUserBindings(orgs.length > 0);
  const realmOrgBindings = useRealmOrgBindings();

  /**
   * 左侧组织树按领域 tab 收窄，与「组织管理」页同一套语义：领域绑定的是子树根，
   * 展开子孙才是该领域可见的完整组织树；未选领域（tab 为 null）时用全量。
   */
  const visibleOrgs = useMemo(() => {
    if (!activeRealm) return orgs;
    const boundIds = (realmOrgBindings.data ?? [])
      .filter((binding) => binding.realmId === activeRealm)
      .map((binding) => binding.orgId);
    return narrowToSubtrees(orgs, boundIds);
  }, [activeRealm, realmOrgBindings.data, orgs]);

  // 切领域后若原选中组织已不在新领域树内，重置选中，避免用旧组织过滤出新领域的用户。
  useEffect(() => {
    if (orgSelected && !visibleOrgs.some((org) => org.id === orgSelected)) setOrgSelected(null);
  }, [visibleOrgs, orgSelected]);

  const activeOrg = orgSelected && visibleOrgs.some((org) => org.id === orgSelected) ? orgSelected : null;
  const orgScope: CrudScopeDef = {
    title: "组织",
    param: "org_id",
    field: "orgId",
    hideWhenSingle: false,
    options: visibleOrgs.map((org) => ({
      value: org.id,
      label: org.name,
      treeCode: org.treeCode,
    })),
    loading: orgsQuery.isLoading || (showRealmTabs && realmOrgBindings.isLoading),
    emptyText: activeRealm ? "该领域还没有绑定组织。" : "还没有组织，请先到「组织管理」创建。",
  };

  // ---- 关联人员选择器：人员档案 ↔ 组织靠 adm 用户（personId）+ org_user 映射 ----
  const pickerUsersQuery = useUserOptions();
  const personOrgMap = useMemo(() => {
    const map = new Map<string, string[]>();
    const userById = new Map((pickerUsersQuery.data ?? []).map((user) => [user.id, user]));
    for (const binding of orgUserBindings.data ?? []) {
      const personId = userById.get(binding.userId)?.personId;
      if (!personId) continue;
      const list = map.get(personId) ?? [];
      list.push(binding.orgId);
      map.set(personId, list);
    }
    return map;
  }, [pickerUsersQuery.data, orgUserBindings.data]);

  /** 组织 → 领域：领域绑定的是子树根，根下所有子孙都归该领域。 */
  const orgRealmMap = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const binding of realmOrgBindings.data ?? []) {
      for (const id of subtreeIds(orgs, binding.orgId)) {
        const list = map.get(id) ?? [];
        list.push(binding.realmId);
        map.set(id, list);
      }
    }
    return map;
  }, [orgs, realmOrgBindings.data]);

  /** 人员 → 领域：经关联账号的 realm_user 绑定得出。 */
  const personRealmMap = useMemo(() => {
    const realmsByUser = new Map<string, string[]>();
    for (const binding of realmUserBindings.data ?? []) {
      const list = realmsByUser.get(binding.userId) ?? [];
      list.push(binding.realmId);
      realmsByUser.set(binding.userId, list);
    }
    const map = new Map<string, string[]>();
    for (const user of pickerUsersQuery.data ?? []) {
      if (!user.personId) continue;
      map.set(user.personId, realmsByUser.get(user.id) ?? []);
    }
    return map;
  }, [pickerUsersQuery.data, realmUserBindings.data]);

  const pickerRealms = useMemo(() => activeRecords(realms).map((realm) => ({ id: realm.id, label: realm.name })), [realms]);

  const personColumns: PickerColumn<AdmPersonVo>[] = [
    {
      key: "name",
      label: "人员",
      render: (person) => (
        <div className="min-w-0">
          <div className="truncate font-medium text-ink">{person.name}</div>
          <div className="truncate text-[11px] text-muted">{person.namePinyinAbbr || "--"}</div>
        </div>
      ),
    },
    {
      key: "mobile",
      label: "联系方式",
      className: "w-[140px]",
      render: (person) => (
        <span className="text-[11px] text-ink-soft">
          {person.mobile || "--"}
          <span className="block truncate text-[11px] text-muted">{person.email || ""}</span>
        </span>
      ),
    },
  ];

  /** 领域命中的用户 id 集合；未选领域为 null（不收窄）。 */
  const realmUserIds = useMemo(() => {
    if (!activeRealm) return null;
    return new Set(
      (realmUserBindings.data ?? [])
        .filter((binding) => binding.realmId === activeRealm)
        .map((binding) => binding.userId),
    );
  }, [activeRealm, realmUserBindings.data]);

  /** 选中组织子树命中的用户 id 集合；未选组织为 null。选了领域时只认该领域下的任职。 */
  const orgUserIds = useMemo(() => {
    if (!activeOrg) return null;
    const orgIds = new Set(subtreeIds(orgs, activeOrg));
    return new Set(
      (orgUserBindings.data ?? [])
        .filter((binding) => orgIds.has(binding.orgId))
        .filter((binding) => !activeRealm || binding.realmId === activeRealm)
        .map((binding) => binding.userId),
    );
  }, [activeOrg, activeRealm, orgs, orgUserBindings.data]);

  /** 领域与组织同时选中时取交集，折成 `id` 的 is_in 条件。不含统计卡桶条件，列表与逐桶计数复用。 */
  const scopeQuery = useMemo<PageQuery>(() => {
    let ids: string[] | null = null;
    if (realmUserIds && orgUserIds) ids = [...realmUserIds].filter((id) => orgUserIds.has(id));
    else if (realmUserIds) ids = [...realmUserIds];
    else if (orgUserIds) ids = [...orgUserIds];
    return ids ? idInQuery(ids) : {};
  }, [realmUserIds, orgUserIds]);
  const scopeKey = JSON.stringify(scopeQuery);

  /** 统计卡选中桶 → 列表 / 计数查询条件。 */
  const statCondition = useMemo<PageQuery>(() => {
    switch (statBucket) {
      case "on":
        return { enabled: true };
      case "off":
        return { enabled: false };
      case "locked":
        return { locked: true };
      default:
        return {};
    }
  }, [statBucket]);

  const extraQuery = useMemo<PageQuery>(
    () => ({ ...scopeQuery, ...statCondition }),
    [scopeQuery, statCondition],
  );

  /**
   * 逐桶服务端计数：与列表同口径（statFilters 已含 extraQuery=领域/组织收窄+选中桶，再叠加
   * 当前关键字/条件行/列筛选/分组）。只以 statFilters 一份条件为 key：此前并列 scopeKey 会在
   * 切领域时先按新 scope 发一轮、再按回传的 statFilters 发一轮，同一个数打两遍请求。
   */
  const statFiltersKey = JSON.stringify(statFilters);
  const statCounts = useQuery({
    queryKey: ["user", "stat-counts", statFiltersKey],
    queryFn: async () => {
      const base = { ...(statFilters ?? {}) };
      const [all, on, off, locked] = await Promise.all([
        userApi.count({ ...base }),
        userApi.count({ ...base, enabled: true }),
        userApi.count({ ...base, enabled: false }),
        userApi.count({ ...base, locked: true }),
      ]);
      return { all, on, off, locked };
    },
    enabled: statFilters !== null,
    staleTime: 5_000,
  });
  const counts = statCounts.data;

  /** 分母：全范围无条件总数（仅领域 / 组织收窄，不叠加当前筛选），不随关键字 / 列筛选 / 分组收窄。 */
  const statTotals = useQuery({
    queryKey: ["user", "stat-totals", scopeKey],
    queryFn: async () => {
      const base = { ...scopeQuery };
      const [all, on, off, locked] = await Promise.all([
        userApi.count({ ...base }),
        userApi.count({ ...base, enabled: true }),
        userApi.count({ ...base, enabled: false }),
        userApi.count({ ...base, locked: true }),
      ]);
      return { all, on, off, locked };
    },
    staleTime: 30_000,
  });
  const totals = statTotals.data;

  const toggleBucket = (bucket: "on" | "off" | "locked") =>
    setStatBucket((prev) => (prev === bucket ? null : bucket));

  const statCards = (
    <StatCardRow storageKey="adm-users-stats" title="账号概览">
      <StatCard
        label="全部账号"
        value={counts?.all ?? "--"}
        denominator={totals?.all}
        suffix="个"
        icon={<Users size={15} />}
        footer="当前领域 / 组织可见范围"
      />
      <StatCard
        label="启用"
        value={counts?.on ?? "--"}
        denominator={totals?.on}
        suffix="个"
        icon={<ShieldCheck size={15} />}
        accent="success"
        active={statBucket === "on"}
        onPress={() => toggleBucket("on")}
        footer={statBucket === "on" ? "筛选中 · 再点一次取消" : "点击只看启用账号"}
      />
      <StatCard
        label="停用"
        value={counts?.off ?? "--"}
        denominator={totals?.off}
        suffix="个"
        icon={<UserX size={15} />}
        accent="danger"
        active={statBucket === "off"}
        onPress={() => toggleBucket("off")}
        footer={statBucket === "off" ? "筛选中 · 再点一次取消" : "点击只看停用账号"}
      />
      <StatCard
        label="已锁定"
        value={counts?.locked ?? "--"}
        denominator={totals?.locked}
        suffix="个"
        icon={<Lock size={15} />}
        accent="warn"
        active={statBucket === "locked"}
        onPress={() => toggleBucket("locked")}
        footer={statBucket === "locked" ? "筛选中 · 再点一次取消" : "点击只看锁定账号"}
      />
    </StatCardRow>
  );

  const columns: CrudColumn<AdmUserVo>[] = [
    {
      key: "name",
      label: "登录名 / 昵称",
      filter: {
        fields: [
          { label: "登录名", field: "name", type: "text", required: true, placeholder: "登录名包含…" },
          { label: "昵称", field: "nick_name", type: "text", required: false, placeholder: "昵称包含…" },
        ],
      },
      render: (row) => (
        <div className="flex items-center gap-2.5">
          <UserAvatar src={row.accountAvatar} name={row.nickName?.trim() || row.name} size="sm" />
          <div className="min-w-0">
            <div className="truncate font-medium text-ink">{row.name}</div>
            <div className="mt-0.5 truncate text-[11px] text-muted">{row.nickName?.trim() || "--"}</div>
          </div>
        </div>
      ),
    },
    {
      key: "personId",
      label: "人员档案",
      filter: {
        options: (personsQuery.data ?? []).map((person) => ({
          value: person.id,
          label: person.name,
        })),
        // 数据库值筛选试点：按当前范围从 /adm/user/search/values 取实际出现过的人员 id
        dbValues: true,
      },
      className: "whitespace-nowrap",
      render: (row) => {
        if (!row.personId) {
          return (
            <span
              className="text-muted"
              title="纯账号：外部认证、系统账号或机器人，不挂在人员档案上"
            >
              纯账号
            </span>
          );
        }
        const person = personById.get(row.personId);
        if (!person) return <span className="text-muted">{shortId(row.personId)}</span>;
        return <span className="text-ink-soft">{person.name}</span>;
      },
    },
    {
      key: "code",
      // 组合列：编码类型在上、编码在下，标题、子筛选与排序字段同序（规范 §3 第 11/13 条）。
      label: "编码类型 / 编码",
      filter: {
        fields: [
          {
            label: "编码类型",
            field: "code_type_id",
            type: "id",
            required: false,
            options: (allCodeTypesQuery.data ?? []).map((type) => ({ value: type.id, label: type.name })),
            // 数据库值筛选：编码类型服务端去重取值；options 只负责值→名称映射
            dbValues: true,
          },
          { label: "编码", field: "code", type: "text", required: false, placeholder: "编码包含…" },
        ],
      },
      // 显式声明与展示同序的排序字段组：编码类型 + 编码整组同向升降
      sortFields: ["code_type_id", "code"],
      className: "whitespace-nowrap",
      render: (row) => {
        if (!row.code && !row.codeTypeId) return <span className="text-muted">--</span>;
        const type = row.codeTypeId ? codeTypeName.get(row.codeTypeId) : undefined;
        return (
          <span className="inline-flex flex-col">
            <span className="text-[11px] text-muted">
              {row.codeTypeId ? (type ?? shortId(row.codeTypeId)) : "无类型"}
            </span>
            <code className="font-mono text-[12px] text-ink-soft">{row.code || "--"}</code>
          </span>
        );
      },
    },
    {
      key: "mobile",
      label: "手机号 / 邮箱",
      filter: {
        fields: [
          { label: "手机号", field: "mobile", type: "text", required: false, placeholder: "手机号包含…" },
          { label: "邮箱", field: "email", type: "text", required: false, placeholder: "邮箱包含…" },
        ],
      },
      className: "whitespace-nowrap",
      render: (row) => (
        <span className="inline-flex flex-col">
          <span className="text-ink-soft">{row.mobile || "--"}</span>
          <span className="text-[11px] text-muted">{row.email || "--"}</span>
        </span>
      ),
    },
    {
      key: "realName",
      label: "姓名 / 身份证",
      filter: {
        fields: [
          { label: "姓名", field: "real_name", type: "text", required: false, placeholder: "姓名包含…" },
          { label: "身份证", field: "id_card", type: "text", required: false, placeholder: "身份证号包含…" },
        ],
      },
      className: "whitespace-nowrap",
      render: (row) => {
        if (!row.realName && !row.idCard) return <span className="text-muted">未实名</span>;
        return (
          // 单元格宽度由身份证号（最长那行）决定，徽标贴这一行的右缘，右端与身份证号对齐
          <span className="inline-flex flex-col">
            <span className="flex items-baseline justify-between gap-2">
              <span className="text-ink-soft">{row.realName || "--"}</span>
              <Badge tone={row.realNameVerified ? "success" : "warn"} className="shrink-0">
                {row.realNameVerified ? "已核验" : "待核验"}
              </Badge>
            </span>
            <code className="block font-mono text-[11px] text-muted">{row.idCard || "--"}</code>
          </span>
        );
      },
    },
    {
      key: "locked",
      label: "锁定",
      type: "boolean",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => (
        <span className="inline-flex flex-col gap-0.5">
          <Badge tone={row.locked ? "danger" : "success"}>{row.locked ? "已锁定" : "正常"}</Badge>
          {row.locked && row.lockUntilMs ? (
            <span className="text-[11px] text-muted">锁至 {formatMs(row.lockUntilMs).slice(5, 16)}</span>
          ) : row.locked ? (
            <span className="text-[11px] text-muted">永久锁定</span>
          ) : row.failCount > 0 ? (
            <span className="text-[11px] text-warn">失败 {row.failCount} 次</span>
          ) : null}
        </span>
      ),
    },
    { key: "lastLoginMs", label: "最近登录", type: "datetime", filter: true },
    { key: "createMs", label: "创建时间", type: "datetime", filter: true },
    { key: "enabled", label: "启用", filter: true, toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "name",
      label: "登录名",
      required: true,
      placeholder: "4-32 位，字母开头，可含数字与下划线",
      validate: (value) =>
        /^[A-Za-z][A-Za-z0-9_]{3,31}$/.test(String(value ?? "").trim())
          ? null
          : "登录名需 4-32 位，字母开头，只含字母、数字与下划线",
    },
    { name: "nickName", label: "昵称", placeholder: "展示用，可重复" },
    {
      name: "accountAvatar",
      label: "头像",
      span: 2,
      render: (value, onChange, values) => (
        <AvatarPicker
          value={typeof value === "string" ? value : undefined}
          name={String(values.nickName ?? values.name ?? "")}
          onChange={(next) => onChange(next)}
        />
      ),
      hint: "上传后自动落到 oss-rs-svr，库里存相对路径；不设头像时列表回落到昵称首字。",
    },
    {
      name: "wxAvatar",
      label: "第三方头像",
      span: 2,
      // 三个第三方头像只读展示：值来自微信 / QQ / 钉钉登录，不在管理端点上传。
      render: (_value, _onChange, values) => (
        <ThirdPartyAvatars
          wx={typeof values.wxAvatar === "string" ? values.wxAvatar : undefined}
          qq={typeof values.qqAvatar === "string" ? values.qqAvatar : undefined}
          dd={typeof values.ddAvatar === "string" ? values.ddAvatar : undefined}
        />
      ),
      hint: "由第三方登录带回，原样保存；管理端只读。",
    },
    {
      name: "personId",
      label: "关联人员",
      span: 2,
      render: (value, onChange) => (
        <ManagedPicker<AdmPersonVo>
          value={String(value ?? "")}
          onChange={(next) => onChange(next)}
          items={personsQuery.data ?? []}
          rowId={(person) => person.id}
          rowLabel={(person) => person.name}
          rowSearchText={(person) =>
            [person.name, person.namePinyinAbbr, person.mobile, person.email, person.id]
              .filter(Boolean)
              .join(" ")
          }
          rowGroups={(person) => personOrgMap.get(person.id) ?? []}
          realms={pickerRealms}
          rowRealms={(person) => personRealmMap.get(person.id) ?? []}
          treeNodeRealms={(node) => orgRealmMap.get(node.id) ?? []}
          tree={
            // 面板自带领域 tab，左树用全量组织，由 tab 收窄；不跟页面顶部的 tab 绑定。
            orgs.length > 0
              ? orgs.map((org) => ({
                  id: org.id,
                  label: org.name,
                  treeCode: org.treeCode,
                }))
              : undefined
          }
          treeTitle="组织"
          treeEmptyText="还没有组织，无法按组织筛选人员。"
          columns={personColumns}
          title="选择人员"
          placeholder="选择人员（不选为纯账号）"
          loading={personsQuery.isLoading}
          emptyText="还没有人员档案，请先到「人员管理」录入。"
        />
      ),
      hint: personsQuery.data?.length
        ? "选人员档案表示「这个人用这个账号登录」；不选是纯账号（外部认证、系统账号、机器人）。列表里的姓名已遮蔽，按姓名区分人。"
        : "还没有人员档案。先在「人员管理」录入人员，再回来关联；不关联即纯账号。",
    },
    {
      name: "codeTypeId",
      label: "编码类型",
      type: "select",
      options: (allCodeTypesQuery.data ?? []).map((type) => ({
        value: type.id,
        label: type.name,
        disabled: !type.enabled,
      })),
      hint: codeTypesQuery.data?.length
        ? "决定下面的编码是工号还是学号；同一类型下编码唯一。"
        : "还没有编码类型，可先到「用户编码类型」建一个。",
    },
    {
      name: "code",
      label: "编码",
      placeholder: "工号 / 学号，选了类型才填",
      hint: "与编码类型组成唯一键；没有编码的账号可以留空。",
    },
    {
      name: "mobile",
      label: "手机号",
      placeholder: "11 位，可留空",
      hint: "留空表示该账号不用于手机号登录",
      validate: (value) => validateMobile(String(value ?? "")),
    },
    {
      name: "email",
      label: "邮箱",
      placeholder: "可留空",
      hint: "留空表示该账号不用于邮箱登录",
      validate: (value) => validateEmail(String(value ?? "")),
    },
    {
      name: "loginPswd",
      key: "loginPswd-create",
      label: "登录口令",
      type: "password",
      createOnly: true,
      hint: "留空则按「初始密码生成规则」自动生成；填了则明文只在浏览器内做一次 SM3 后提交。",
    },
    {
      name: "loginPswd",
      key: "loginPswd-edit",
      label: "新登录口令",
      type: "password",
      editOnly: true,
      hint: "留空则保持原口令。",
    },
    {
      name: "auditPswd",
      label: "审核口令",
      type: "password",
      hint: "可不填。启用审核功能前留空即可，与登录口令相互独立。",
    },
    {
      name: "payPswd",
      label: "支付口令",
      type: "password",
      hint: "可不填。启用支付功能前留空即可，与登录/审核口令相互独立。",
    },
    { name: "remark", label: "备注", type: "textarea", placeholder: "0-50 字" },
  ];

  const toForm = (row: AdmUserVo): FormValues => ({
    personId: row.personId ?? "",
    codeTypeId: row.codeTypeId ?? "",
    code: row.code ?? "",
    name: row.name,
    nickName: row.nickName ?? "",
    accountAvatar: row.accountAvatar ?? "",
    wxAvatar: row.wxAvatar ?? "",
    qqAvatar: row.qqAvatar ?? "",
    ddAvatar: row.ddAvatar ?? "",
    mobile: row.mobile ?? "",
    email: row.email ?? "",
    loginPswd: "",
    auditPswd: "",
    payPswd: "",
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues, mode: FormMode) => {
    const payload: Record<string, unknown> = {
      name: String(values.name ?? "").trim(),
      nickName: optionalText(values.nickName),
      accountAvatar: optionalText(values.accountAvatar),
      mobile: optionalText(values.mobile),
      email: optionalText(values.email),
      remark: optionalText(values.remark),
    };

    // personId 只在真的选了人员时提交：更新接口把「没传」与「传 null」都当成
    // 未修改（ActiveValue::NotSet），传空串反而会撞 u64 反序列化，所以直接省略。
    const personId = optionalText(values.personId);
    if (personId) payload.personId = personId;

    const codeTypeId = optionalText(values.codeTypeId);
    if (codeTypeId) payload.codeTypeId = codeTypeId;
    const code = optionalText(values.code);
    if (code) payload.code = code;

    // 三套口令各自独立：谁填了就单独算一次 SM3 提交，绝不互相复用。
    // 组合码由服务端在写库钩子里随机生成并覆盖，客户端传的 *Salt 一律被忽略，
    // 所以这里不发送任何盐字段，免得请求看起来像「客户端可以指定组合码」。
    const attachPswd = (field: string) => {
      const plain = optionalText(values[field]);
      if (!plain) return;
      payload[field] = sm3(plain);
    };

    if (mode === "create") {
      attachPswd("loginPswd");
      attachPswd("auditPswd");
      attachPswd("payPswd");
      // 审核 / 支付留空时显式提交空串，与「没传」区分开（新增时列是 NOT NULL）
      if (!payload.auditPswd) payload.auditPswd = "";
      if (!payload.payPswd) payload.payPswd = "";
    } else {
      attachPswd("loginPswd");
      attachPswd("auditPswd");
      attachPswd("payPswd");
    }
    return payload;
  };

  const openRoles = async (row: AdmUserVo) => {
    try {
      const detail = await userApi.get(row.id);
      setRoleUser(detail ?? row);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "读取用户详情失败");
    }
  };

  const openUnlock = (row: AdmUserVo) => {
    setUnlockReason("");
    setUnlockTarget(row);
  };

  const confirmUnlock = async () => {
    if (!unlockTarget) return;
    const reason = unlockReason.trim();
    if (!reason) return;
    setUnlocking(true);
    try {
      await userApi.unlock(unlockTarget.id, reason);
      toast.success(`已解锁「${unlockTarget.name}」`);
      await queryClient.invalidateQueries({ queryKey: ["user"] });
      setUnlockTarget(null);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "解锁失败");
    } finally {
      setUnlocking(false);
    }
  };

  const resetPassword = async (row: AdmUserVo) => {
    const ok = await confirm({
      title: "重置登录口令",
      description: `确定按当前初始密码生成规则重置「${row.name}」的登录口令？重置后该账号下次登录需立即修改。`,
      confirmText: "重置",
      tone: "danger",
    });
    if (!ok) return;
    try {
      const result = await userApi.resetPassword(row.id);
      if (result) setGenerated(result);
      else toast.success(`已重置「${row.name}」的登录口令`);
      await queryClient.invalidateQueries({ queryKey: ["user"] });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "重置口令失败");
    }
  };

  const saveUserLimit = async (userId: string, value: number | null) => {
    setLimitSaving(true);
    try {
      const saved = await onlineUserApi.saveUserLimit(userId, value);
      toast.success(
        value === null
          ? "已恢复全局默认上限"
          : `已设置上限 ${Number(saved?.maxOnlinePerUser ?? 0) === 0 ? "不限制" : saved?.maxOnlinePerUser}`,
      );
      setLimitTarget(null);
      await queryClient.invalidateQueries({ queryKey: ["online-user", "user-limit"] });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "保存上限失败");
    } finally {
      setLimitSaving(false);
    }
  };

  const saveSessionTtl = async (userId: string, ttlMs: number | null, idleMs: number | null) => {
    setSessionSaving(true);
    try {
      await userApi.saveSessionTtl(userId, ttlMs, idleMs);
      toast.success(
        ttlMs === null && idleMs === null ? "已恢复全局默认有效期" : "已保存该账号会话有效期",
      );
      setSessionTarget(null);
      await queryClient.invalidateQueries({ queryKey: [userApi.prefix] });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "保存会话有效期失败");
    } finally {
      setSessionSaving(false);
    }
  };

  /** 新建时口令留空：创建完成后按规则生成一次，把明文交给管理员；填了口令就不覆盖。 */
  const afterCreate = async (values: FormValues, created: AdmUserVo) => {
    if (String(values.loginPswd ?? "").trim()) return;
    try {
      const result = await userApi.generateInitPassword(created.id);
      if (result) setGenerated(result);
      else toast.success("账号已创建");
    } catch (error) {
      // 表单已经提交成功，这里失败不能回滚；明确提示管理员去行内「重置口令」补生成。
      toast.error(
        error instanceof Error
          ? `账号已创建，但生成初始口令失败：${error.message}`
          : "账号已创建，但生成初始口令失败，请用行内「重置口令」重试",
      );
    }
  };

  return (
    <>
      <CrudPage<AdmUserVo>
        title="用户管理"
        importConfig={importConfig}
        subtitle="账号用于登录，人员档案在「人员管理」维护，一个人可以有多个账号。列表中的手机号、邮箱、证件号和姓名默认隐藏，编辑时显示完整内容。"
        prefix="/adm/user"
        columns={columns}
        fields={fields}
        itemLabel={(row) => row.name}
        defaultOrderBy="update_ms:desc"
        toolbarExtra={
          <>
            <Button variant="secondary" onClick={() => setAddOpen(true)}>
              <Plus size={15} /> 关联已有账号
            </Button>
            <Button variant="ghost" onClick={() => setRuleOpen(true)}>
              初始密码规则
            </Button>
          </>
        }
        searchPlaceholder="搜索登录名 / 昵称 / 手机号 / 邮箱 / 身份证 / 实名 / 编码 / 备注"
        extraQuery={extraQuery}
        statCards={statCards}
        onResetFilters={() => setStatBucket(null)}
        extraFilterActive={statBucket !== null}
        onStatFiltersChange={setStatFilters}
        tabs={
          showRealmTabs
            ? {
                ariaLabel: "领域",
                options: activeRecords(realms).map((realm) => ({ value: realm.id, label: realm.name })),
                selected: activeRealm,
                onSelect: setRealmTab,
              }
            : undefined
        }
        sidePanel={
          orgs.length > 0 ? (
            <ScopePanel
              scope={orgScope}
              selected={activeOrg}
              onSelect={setOrgSelected}
              className="lg:w-full"
            />
          ) : undefined
        }
        selection={
          canBatchEnabled
            ? {
                batchActions: ({ keys, clear, reload }) => {
                  const runBatch = async (enabled: boolean) => {
                    if (batchBusy || keys.length === 0) return;
                    // 批量停用选中了当前登录账号时直接提示并终止，不进入确认与提交；
                    // 后端同样会以「不能停用当前登录账号」拒绝。
                    if (!enabled && session?.userId && keys.includes(session.userId)) {
                      toast.error("不能停用当前登录账号", "请取消勾选当前登录账号后再执行批量停用");
                      return;
                    }
                    const action = enabled ? "启用" : "停用";
                    const ok = await confirm({
                      title: `批量${action}账号`,
                      description: enabled
                        ? `将启用选中的 ${keys.length} 个账号，启用后可正常登录。`
                        : `将停用选中的 ${keys.length} 个账号，停用后这些账号将无法再登录，已登录的会话会被立即强制下线。`,
                      confirmText: `确认${action}`,
                      tone: enabled ? "primary" : "danger",
                    });
                    if (!ok) return;
                    setBatchBusy(true);
                    try {
                      const result = await userApi.batchEnabled(keys, enabled);
                      const updated = result?.updated ?? 0;
                      if (updated === 0) {
                        toast.info(`所选账号已经是${enabled ? "启用" : "停用"}状态`);
                      } else {
                        toast.success(`已${action} ${updated} 个账号`);
                      }
                      clear();
                      reload();
                      void queryClient.invalidateQueries({ queryKey: ["user"] });
                    } catch (error) {
                      toast.error(error instanceof Error ? error.message : `批量${action}失败，请稍后重试`);
                    } finally {
                      setBatchBusy(false);
                    }
                  };
                  return (
                    <>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={batchBusy}
                        onClick={() => void runBatch(true)}
                      >
                        批量启用
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        disabled={batchBusy}
                        onClick={() => void runBatch(false)}
                      >
                        批量停用
                      </Button>
                    </>
                  );
                },
              }
            : undefined
        }
        emptyDescription="种子带 admin（系统管理员）、super（平台管理员）、owl（审计员）、system（纯账号）四个账号；都在这里维护。"
        toForm={toForm}
        toPayload={toPayload}
        // 删除收进「更多操作」菜单，但仍走 CrudPage 内置的审核口令 + 确认弹窗。
        canDelete={false}
        afterCreate={(values, created) => void afterCreate(values, created)}
        rowActions={(row) => (
          <>
            <Button size="sm" variant="ghost" onClick={() => void openRoles(row)}>
              <UserCog size={13} /> 角色
            </Button>
            {row.locked && (
              <Button size="sm" variant="ghost" onClick={() => openUnlock(row)}>
                <LockOpen size={13} /> 解锁
              </Button>
            )}
          </>
        )}
        rowMore={(row, helpers) => (
          <RowActionsMenu
            items={[
              {
                key: "limit",
                label: "设置上限",
                icon: Gauge,
                onSelect: () => setLimitTarget(row),
              },
              {
                key: "session-ttl",
                label: "会话有效期",
                icon: Clock,
                onSelect: () => setSessionTarget(row),
              },
              {
                key: "reset-password",
                label: "重置口令",
                icon: KeyRound,
                onSelect: () => void resetPassword(row),
              },
              {
                key: "remove-binding",
                label: "从领域/组织移除",
                icon: LogOut,
                onSelect: () => setRemoveTarget(row),
              },
              {
                key: "delete",
                label: "删除",
                icon: Trash2,
                danger: true,
                onSelect: () => void helpers.remove(row),
              },
            ]}
        />
        )}
      />

      <UserRolesDrawer
        user={roleUser}
        onClose={() => setRoleUser(null)}
        onSaved={() => void queryClient.invalidateQueries({ queryKey: ["user"] })}
      />

      <AddUsersModal
        open={addOpen}
        onClose={() => setAddOpen(false)}
        // 候选只给启用账号：停用账号不该再被加进领域或组织。
        users={(pickerUsersQuery.data ?? []).filter((user) => user.enabled)}
        persons={personById}
        realms={realms}
        activeRealm={activeRealm}
        orgs={orgs}
        realmOrgBindings={realmOrgBindings.data ?? []}
        realmUserBindings={realmUserBindings.data ?? []}
        orgUserBindings={orgUserBindings.data ?? []}
        loading={pickerUsersQuery.isLoading || orgsQuery.isLoading}
      />

      <Modal
        open={Boolean(unlockTarget)}
        onClose={() => {
          if (!unlocking) setUnlockTarget(null);
        }}
        title="解锁账号"
        description={
          unlockTarget
            ? `确定解锁「${unlockTarget.name}」？解锁原因会写入锁定日志。管理端只允许解锁，不允许手工锁定。`
            : undefined
        }
        width="max-w-[460px]"
        footer={
          <>
            <Button variant="ghost" onClick={() => setUnlockTarget(null)} disabled={unlocking}>
              取消
            </Button>
            <Button
              variant="primary"
              onClick={() => void confirmUnlock()}
              disabled={unlocking || !unlockReason.trim()}
            >
              {unlocking ? "解锁中…" : "解锁"}
            </Button>
          </>
        }
      >
        <label className="block text-[12.5px] text-ink-soft">
          解锁原因
          <Input
            className="mt-1.5"
            value={unlockReason}
            onChange={(event) => setUnlockReason(event.target.value)}
            placeholder="必填，最多 100 字"
            maxLength={100}
            disabled={unlocking}
            autoFocus
          />
        </label>
      </Modal>

      <UserLimitModal
        user={limitTarget}
        saving={limitSaving}
        onClose={() => setLimitTarget(null)}
        onSave={(userId, value) => void saveUserLimit(userId, value)}
      />

      <SessionTtlModal
        user={sessionTarget}
        saving={sessionSaving}
        onClose={() => setSessionTarget(null)}
        onSave={(userId, ttl, idle) => void saveSessionTtl(userId, ttl, idle)}
      />

      <RemoveBindingModal
        user={removeTarget}
        realms={realms}
        orgs={orgs}
        realmUserBindings={realmUserBindings.data ?? []}
        orgUserBindings={orgUserBindings.data ?? []}
        onClose={() => setRemoveTarget(null)}
        onRemoved={() => void queryClient.invalidateQueries({ queryKey: ["user"] })}
      />

      <InitPasswordRuleModal open={ruleOpen} onClose={() => setRuleOpen(false)} />

      <GeneratedPasswordModal value={generated} onClose={() => setGenerated(null)} />
    </>
  );
}
