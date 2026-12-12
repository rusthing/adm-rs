import { useEffect, useMemo, useState, type Dispatch, type SetStateAction } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { roleApi, roleAppScopeApi, roleMenuApi, rolePermApi } from "@/lib/api";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { LinkedGroupSelector } from "@/components/crud/linked-group";
import { LinkedMenuSelector } from "@/components/crud/linked-menu";
import { treeGroupQuery } from "@/components/crud/scope";
import { Badge, Button, Checkbox, PageHeader, Spinner } from "@/components/ui/primitives";
import { Drawer, useToast } from "@/components/ui/overlay";
import { useAuth } from "@/auth/AuthContext";
import { RoleGroupsPage } from "@/pages/RoleGroupsPage";
import type { AdmRoleVo, FormValues } from "@/lib/types";
import {
  useAllAppOptions,
  useAllRoleGroupOptions,
  useAppOptions,
  useMenuOptions,
  usePermGroupOptions,
  usePermOptions,
  useRoleGroupOptions,
} from "@/lib/queries";
import { cn, shortId } from "@/lib/utils";
import { AppWindow, Menu as MenuIcon, ShieldCheck } from "lucide-react";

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
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12px] leading-relaxed text-warn">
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
      await refreshAuthz();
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
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12px] leading-relaxed text-warn">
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
 * 应用范围抽屉：维护角色的应用白名单（adm_role_app_scope）。
 *
 * 显式勾选优先；一个都不勾时按角色已授权菜单所属应用推导；多角色取并集。
 * 这里只保存绑定差异；可见结果由 adm 的目录接口与 `/me` 菜单共同决定。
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

  const bindingsQuery = useQuery({
    queryKey: ["role-app-scope", "by-role", role?.id],
    queryFn: () => roleAppScopeApi.list({ roleId: role!.id }),
    enabled: open,
  });
  // 用全量应用：停用应用的历史绑定也要能在这里取消，否则保存时会误删。
  const appsQuery = useAllAppOptions(open);
  const apps = appsQuery.data ?? [];

  useEffect(() => {
    setSelected(new Set());
  }, [role?.id]);

  useEffect(() => {
    if (!bindingsQuery.data) return;
    setSelected(new Set(bindingsQuery.data.map((binding) => binding.appId)));
  }, [bindingsQuery.data]);

  const save = async () => {
    if (!role) return;
    setSaving(true);
    try {
      const bindings = bindingsQuery.data ?? [];
      const original = new Set(bindings.map((binding) => binding.appId));
      const added = [...selected].filter((id) => !original.has(id));
      const removed = bindings.filter((binding) => !selected.has(binding.appId));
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
      await bindingsQuery.refetch();
      toast.error(error instanceof Error ? error.message : "保存应用范围失败，已重新读取当前绑定");
    } finally {
      setSaving(false);
    }
  };

  const loading = bindingsQuery.isLoading || appsQuery.isLoading;
  const allSelected = apps.length > 0 && apps.every((app) => selected.has(app.id));
  const someSelected = selected.size > 0 && !allSelected;
  const savedAppIds = new Set((bindingsQuery.data ?? []).map((binding) => binding.appId));
  const savedCount = savedAppIds.size;
  const dirty =
    selected.size !== savedCount || [...selected].some((appId) => !savedAppIds.has(appId));
  const resetToInherited = () => setSelected(new Set());

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title={`应用范围 · ${role?.name ?? ""}`}
      description="设置该角色在桌面中可见的应用；保存后对该角色的所有用户生效。"
      width="w-full max-w-[620px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button variant="primary" onClick={() => void save()} disabled={saving || loading}>
            {saving
              ? "保存中…"
              : selected.size === 0
                ? "保存并恢复未设置"
                : `保存（${selected.size} 个应用）`}
          </Button>
        </>
      }
    >
      {loading ? (
        <Spinner />
      ) : apps.length === 0 ? (
        <div className="rounded-xl border border-warn/30 bg-warn-soft px-3.5 py-3 text-[12px] leading-relaxed text-warn">
          还没有应用。请先到「应用管理」创建，再回来配置可见范围。
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col gap-3">
          <div
            className={cn(
              "rounded-lg border px-3.5 py-3",
              selected.size === 0 ? "border-info/30 bg-info-soft/60" : "border-line bg-sunken",
            )}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <span className="text-[13px] font-medium text-ink" role="status">
                  当前：{savedCount === 0 ? "未设置（按菜单推导）" : `已设置 ${savedCount} 个应用`}
                </span>
                {dirty && (
                  <Badge tone="warn">
                    待保存：{selected.size === 0 ? "未设置" : `${selected.size} 个应用`}
                  </Badge>
                )}
              </div>
              <Button
                size="xs"
                variant="ghost"
                onClick={resetToInherited}
                disabled={saving || loading || selected.size === 0}
                title="清空勾选；点击底部保存后删除显式应用范围"
              >
                恢复未设置
              </Button>
            </div>
            <p className="mt-1.5 text-[12px] leading-5 text-ink-soft">
              {selected.size === 0
                ? "保存后删除显式应用范围，按已授权且启用、可见菜单所属应用取并集；生活、设置、关于等无菜单应用不会自动出现。"
                : "只显示勾选的应用，不再按菜单自动补充；未勾选的应用即使已有菜单权限，也不会出现在桌面。"}
            </p>
          </div>
          <div className="flex items-center justify-between gap-3 border-b border-line pb-2">
            <Checkbox
              checked={allSelected}
              indeterminate={someSelected}
              disabled={saving}
              onChange={(checked) =>
                setSelected(checked ? new Set(apps.map((app) => app.id)) : new Set())
              }
              label={`全选：全部 ${apps.length} 个应用`}
            />
            <span className="text-[11px] text-muted">已选 {selected.size} / {apps.length}</span>
          </div>
          <div className="flex min-h-0 flex-1 flex-col gap-0.5 overflow-y-auto">
            {apps.map((app) => (
              <div
                key={app.id}
                className="flex items-center rounded-lg px-2 py-1.5 hover:bg-row-hover"
              >
                <Checkbox
                  checked={selected.has(app.id)}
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

export function RolesPage() {
  const toast = useToast();
  const [tab, setTab] = useState<RolesTab>("roles");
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
      className: "whitespace-nowrap",
      render: (row) => <span className="font-medium text-ink">{row.name}</span>,
    },
    {
      key: "groupId",
      label: "角色分组",
      className: "whitespace-nowrap",
      render: (row) => groupName.get(row.groupId) ?? shortId(row.groupId),
    },
    {
      key: "remark",
      label: "备注",
      truncate: true,
      truncateClassName: "max-w-[320px] max-[1400px]:max-w-[180px]",
    },
    { key: "enabled", label: "启用", className: "whitespace-nowrap", toggle: {} },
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
      hint: groupsQuery.data?.length ? "角色按分组唯一（groupId + name）。" : "还没有启用的角色分组，请先到「角色分组」创建或启用。",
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
        subtitle="角色决定账号能做什么、能看哪些页面，按分组管理。"
      />
      <div
        role="tablist"
        aria-label="角色管理视图"
        className="mb-4 flex shrink-0 items-center gap-1 border-b border-line"
      >
        {ROLES_TABS.map((option) => {
          const active = tab === option.value;
          return (
            <button
              key={option.value}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setTab(option.value)}
              className={cn(
                "-mb-px inline-flex cursor-pointer items-center border-b-2 px-3 py-2 text-[12.5px] font-medium transition-colors",
                active
                  ? "border-accent text-accent-strong"
                  : "border-transparent text-muted hover:text-ink",
              )}
            >
              {option.label}
            </button>
          );
        })}
      </div>

      <div className={cn("min-h-0 flex-1 flex-col", tab === "roles" ? "flex" : "hidden")}>
        <CrudPage<AdmRoleVo>
        title="角色管理"
        showHeader={false}
        prefix="/adm/role"
        columns={columns}
        fields={fields}
        itemLabel={(row) => row.name}
        defaultOrderBy="sort_order:asc"
        sortable={{ kind: "number", orderValue: (row) => row.sortOrder, scope: (row) => row.groupId }}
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
        filters={[{ type: "boolean", name: "enabled", label: "启用" }]}
        toForm={toForm}
        toPayload={toPayload}
        rowActions={(row) => (
          <>
            <Button size="sm" variant="ghost" onClick={() => void openPerms(row)}>
              <ShieldCheck size={13} /> 授权
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void openMenus(row)}>
              <MenuIcon size={13} /> 菜单
            </Button>
            <Button size="sm" variant="ghost" onClick={() => void openApps(row)}>
              <AppWindow size={13} /> 应用范围
            </Button>
          </>
        )}
        />
      </div>

      <div className={cn("min-h-0 flex-1 flex-col", tab === "groups" ? "flex" : "hidden")}>
        <RoleGroupsPage embedded />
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