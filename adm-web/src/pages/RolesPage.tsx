import { useEffect, useMemo, useRef, useState, type Dispatch, type SetStateAction } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { activeRecords } from "@/lib/active";
import { roleApi, roleAppScopeApi, roleMenuApi, rolePermApi } from "@/lib/api";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { listImportConfig } from "@/lib/list-import";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import type { PageQuery } from "@/lib/api-types";
import { LinkedGroupSelector } from "@/components/crud/linked-group";
import { LinkedMenuSelector } from "@/components/crud/linked-menu";
import { treeGroupQuery } from "@/components/crud/scope";
import { Badge, Button, Checkbox, PageHeader, Spinner } from "@/components/ui/primitives";
import { TabBar } from "@/components/ui/tabs";
import { Drawer, useToast } from "@/components/ui/overlay";
import { useAuth } from "@/auth/AuthContext";
import { EmbeddedRoleGroupsPage, useRoleGroupStatCards } from "@/pages/RoleGroupsPage";
import { appIdsWithMenus, inheritedVisibleAppIds } from "@/pages/role-app-scope";
import type { AdmRoleVo, FormValues } from "@/lib/types";
import {
  useAllAppOptions,
  useAllMenuOptions,
  useAllRoleGroupOptions,
  useAppOptions,
  useMenuOptions,
  usePermGroupOptions,
  usePermOptions,
  useRoleGroupOptions,
} from "@/lib/queries";
import { cn, shortId } from "@/lib/utils";
import { AppWindow, CheckCircle2, Menu as MenuIcon, ShieldCheck, UsersRound, XCircle } from "lucide-react";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** 勾选集合的单个切换 / 批量增删，权限与菜单两个抽屉共用同一套语义。 */
function toggleIn(setter: Dispatch<SetStateAction<Set<string>>>, id: string) {
  setter((current) => {
    const next = new Set(current);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    return next;
  });
}

function setManyIn(
  setter: Dispatch<SetStateAction<Set<string>>>,
  ids: string[],
  checked: boolean,
) {
  setter((current) => {
    const next = new Set(current);
    for (const id of ids) {
      if (checked) next.add(id);
      else next.delete(id);
    }
    return next;
  });
}

/**
 * 授权抽屉：左侧权限分组树（单选导航），右侧 PermCheckList 列出选中分组（含子分组）
 * 下的权限点，联动选择。只保存 role-perm 差异；菜单授权是另一个独立抽屉。
 */
function RolePermsDrawer({
  role,
  onClose,
  onSaved,
}: {
  role: AdmRoleVo | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const open = Boolean(role);
  const toast = useToast();
  const queryClient = useQueryClient();
  const { refreshAuthz } = useAuth();
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [saving, setSaving] = useState(false);

  const bindingsQuery = useQuery({
    queryKey: ["role-perm", "by-role", role?.id],
    queryFn: () => rolePermApi.list({ roleId: role!.id }),
    enabled: open,
  });
  const permsQuery = usePermOptions(open);
  const groupsQuery = usePermGroupOptions(open);

  // 切换角色时清空勾选，避免绑定尚未返回时沿用上一个角色的状态。
  useEffect(() => {
    setSelected(new Set());
  }, [role?.id]);

  useEffect(() => {
    if (!bindingsQuery.data) return;
    setSelected(new Set(bindingsQuery.data.map((binding) => binding.permId)));
  }, [bindingsQuery.data]);

  const save = async () => {
    if (!role) return;
    setSaving(true);
    try {
      const bindings = bindingsQuery.data ?? [];
      const original = new Set(bindings.map((binding) => binding.permId));
      const added = [...selected].filter((id) => !original.has(id));
      const removed = bindings.filter((binding) => !selected.has(binding.permId));
      await Promise.all([
        ...added.map((permId) => rolePermApi.add({ roleId: role.id, permId })),
        ...removed.map((binding) => rolePermApi.remove(binding.id)),
      ]);
      toast.success(`已更新「${role.name}」的权限（新增 ${added.length}，移除 ${removed.length}）`);
      await queryClient.invalidateQueries({ queryKey: ["role-perm"] });
      // 授权会影响当前用户可见菜单与首页，首页缓存一并失效。
      await queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      // 改的可能正是当前账号所属角色：重新拉一次权限视图，侧栏与页面门禁立即生效。
      await refreshAuthz();
      onSaved();
      onClose();
    } catch (error) {
      // 差异逐条提交，可能部分成功；重新读取绑定让界面回到服务端真实状态。
      await bindingsQuery.refetch();
      toast.error(error instanceof Error ? error.message : "保存权限失败，已重新读取当前绑定");
    } finally {
      setSaving(false);
    }
  };

  const loading = bindingsQuery.isLoading || permsQuery.isLoading || groupsQuery.isLoading;

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={`授权 · ${role?.name ?? ""}`}
      description="左侧选分组，右侧勾选权限；勾选父级会连同下级一起选中。"
      width="w-full max-w-[900px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" onClick={() => void save()} disabled={saving || loading}>
            {saving ? "保存中…" : `保存（${selected.size} 权限）`}
          </Button>
        </>
      }
    >
      {loading ? (
        <Spinner />
      ) : (permsQuery.data ?? []).length === 0 ? (
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-warn">
          还没有权限点。请先到「权限管理」登记接口权限，再回来授权。
        </div>
      ) : (
        <LinkedGroupSelector
          groups={groupsQuery.data ?? []}
          items={permsQuery.data ?? []}
          selectedIds={selected}
          onToggle={(id) => toggleIn(setSelected, id)}
          onSetMany={(ids, checked) => setManyIn(setSelected, ids, checked)}
          renderItem={(perm) => (
            <span className="flex flex-wrap items-baseline gap-x-2">
              {perm.name}
              <code className="font-mono text-[11px] text-muted" title={perm.urns.join("\n")}>
                {perm.urns.join("、")}
              </code>
            </span>
          )}
          leftTitle="权限分组"
          rightTitle="权限"
          leftHint="勾选分组即勾选它和所有子分组下的权限；点名称只切换右侧展示范围。"
          rightHint="选中分组以下按真实层级展开；若没有子分组，这里直接平铺权限。"
          emptyText="该分组下暂无权限点。"
        />
      )}
    </Drawer>
  );
}

/**
 * 菜单抽屉：左栏应用、右栏该应用的菜单树，整组勾选与单节点勾选双向联动。
 * 只保存 role-menu 差异。
 */
function RoleMenusDrawer({
  role,
  onClose,
  onSaved,
}: {
  role: AdmRoleVo | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const open = Boolean(role);
  const toast = useToast();
  const queryClient = useQueryClient();
  const { refreshAuthz } = useAuth();
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [saving, setSaving] = useState(false);
  const [appTab, setAppTab] = useState<string | null>(null);

  const bindingsQuery = useQuery({
    queryKey: ["role-menu", "by-role", role?.id],
    queryFn: () => roleMenuApi.list({ roleId: role!.id }),
    enabled: open,
  });
  const menusQuery = useMenuOptions(open);
  const appsQuery = useAppOptions(open);
  const apps = appsQuery.data ?? [];
  // 左右两栏始终展示：默认停在第一个应用，单应用时也保持同样的布局。
  const activeApp =
    appTab && apps.some((app) => app.id === appTab) ? appTab : apps[0]?.id ?? null;

  useEffect(() => {
    setSelected(new Set());
    setAppTab(null);
  }, [role?.id]);

  useEffect(() => {
    if (!bindingsQuery.data) return;
    setSelected(new Set(bindingsQuery.data.map((binding) => binding.menuId)));
  }, [bindingsQuery.data]);

  const save = async () => {
    if (!role) return;
    setSaving(true);
    try {
      const bindings = bindingsQuery.data ?? [];
      const original = new Set(bindings.map((binding) => binding.menuId));
      const added = [...selected].filter((id) => !original.has(id));
      const removed = bindings.filter((binding) => !selected.has(binding.menuId));
      await Promise.all([
        ...added.map((menuId) => roleMenuApi.add({ roleId: role.id, menuId })),
        ...removed.map((binding) => roleMenuApi.remove(binding.id)),
      ]);
      toast.success(`已更新「${role.name}」的菜单（新增 ${added.length}，移除 ${removed.length}）`);
      await queryClient.invalidateQueries({ queryKey: ["role-menu"] });
      await queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      await queryClient.invalidateQueries({ queryKey: ["/adm/app", "options"] });
      await refreshAuthz();
      // 菜单授权本身就是有菜单应用的可见范围，通知桌面重新拉取应用目录。
      window.dispatchEvent(new CustomEvent("adm:app-directory-changed"));
      onSaved();
      onClose();
    } catch (error) {
      await bindingsQuery.refetch();
      toast.error(error instanceof Error ? error.message : "保存菜单失败，已重新读取当前绑定");
    } finally {
      setSaving(false);
    }
  };

  const loading = bindingsQuery.isLoading || menusQuery.isLoading || appsQuery.isLoading;

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={`菜单 · ${role?.name ?? ""}`}
      description="左侧选应用，右侧勾选可见菜单；保存后立即生效。"
      width="w-full max-w-[820px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" onClick={() => void save()} disabled={saving || loading}>
            {saving ? "保存中…" : `保存（${selected.size} 菜单）`}
          </Button>
        </>
      }
    >
      {loading ? (
        <Spinner />
      ) : (menusQuery.data ?? []).length === 0 ? (
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-warn">
          还没有菜单。请先到「菜单管理」创建，再回来授权。
        </div>
      ) : (
        <LinkedMenuSelector
          apps={apps}
          menus={menusQuery.data ?? []}
          activeApp={activeApp}
          onSelectApp={setAppTab}
          selected={selected}
          onToggle={(id) => toggleIn(setSelected, id)}
          onSetMany={(ids, checked) => setManyIn(setSelected, ids, checked)}
        />
      )}
    </Drawer>
  );
}

/**
 * 应用范围抽屉：有菜单应用展示角色菜单推导结果，无菜单应用维护手工白名单。
 *
 * `adm_role_app_scope` 只控制全局没有菜单的应用；菜单应用的旧绑定在保存时清理。
 * 可见结果由 adm 的目录接口与 `/me` 菜单按同一规则计算，多角色取并集。
 */
function RoleAppsDrawer({
  role,
  onClose,
  onSaved,
}: {
  role: AdmRoleVo | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const open = Boolean(role);
  const toast = useToast();
  const queryClient = useQueryClient();
  const { refreshAuthz } = useAuth();
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [saving, setSaving] = useState(false);
  const initializedRoleRef = useRef<string | null>(null);

  const bindingsQuery = useQuery({
    queryKey: ["role-app-scope", "by-role", role?.id],
    queryFn: () => roleAppScopeApi.list({ roleId: role!.id }),
    enabled: open,
    retry: 0,
  });
  // 用全量应用：停用应用的历史绑定也要能在这里取消，否则保存时会误删。
  const appsQuery = useAllAppOptions(open);
  const apps = appsQuery.data ?? [];
  const allMenusQuery = useAllMenuOptions(open);
  const menuBindingsQuery = useQuery({
    queryKey: ["role-menu", "by-role", role?.id],
    queryFn: () => roleMenuApi.list({ roleId: role!.id }),
    enabled: open,
    retry: 0,
  });
  const menuAppIds = useMemo(
    () => appIdsWithMenus(allMenusQuery.data ?? []),
    [allMenusQuery.data],
  );
  const selectedMenuIds = useMemo(
    () => new Set((menuBindingsQuery.data ?? []).map((binding) => binding.menuId)),
    [menuBindingsQuery.data],
  );
  const inheritedAppIds = useMemo(
    () => inheritedVisibleAppIds(allMenusQuery.data ?? [], selectedMenuIds),
    [allMenusQuery.data, selectedMenuIds],
  );

  useEffect(() => {
    initializedRoleRef.current = null;
    setSelected(new Set());
  }, [role?.id]);

  useEffect(() => {
    if (!role || !bindingsQuery.data || !allMenusQuery.data) return;
    // 只在首次载入该角色时初始化草稿，后台 refetch 不能覆盖用户尚未保存的修改。
    if (initializedRoleRef.current === role.id) return;
    initializedRoleRef.current = role.id;
    // 菜单应用不再属于可编辑白名单；它们的旧绑定在保存时随差异一起清理。
    setSelected(
      new Set(
        bindingsQuery.data
          .map((binding) => binding.appId)
          .filter((appId) => !menuAppIds.has(appId)),
      ),
    );
  }, [role, bindingsQuery.data, allMenusQuery.data, menuAppIds]);

  const loadFailed =
    bindingsQuery.isError ||
    appsQuery.isError ||
    allMenusQuery.isError ||
    menuBindingsQuery.isError;

  const retryLoad = async () => {
    await Promise.all([
      bindingsQuery.refetch(),
      appsQuery.refetch(),
      allMenusQuery.refetch(),
      menuBindingsQuery.refetch(),
    ]);
  };

  const save = async () => {
    if (!role || loadFailed) return;
    setSaving(true);
    try {
      const bindings = bindingsQuery.data ?? [];
      const original = new Set(bindings.map((binding) => binding.appId));
      const added = [...selected]
        .filter((appId) => !menuAppIds.has(appId))
        .filter((id) => !original.has(id));
      // 菜单应用的历史手工行已失效，保存时一并删除；只保留无菜单应用的差异。
      const removed = bindings.filter(
        (binding) => menuAppIds.has(binding.appId) || !selected.has(binding.appId),
      );
      await Promise.all([
        ...added.map((appId) => roleAppScopeApi.add({ roleId: role.id, appId })),
        ...removed.map((binding) => roleAppScopeApi.remove(binding.id)),
      ]);
      toast.success(
        `已更新「${role.name}」的可见应用（新增 ${added.length}，移除 ${removed.length}）`,
      );
      await queryClient.invalidateQueries({ queryKey: ["role-app-scope"] });
      await queryClient.invalidateQueries({ queryKey: ["dashboard"] });
      await refreshAuthz();
      // 联邦内嵌时与 uiam 桌面共享 window；独立站没有监听者，事件自然无人消费。
      window.dispatchEvent(new CustomEvent("adm:app-directory-changed"));
      onSaved();
      onClose();
    } catch (error) {
      const fresh = await bindingsQuery.refetch();
      // 保存可能已部分成功：失败提示后用服务端最新绑定重置草稿，而不是保留旧选择。
      if (fresh.data && allMenusQuery.data) {
        setSelected(
          new Set(
            fresh.data
              .map((binding) => binding.appId)
              .filter((appId) => !menuAppIds.has(appId)),
          ),
        );
      }
      toast.error(error instanceof Error ? error.message : "保存应用范围失败，已重新读取当前绑定");
    } finally {
      setSaving(false);
    }
  };

  const loading =
    bindingsQuery.isLoading ||
    appsQuery.isLoading ||
    allMenusQuery.isLoading ||
    menuBindingsQuery.isLoading;
  const automaticApps = apps.filter((app) => menuAppIds.has(app.id));
  const visibleAutomaticCount = automaticApps.filter(
    (app) => app.enabled && inheritedAppIds.has(app.id),
  ).length;
  const manualApps = apps.filter((app) => !menuAppIds.has(app.id));
  const allSelected = manualApps.length > 0 && manualApps.every((app) => selected.has(app.id));
  const someSelected = selected.size > 0 && !allSelected;
  const bindings = bindingsQuery.data ?? [];
  const savedManualAppIds = new Set(
    bindings
      .map((binding) => binding.appId)
      .filter((appId) => !menuAppIds.has(appId)),
  );
  const legacyBindingCount = bindings.length - savedManualAppIds.size;
  const savedCount = savedManualAppIds.size;
  const dirty =
    selected.size !== savedCount || [...selected].some((appId) => !savedManualAppIds.has(appId));
  const hasChanges = dirty || legacyBindingCount > 0;
  const resetManualApps = () =>
    setSelected((current) => {
      const next = new Set(current);
      for (const app of manualApps) next.delete(app.id);
      return next;
    });

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={`应用范围 · ${role?.name ?? ""}`}
      description="有菜单的应用随菜单授权自动可见；只有无菜单应用需要在这里手动设置。"
      width="w-full max-w-[620px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button
            variant="primary"
            onClick={() => void save()}
            disabled={saving || loading || loadFailed || !hasChanges}
          >
            {saving ? "保存中…" : `保存（手动 ${selected.size} 个应用）`}
          </Button>
        </>
      }
    >
      {loading ? (
        <Spinner />
      ) : loadFailed ? (
        <div className="flex flex-col items-start gap-3 rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-warn">
          <span>应用、菜单或当前授权数据加载失败。为避免误判应用分类，已禁止保存。</span>
          <Button size="xs" variant="secondary" onClick={() => void retryLoad()} disabled={saving}>
            重新加载
          </Button>
        </div>
      ) : apps.length === 0 ? (
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12.5px] leading-relaxed text-warn">
          还没有应用。请先到「应用管理」创建，再回来配置可见范围。
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto pr-1">
          <section aria-labelledby="automatic-apps-title" className="flex flex-col gap-2">
            <div className="rounded-lg border border-info/30 bg-info-soft/60 px-3.5 py-3">
              <div className="flex flex-wrap items-center gap-2">
                <h3 id="automatic-apps-title" className="text-[13px] font-medium text-ink">
                  有菜单的应用 · 随菜单自动
                </h3>
                <Badge tone="info">{visibleAutomaticCount} 个可见</Badge>
              </div>
              <p className="mt-1.5 text-[12.5px] leading-5 text-ink-soft">
                在“菜单”中勾选启用且可见的菜单后自动出现，取消相关菜单后自动隐藏；无需也不能在这里单独设置。
              </p>
            </div>
            <div className="flex flex-col gap-0.5">
              {automaticApps.map((app) => {
                const visible = app.enabled && inheritedAppIds.has(app.id);
                return (
                  <div
                    key={app.id}
                    className="flex items-center justify-between gap-3 rounded-lg px-2 py-1.5 hover:bg-row-hover"
                  >
                    <Checkbox
                      checked={visible}
                      disabled
                      onChange={() => undefined}
                      label={
                        <span className="flex min-w-0 flex-wrap items-baseline gap-x-2">
                          {app.name}
                          <code className="font-mono text-[11px] text-muted">{app.code}</code>
                          {!app.enabled && <span className="text-[11px] text-muted">已停用</span>}
                        </span>
                      }
                    />
                    <Badge tone={visible ? "success" : "neutral"}>
                      {visible ? "菜单已授权" : "暂无有效菜单"}
                    </Badge>
                  </div>
                );
              })}
            </div>
          </section>

          <section aria-labelledby="manual-apps-title" className="flex flex-col gap-2 border-t border-line pt-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 id="manual-apps-title" className="text-[13px] font-medium text-ink">
                  无菜单的应用 · 手动勾选
                </h3>
                <p className="mt-1 text-[12.5px] leading-5 text-muted">
                  生活、设置、关于等没有菜单的应用，只能通过这里授权；未勾选则不显示。
                </p>
              </div>
              <Button
                size="xs"
                variant="ghost"
                onClick={resetManualApps}
                disabled={saving || loading || selected.size === 0}
              >
                清空手动选择
              </Button>
            </div>
            <div className="flex items-center justify-between gap-3 border-b border-line pb-2">
              <Checkbox
                checked={allSelected}
                indeterminate={someSelected}
                disabled={saving || manualApps.length === 0}
                onChange={(checked) =>
                  setSelected(checked ? new Set(manualApps.map((app) => app.id)) : new Set())
                }
                label={`全选无菜单应用（${manualApps.length} 个）`}
              />
              <span className="text-[11px] text-muted">
                已选 {selected.size} / {manualApps.length}
              </span>
            </div>
            {manualApps.length === 0 ? (
              <p className="px-2 py-3 text-[12.5px] text-muted">当前没有无菜单应用。</p>
            ) : (
              <div className="flex flex-col gap-0.5">
                {manualApps.map((app) => (
                  <div
                    key={app.id}
                    className="flex items-center rounded-lg px-2 py-1.5 hover:bg-row-hover"
                  >
                    <Checkbox
                      checked={selected.has(app.id)}
                      disabled={saving}
                      onChange={(checked) => setManyIn(setSelected, [app.id], checked)}
                      label={
                        <span className="flex flex-wrap items-baseline gap-x-2">
                          {app.name}
                          <code className="font-mono text-[11px] text-muted">{app.code}</code>
                          {!app.enabled && <span className="text-[11px] text-muted">已停用</span>}
                        </span>
                      }
                    />
                  </div>
                ))}
              </div>
            )}
          </section>
          {legacyBindingCount > 0 && (
            <p className="rounded-lg bg-warn-soft px-3 py-2 text-[12.5px] leading-5 text-warn" role="status">
              检测到 {legacyBindingCount} 条菜单应用的旧范围记录；保存时会自动清理，此后完全以菜单授权为准。
            </p>
          )}
          {dirty && (
            <span className="sr-only" role="status">
              有 {selected.size} 个无菜单应用待保存
            </span>
          )}
        </div>
      )}
    </Drawer>
  );
}

type RolesTab = "roles" | "groups";

const ROLES_TABS: { value: RolesTab; label: string }[] = [
  { value: "roles", label: "角色" },
  { value: "groups", label: "角色分组" },
];

/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/role`。 */
const importConfig = listImportConfig({
  prefix: "/adm/role",
  title: "角色",
  columns: [
    { label: "分组 ID", field: "groupId", kind: 1, required: true },
    { label: "角色名", field: "name", required: true },
    { label: "备注", field: "remark" },
  ],
});

export function RolesPage() {
  const toast = useToast();
  const [tab, setTab] = useState<RolesTab>("roles");
  const [scopeQuery, setScopeQuery] = useState<PageQuery>({});
  const groupStats = useRoleGroupStatCards();
  const stats = useCrudStatCards({
    prefix: "/adm/role",
    storageKey: "adm-roles-stats",
    title: "角色概览",
    unit: "个",
    scopeQuery,
    buckets: [
      {
        key: "all",
        label: "全部角色",
        query: {},
        icon: <UsersRound size={20} />,
        clickable: false,
        footer: "当前分组可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用角色",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用角色",
      },
    ],
  });
  const [permRole, setPermRole] = useState<AdmRoleVo | null>(null);
  const [menuRole, setMenuRole] = useState<AdmRoleVo | null>(null);
  const [appRole, setAppRole] = useState<AdmRoleVo | null>(null);
  const queryClient = useQueryClient();

  // 左侧分组栏只列启用分组；列表的分组列与表单下拉用全量：分组停用后角色行仍要能翻出分组名，
  // 编辑时当前分组作为「已停用」的当前值保留。
  const groupsQuery = useRoleGroupOptions();
  const allGroupsQuery = useAllRoleGroupOptions();
  const activeGroupIds = useMemo(
    () => new Set((groupsQuery.data ?? []).map((group) => group.id)),
    [groupsQuery.data],
  );

  const groupName = useMemo(() => {
    const map = new Map<string, string>();
    for (const group of allGroupsQuery.data ?? []) map.set(group.id, group.name);
    return map;
  }, [allGroupsQuery.data]);

  const columns: CrudColumn<AdmRoleVo>[] = [
    {
      key: "name",
      label: "角色",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => <span className="font-medium text-ink">{row.name}</span>,
    },
    {
      key: "groupId",
      label: "角色分组",
      filter: {
        options: activeRecords(allGroupsQuery.data).map((group) => ({ value: group.id, label: group.name })),
      },
      className: "whitespace-nowrap",
      render: (row) => groupName.get(row.groupId) ?? shortId(row.groupId),
    },
    {
      key: "remark",
      label: "备注",
      width: 240,
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[320px] max-[1400px]:max-w-[180px]",
    },
    { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "groupId",
      label: "角色分组",
      type: "select",
      required: true,
      options: (allGroupsQuery.data ?? []).map((group) => ({
        value: group.id,
        label: group.name,
        disabled: !activeGroupIds.has(group.id),
      })),
      hint: groupsQuery.data?.length
        ? "角色按分组唯一（groupId + name）。「岗位」分组下的角色用于组织岗位任职（如部门主管），按组织而非按账号分配；权限角色请放在其他分组。"
        : "还没有启用的角色分组，请先到「角色分组」创建或启用。",
    },
    { name: "name", label: "名称", required: true, placeholder: "同一分组内唯一，1-50 字" },
    { name: "remark", label: "备注", type: "textarea", placeholder: "0-50 字" },
  ];

  const toForm = (row: AdmRoleVo): FormValues => ({
    groupId: row.groupId,
    name: row.name,
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    groupId: values.groupId,
    name: String(values.name ?? "").trim(),
    remark: optionalText(values.remark),
  });

  const openPerms = async (row: AdmRoleVo) => {
    try {
      const detail = await roleApi.get(row.id);
      setPermRole(detail ?? row);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "读取角色详情失败");
    }
  };

  const openMenus = async (row: AdmRoleVo) => {
    try {
      const detail = await roleApi.get(row.id);
      setMenuRole(detail ?? row);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "读取角色详情失败");
    }
  };

  const openApps = async (row: AdmRoleVo) => {
    try {
      const detail = await roleApi.get(row.id);
      setAppRole(detail ?? row);
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "读取角色详情失败");
    }
  };

  return (
    <>
      <PageHeader
        title="角色管理"
        subtitle="角色决定账号能做什么、能看哪些页面，按分组管理；「岗位」分组下的角色用于组织岗位任职（按组织分配在岗人）。"
      />
      {tab === "roles" ? stats.statCards : groupStats.statCards}
      <TabBar
        ariaLabel="角色管理视图"
        className="mb-4"
        items={ROLES_TABS.map((option) => ({ key: option.value, label: option.label }))}
        value={tab}
        onChange={setTab}
      />

      <div className={cn("min-h-0 flex-1 flex-col", tab === "roles" ? "flex" : "hidden")}>
        <CrudPage<AdmRoleVo>
        title="角色管理"
        showHeader={false}
        prefix="/adm/role"
        columns={columns}
        extraQuery={stats.extraQuery}
        onStatFiltersChange={stats.onStatFiltersChange}
        onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
        onScopeChange={setScopeQuery}
        fields={fields}
        itemLabel={(row) => row.name}
        defaultOrderBy="sort_order:asc"
        sortable={{
          kind: "number",
          orderValue: (row) => row.sortOrder,
          scope: (row) => row.groupId,
          // 排序列展示的是序号（按当前展示顺序编号），不是组内排序号；跨分组视图不能按组内位置重排编号。
          continuous: true,
        }}
        searchPlaceholder="搜索角色名 / 备注"
        scope={{
          title: "角色分组",
          param: "group_id",
          field: "groupId",
          options: (groupsQuery.data ?? []).map((group) => ({
            value: group.id,
            label: group.name,
            treeCode: group.treeCode,
          })),
          queryFor: (groupId) => treeGroupQuery("group_id", groupId, groupsQuery.data ?? []),
          loading: groupsQuery.isLoading,
          emptyText: "还没有角色分组，请先到「角色分组」创建。",
          hint: "选中分组后只列该分组（含子分组）的角色，新建时自动归入该分组。",
        }}
        toForm={toForm}
        toPayload={toPayload}
        importConfig={importConfig}
        rowActions={(row) => (
          <>
            {/* 行操作收成图标按钮：角色有三个领域动作 + 编辑/删除，文字按钮会把操作列撑到
                319px，右固定组（启用 + 操作）叠上左固定组后 1152 视口就放不下、整张表固定列
                全部失效。图标按钮与 CrudPage 的编辑/删除同一套尺寸（28px），名字进 aria-label
                与 title，鼠标悬停与读屏都能拿到。 */}
            <button
              type="button"
              onClick={() => void openPerms(row)}
              aria-label={`授权「${row.name}」`}
              title={`授权「${row.name}」`}
              className="inline-flex size-7 items-center justify-center rounded-md border border-transparent text-muted transition-colors hover:bg-sunken hover:text-ink"
            >
              <ShieldCheck size={14} />
            </button>
            <button
              type="button"
              onClick={() => void openMenus(row)}
              aria-label={`菜单「${row.name}」`}
              title={`菜单「${row.name}」`}
              className="inline-flex size-7 items-center justify-center rounded-md border border-transparent text-muted transition-colors hover:bg-sunken hover:text-ink"
            >
              <MenuIcon size={14} />
            </button>
            <button
              type="button"
              onClick={() => void openApps(row)}
              aria-label={`应用范围「${row.name}」`}
              title={`应用范围「${row.name}」`}
              className="inline-flex size-7 items-center justify-center rounded-md border border-transparent text-muted transition-colors hover:bg-sunken hover:text-ink"
            >
              <AppWindow size={14} />
            </button>
          </>
        )}
        />
      </div>

      <div className={cn("min-h-0 flex-1 flex-col", tab === "groups" ? "flex" : "hidden")}>
        <EmbeddedRoleGroupsPage stats={groupStats} />
      </div>

      <RolePermsDrawer
        role={permRole}
        onClose={() => setPermRole(null)}
        onSaved={() => void queryClient.invalidateQueries({ queryKey: ["role"] })}
      />
      <RoleMenusDrawer
        role={menuRole}
        onClose={() => setMenuRole(null)}
        onSaved={() => void queryClient.invalidateQueries({ queryKey: ["role"] })}
      />
      <RoleAppsDrawer
        role={appRole}
        onClose={() => setAppRole(null)}
        onSaved={() => void queryClient.invalidateQueries({ queryKey: ["role"] })}
      />
    </>
  );
}