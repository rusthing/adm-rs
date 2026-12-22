/**
 * 选项类列表的统一查询入口。
 *
 * 应用 / 领域 / 分组 / 菜单 / 权限这些列表会被多个页面、侧栏、授权抽屉同时用到。
 * 之前每个调用点各写一个 queryKey（`app/options`、`app/nav-groups`、`app/check-list`…），
 * 同一份数据被重复请求；更糟的是 `CrudPage` 提交后只失效 `[prefix]`（分页列表），
 * 带不走这些别名 key，下拉框会长期停在旧数据上。
 *
 * 统一约定：queryKey 一律 `[<crud 前缀>, "options"]`。
 * `CrudPage` 的 `invalidateQueries({ queryKey: [prefix] })` 按前缀匹配，
 * 会连同选项缓存一起刷新，不需要各页面再手动补失效。
 *
 * ## 停用主体只在其维护页可见
 *
 * 不带 `All` 的 `useXxxOptions` 一律只返回**启用**项，供下拉、tab、分组栏、授权抽屉、
 * 选择器消费；调用方拿到就能直接渲染，不必各自记得筛。规则：
 *
 * - 自身 `enabled = false` 的不返回；
 * - 树形实体（分组 / 组织 / 菜单）**祖先停用则子孙连坐**，见 [`activeTree`]；
 * - 挂在分组下的条目（权限 → 权限分组、角色 → 角色分组）同理，分组不可见则条目不返回；
 *   分组已删除的不算，留给「未分组」兜底；
 * - 菜单还要求所属应用启用。
 *
 * `useAllXxx` 返回含停用项的全量，**只给两类地方用**：主体自己的维护页（要能看到并重新
 * 启用停用项），以及把 id 翻成名称的映射（列表列、日志操作人）。表单下拉里「已保存但已
 * 停用」的当前值由 `CrudPage` 按 `CrudFieldOption.disabled` 单独保留，不走全量。
 */

import { useMemo } from "react";
import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { activeTree } from "@/components/crud/tree-utils";
import {
  appApi,
  menuApi,
  opTypeApi,
  orgApi,
  orgTypeApi,
  orgUserApi,
  permApi,
  permGroupApi,
  personApi,
  personCodeTypeApi,
  personTypeApi,
  realmApi,
  realmOrgApi,
  realmUserApi,
  roleApi,
  roleGroupApi,
  userApi,
} from "./api";
import { shortId } from "./utils";

/** 选项数据变动不频繁，5 分钟足够；真正的新增/改名靠前缀失效立即生效。 */
const OPTION_STALE = 5 * 60_000;

interface HasEnabled {
  enabled: boolean;
}

interface TreeEntity extends HasEnabled {
  id: string;
  treeCode: string;
  name: string;
}

/** 只留启用项；`pick` 必须是模块级函数，保证引用稳定、派生结果不随渲染抖动。 */
function onlyEnabled<T extends HasEnabled>(items: T[]): T[] {
  return items.filter((item) => item.enabled);
}

const permGroupsActive = <T extends TreeEntity>(items: T[]) => activeTree(items);
const roleGroupsActive = <T extends TreeEntity>(items: T[]) => activeTree(items);
const orgsActive = <T extends TreeEntity>(items: T[]) => activeTree(items);

/**
 * 条目自身启用，且所属分组可见。分组已删除（不在 `known` 里）的条目保留，
 * 由展示方归入「未分组（分组已删除）」，不能静默丢掉。
 */
function inActiveGroup<T extends HasEnabled & { groupId: string }>(items: T[], allGroups: TreeEntity[]): T[] {
  const active = new Set(activeTree(allGroups).map((group) => group.id));
  const known = new Set(allGroups.map((group) => group.id));
  return items.filter(
    (item) => item.enabled && (!known.has(item.groupId) || active.has(item.groupId)),
  );
}

/** 菜单：树内祖先全启用（treeCode 只在应用内唯一，按应用隔离），且所属应用启用。 */
function menusActive<T extends TreeEntity & { appId: string }>(
  menus: T[],
  allApps: Array<{ id: string } & HasEnabled>,
): T[] {
  const appIds = new Set(onlyEnabled(allApps).map((app) => app.id));
  return activeTree(menus, (menu) => menu.appId).filter((menu) => appIds.has(menu.appId));
}

/**
 * 从全量查询派生「仅启用」视图：共用同一份缓存，不重复请求。
 * `pick` 必须是模块级函数，`extra` 是它依赖的其它查询结果（引用来自 react-query 缓存，稳定），
 * 两者任一变化才重算，保证返回的数组引用在无数据变化时不抖。
 */
function useActiveView<T, R, X = undefined>(
  query: UseQueryResult<T[], Error>,
  pick: (items: T[], extra: X) => R[],
  extra?: X,
): UseQueryResult<R[], Error> {
  const data = useMemo(
    () => (query.data === undefined ? undefined : pick(query.data, extra as X)),
    [query.data, pick, extra],
  );
  // 展开后 refetch 的返回类型仍是全量列表；派生视图只读 data，这里按目标类型收口。
  return { ...query, data } as UseQueryResult<R[], Error>;
}

export const optionKeys = {
  app: ["/adm/app", "options"] as const,
  realm: ["/adm/realm", "options"] as const,
  menu: ["/adm/menu", "options"] as const,
  perm: ["/adm/perm", "options"] as const,
  role: ["/adm/role", "options"] as const,
  roleGroup: ["/adm/role-group", "options"] as const,
  permGroup: ["/adm/perm-group", "options"] as const,
  opType: ["opType", "options"] as const,
  org: ["/adm/org", "options"] as const,
  orgType: ["/adm/org-type", "options"] as const,
  user: ["/adm/user", "options"] as const,
  person: ["/adm/person", "options"] as const,
  personCodeType: ["/adm/person-code-type", "options"] as const,
  personType: ["/adm/person-type", "options"] as const,
  realmOrg: ["/adm/realm-org", "options"] as const,
  realmUser: ["/adm/realm-user", "options"] as const,
  orgUser: ["/adm/org-user", "options"] as const,
};

/** 应用全量（含停用）：只给应用维护页的名称映射用。 */
export function useAllAppOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.app,
    queryFn: () => appApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 应用列表（仅启用）：侧栏分组、菜单归属、菜单授权清单共用。 */
export function useAppOptions(enabled = true) {
  const apps = useAllAppOptions(enabled);
  return useActiveView(apps, onlyEnabled);
}

/**
 * 领域列表：用户/组织数据域归属与角色领域可见范围选择；应用、菜单、角色、权限不选领域。
 *
 * 除「领域管理」页自己（它直接查 /adm/realm 分页列表）外，所有引用领域的地方
 * 都只应看到启用领域；停用领域一旦出现在 tab / 下拉里，用户选中后数据会被后端
 * 数据范围过滤成空，却看不出原因。这里统一过滤，调用方不必各自记得筛。
 */
export function useRealmOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.realm,
    queryFn: async () => {
      const realms = (await realmApi.list({ _orderBy: "sort_order:asc" })) ?? [];
      return realms.filter((realm) => realm.enabled);
    },
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 菜单全量（含停用）：只给菜单维护页的父节点名称映射用。 */
export function useAllMenuOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.menu,
    queryFn: () => menuApi.list({ _orderBy: "tree_code:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 菜单列表（仅启用，且所属应用启用、祖先菜单启用）：父节点选择、授权清单、路由兜底。 */
export function useMenuOptions(enabled = true) {
  const menus = useAllMenuOptions(enabled);
  const apps = useAllAppOptions(enabled);
  return useActiveView(menus, menusActive, apps.data ?? []);
}

/** 权限全量（含停用）：只给权限维护页的行内 URN 编辑与分组计数用。 */
export function useAllPermOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.perm,
    queryFn: () => permApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 权限点列表（仅启用，且所属权限分组可见）：角色授权抽屉。 */
export function usePermOptions(enabled = true) {
  const perms = useAllPermOptions(enabled);
  const groups = useAllPermGroupOptions(enabled);
  return useActiveView(perms, inActiveGroup, groups.data ?? []);
}

/** 角色列表（仅启用，且所属角色分组可见）：用户角色授权抽屉、首页配置目标角色。 */
export function useRoleOptions(enabled = true) {
  const roles = useQuery({
    queryKey: optionKeys.role,
    queryFn: () => roleApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
  const groups = useAllRoleGroupOptions(enabled);
  return useActiveView(roles, inActiveGroup, groups.data ?? []);
}

/** 岗位角色分组的根节点名称：该分组（含子分组）下的启用角色就是岗位。 */
export const POSITION_ROLE_GROUP_NAME = "岗位";

/**
 * 从启用角色里挑出岗位：角色分组树里根节点「岗位」及其子分组下的角色。
 * 根分组不存在（或已停用，已被 `useRoleGroupOptions` 过滤）时返回空数组，
 * 不退回「全部角色」，避免权限角色混进岗位候选。
 */
function positionRoles<T extends HasEnabled & { groupId: string }>(
  roles: T[],
  groups: TreeEntity[],
): T[] {
  const root = groups.find(
    (group) => group.treeCode.length === 3 && group.name === POSITION_ROLE_GROUP_NAME,
  );
  if (!root) return [];
  const groupIds = new Set(
    groups
      .filter((group) => {
        const extra = group.treeCode.length - root.treeCode.length;
        return extra >= 0 && extra % 3 === 0 && group.treeCode.startsWith(root.treeCode);
      })
      .map((group) => group.id),
  );
  return roles.filter((role) => groupIds.has(role.groupId));
}

/**
 * 岗位角色（仅启用，且位于启用的「岗位」分组及其子分组下）：
 * 组织岗位任职页的岗位下拉、筛选与表单选项都用这一份。
 */
export function usePositionRoleOptions(enabled = true) {
  const roles = useRoleOptions(enabled);
  const groups = useRoleGroupOptions(enabled);
  return useActiveView(roles, positionRoles, groups.data ?? []);
}

/** 角色分组全量（含停用）：只给角色维护页的分组名称映射与表单当前值用。 */
export function useAllRoleGroupOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.roleGroup,
    queryFn: () => roleGroupApi.list({ _orderBy: "tree_code:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 角色分组列表（仅启用，祖先停用则子孙连坐）：角色归属、分组树。 */
export function useRoleGroupOptions(enabled = true) {
  const groups = useAllRoleGroupOptions(enabled);
  return useActiveView(groups, roleGroupsActive);
}

/** 权限分组全量（含停用）：只给权限维护页的主体校验与表单当前值用。 */
export function useAllPermGroupOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.permGroup,
    queryFn: () => permGroupApi.list({ _orderBy: "tree_code:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 权限分组列表（仅启用，祖先停用则子孙连坐）：权限归属、分组树。 */
export function usePermGroupOptions(enabled = true) {
  const groups = useAllPermGroupOptions(enabled);
  return useActiveView(groups, permGroupsActive);
}

/** 操作类型字典（按 sortOrder 升序）：操作日志的类型列与筛选下拉共用。 */
export function useOpTypeOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.opType,
    queryFn: () => opTypeApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 组织树（仅启用，祖先停用则子孙连坐）：父节点选择、成员归属、用户页的组织筛选共用。 */
export function useOrgOptions(enabled = true) {
  const orgs = useQuery({
    queryKey: optionKeys.org,
    queryFn: () => orgApi.list({ _orderBy: "tree_code:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
  return useActiveView(orgs, orgsActive);
}

/** 组织类型全量（含停用）：只给组织维护页的类型列名称映射与表单当前值用。 */
export function useAllOrgTypeOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.orgType,
    queryFn: () => orgTypeApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 组织类型字典（仅启用）：组织表单的分类下拉、组织类型页数量统计。 */
export function useOrgTypeOptions(enabled = true) {
  const types = useAllOrgTypeOptions(enabled);
  return useActiveView(types, onlyEnabled);
}

/**
 * 人员列表（仅启用，按拼音首字母升序）：用户页的「人员档案」列与关联人员下拉共用。
 *
 * 注意：列表接口返回的是 `AdmPersonListVo`，姓名按业务要求回显原值，可直接用作
 * 下拉标签；手机/邮箱/身份证仍是服务端等长遮蔽后的值（`138****8000`），
 * 要用这三项的原值只能走单条详情（编辑表单回显那条路）。
 */
export function usePersonOptions(enabled = true) {
  const persons = useQuery({
    queryKey: optionKeys.person,
    queryFn: () => personApi.list({ _orderBy: "name_pinyin_abbr:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
  return useActiveView(persons, onlyEnabled);
}

/**
 * 用户列表（全量，含停用，按登录名升序）：把 `user_id` 翻成登录名用。
 *
 * 日志表只存 userId，光看短 ID 无法回答「是谁删的」；这个 hook 只取 name 建映射，
 * 不做逐行请求。停用账号的历史记录仍要显示操作人，所以这里**不过滤**停用；
 * 日志筛选下拉走 [`loadUserOptions`]（仅启用）。用户改名后靠 `["/adm/user"]` 前缀失效自动刷新。
 */
export function useUserOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.user,
    queryFn: () => userApi.list({ _orderBy: "name:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 人员编码类型全量（含停用）：只给人员维护页的编码列名称映射用。 */
export function useAllPersonCodeTypeOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.personCodeType,
    queryFn: () => personCodeTypeApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 人员编码类型字典（仅启用）：人员表单的工号 / 学号类型下拉。 */
export function usePersonCodeTypeOptions(enabled = true) {
  const types = useAllPersonCodeTypeOptions(enabled);
  return useActiveView(types, onlyEnabled);
}

/** 人员类型全量（含停用）：只给人员维护页的类型列名称映射用。 */
export function useAllPersonTypeOptions(enabled = true) {
  return useQuery({
    queryKey: optionKeys.personType,
    queryFn: () => personTypeApi.list({ _orderBy: "value:asc" }),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 人员类型字典（仅启用）：人员表单的类型下拉，按旧字典 value 升序。 */
export function usePersonTypeOptions(enabled = true) {
  const types = useAllPersonTypeOptions(enabled);
  return useActiveView(types, onlyEnabled);
}

/**
 * 日志页「用户」筛选的异步选项（仅启用账号）。
 * 日志表只存 userId，展示时统一走 id 缩写，不额外拼接用户详情。
 */
export async function loadUserOptions(): Promise<{ value: string; label: string }[]> {
  const users = await userApi.list({ _orderBy: "name:asc" });
  return users
    .filter((user) => user.enabled)
    .map((user) => ({
      value: user.id,
      label: `${user.name}（${shortId(user.id)}）`,
    }));
}

/**
 * 领域 ↔ 组织 全量绑定：组织页按领域 tab 收窄时，先把领域下的组织 id 取齐，
 * 再折成 `id-op=il` 条件交给检索接口。绑定量小，一次取全量比逐域请求更省。
 */
export function useRealmOrgBindings(enabled = true) {
  return useQuery({
    queryKey: optionKeys.realmOrg,
    queryFn: () => realmOrgApi.list(),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 领域 ↔ 用户 全量绑定：用户页按领域 tab 收窄。 */
export function useRealmUserBindings(enabled = true) {
  return useQuery({
    queryKey: optionKeys.realmUser,
    queryFn: () => realmUserApi.list(),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}

/** 组织 ↔ 用户 全量绑定：用户页左侧组织树选中后，按组织（含子组织）收窄用户。 */
export function useOrgUserBindings(enabled = true) {
  return useQuery({
    queryKey: optionKeys.orgUser,
    queryFn: () => orgUserApi.list(),
    staleTime: OPTION_STALE,
    retry: 0,
    enabled,
  });
}
