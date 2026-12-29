import { useMemo } from "react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { ManagedPicker } from "@/components/picker/ManagedPicker";
import type { PickerColumn } from "@/components/picker/ManagedPicker";
import { shortId } from "@/lib/utils";
import type { AdmOrgUserRoleVo, AdmUserVo, FormValues } from "@/lib/types";
import {
  POSITION_ROLE_GROUP_NAME,
  useOrgOptions,
  usePositionRoleOptions,
  useRoleOptions,
  useUserOptions,
} from "@/lib/queries";
import { Briefcase, UsersRound } from "lucide-react";
import { listImportConfig } from "@/lib/list-import";

/**
 * 组织岗位任职：某人在某组织担任某岗位。
 *
 * 这一页是 OA 审批人的配置面。流程里的 `org_leader`（部门主管）不写死账号，
 * 而是按「发起人所在组织 → 本组织该岗位的在岗人 → 没人就向上找最近配置过的组织」
 * 解析。因此这里维护的每条记录只对**那一个组织**生效：财务部主管只审财务部，
 * 不会因为持有「部门主管」角色就变成全公司所有部门的候选人。
 *
 * 岗位用 ADM 角色表达，但只取「岗位」角色分组（含子分组）下的启用角色：
 * 平台管理员 / 系统管理员 / 审计员这类权限角色不混进岗位候选，服务端写入时
 * 也会校验 role_id 必须属于「岗位」分组。
 */
/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/org-user-role`。 */
const importConfig = listImportConfig({
  prefix: "/adm/org-user-role",
  title: "组织岗位任职",
  columns: [
    { label: "组织 ID", field: "orgId", required: true },
    { label: "岗位 ID", field: "roleId", required: true },
    { label: "在岗人 ID", field: "userId", required: true },
  ],
});

export function OrgUserRolesPage() {
  const orgsQuery = useOrgOptions();
  const rolesQuery = useRoleOptions();
  const positionRolesQuery = usePositionRoleOptions();
  const usersQuery = useUserOptions();

  const orgById = useMemo(
    () => new Map((orgsQuery.data ?? []).map((org) => [org.id, org])),
    [orgsQuery.data],
  );
  const roleById = useMemo(
    () => new Map((rolesQuery.data ?? []).map((role) => [role.id, role])),
    [rolesQuery.data],
  );
  const userById = useMemo(
    () => new Map((usersQuery.data ?? []).map((user) => [user.id, user])),
    [usersQuery.data],
  );

  /** 组织下拉按层级缩进：同一个部门名在不同分支下很常见，靠层级区分。 */
  const orgOptions = () =>
    (orgsQuery.data ?? []).map((org) => ({
      value: org.id,
      label: `${"　".repeat(Math.max(0, Math.floor(org.treeCode.length / 3) - 1))}${org.name}`,
    }));

  const roleOptions = () =>
    (positionRolesQuery.data ?? []).map((role) => ({ value: role.id, label: role.name }));
  const positionHint = positionRolesQuery.data?.length
    ? `只能选「${POSITION_ROLE_GROUP_NAME}」角色分组下的启用角色，例如「部门主管」；流程里的 org_leader 读的就是这个角色。`
    : `「${POSITION_ROLE_GROUP_NAME}」角色分组下还没有启用的角色，请先到「角色管理」的「${POSITION_ROLE_GROUP_NAME}」分组里创建并启用。`;

  const personColumns: PickerColumn<AdmUserVo>[] = [
    { key: "name", label: "姓名", render: (row) => row.name },
    {
      key: "id",
      label: "账号 ID",
      render: (row) => <span className="text-muted">{row.id}</span>,
    },
  ];

  const stats = useCrudStatCards({
    prefix: "/adm/org-user-role",
    storageKey: "adm-org-user-roles-stats",
    title: "组织岗位概览",
    unit: "条",
    buckets: [
      {
        key: "all",
        label: "全部任职",
        query: {},
        icon: <UsersRound size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      ...(positionRolesQuery.data ?? []).map((role) => ({
        key: `role:${role.id}`,
        label: role.name,
        query: { role_id: role.id },
        icon: <Briefcase size={20} />,
        accent: "success" as const,
        footer: `点击只看「${role.name}」任职`,
      })),
    ],
  });

  const columns: CrudColumn<AdmOrgUserRoleVo>[] = [
    {
      key: "orgId",
      label: "组织",
      // 组织 / 岗位 / 在岗人都是实体外键列：筛选取的是列名（org_id / role_id / user_id），
      // 选项带上层级全名，条件标签才认得出是哪个部门、哪个岗位。
      filter: {
        options: (orgsQuery.data ?? []).map((org) => ({
          value: org.id,
          label: org.fullName ?? org.name,
        })),
      },
      render: (row) => {
        const org = orgById.get(row.orgId);
        return (
          <span className="inline-flex min-w-0 flex-col">
            <span className="font-medium text-ink">{org?.name ?? row.orgId}</span>
            {org?.fullName ? (
              <span className="truncate text-[12.5px] text-muted">{org.fullName}</span>
            ) : null}
          </span>
        );
      },
    },
    {
      key: "roleId",
      label: "岗位",
      filter: { options: roleOptions() },
      render: (row) => roleById.get(row.roleId)?.name ?? row.roleId,
    },
    {
      key: "userId",
      label: "在岗人",
      filter: {
        options: (usersQuery.data ?? []).map((user) => ({
          value: user.id,
          label: user.name ? `${user.name}（${shortId(user.id)}）` : shortId(user.id),
        })),
      },
      render: (row) => userById.get(row.userId)?.name ?? row.userId,
    },
    { key: "updateMs", label: "更新时间", type: "datetime", filter: true },
  ];

  const fields: CrudField[] = [
    {
      name: "orgId",
      label: "组织",
      type: "select",
      required: true,
      span: 2,
      options: orgOptions,
      hint: "岗位只对这个组织生效；它下面的子部门若没单独配置，会沿组织树上溯到最近的配置。",
    },
    {
      name: "roleId",
      label: "岗位",
      type: "select",
      required: true,
      options: roleOptions,
      hint: positionHint,
    },
    {
      name: "userId",
      label: "在岗人",
      span: 2,
      required: true,
      render: (value, onChange) => (
        <ManagedPicker<AdmUserVo>
          value={String(value ?? "")}
          onChange={(next) => onChange(next)}
          items={usersQuery.data ?? []}
          rowId={(user) => user.id}
          rowLabel={(user) => user.name}
          rowSearchText={(user) => [user.name, user.nickName, user.id].filter(Boolean).join(" ")}
          columns={personColumns}
          title="选择在岗人"
          placeholder="选择账号"
          loading={usersQuery.isLoading}
          searchPlaceholder="搜索姓名或账号 ID"
          emptyText="还没有账号，请先到「用户管理」创建。"
        />
      ),
      hint: "必须是能登录的账号（审批人按账号解析）；同一组织同一岗位可以有多人，都是候选人。",
    },
  ];

  const toForm = (row: AdmOrgUserRoleVo): FormValues => ({
    orgId: row.orgId,
    roleId: row.roleId,
    userId: row.userId,
  });

  const toPayload = (values: FormValues): Record<string, unknown> => ({
    orgId: String(values.orgId ?? "").trim(),
    roleId: String(values.roleId ?? "").trim(),
    userId: String(values.userId ?? "").trim(),
  });

  return (
    <CrudPage<AdmOrgUserRoleVo>
      title="组织岗位"
      importConfig={importConfig}
      subtitle="谁在哪个部门担任什么岗位。流程按这里解析审批人：先看本组织，没人再沿组织树向上找最近一处配置。"
      prefix="/adm/org-user-role"
      columns={columns}
      fields={fields}
      itemLabel={(row) => {
        const org = orgById.get(row.orgId);
        const role = roleById.get(row.roleId);
        const user = userById.get(row.userId);
        return `${org?.name ?? row.orgId} · ${role?.name ?? row.roleId} · ${user?.name ?? row.userId}`;
      }}
      defaultOrderBy="org_id:asc"
      searchPlaceholder="搜索组织 / 岗位 / 在岗人"
      createLabel="新增任职"
      emptyDescription="还没有配置。先给每个部门配上「部门主管」，流程里的主管审批才有人可派。"
      toForm={toForm}
      toPayload={toPayload}
      extraQuery={stats.extraQuery}
      statCards={stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
    />
  );
}
