import { Plus } from "lucide-react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { listImportConfig } from "@/lib/list-import";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { Button } from "@/components/ui/primitives";
import type { AdmRoleGroupVo, FormValues } from "@/lib/types";
import { useRoleGroupOptions } from "@/lib/queries";
import { FolderTree, CheckCircle2, XCircle } from "lucide-react";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** 角色分组统计卡：嵌入「角色管理」时由外层持有，切 tab 时与角色卡片一起切换。 */
/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/role-group`。 */
const importConfig = listImportConfig({
  prefix: "/adm/role-group",
  title: "角色分组",
  columns: [
    { label: "名称", field: "name", required: true },
    { label: "上级分组树编码", field: "parentCode" },
    { label: "备注", field: "remark" },
  ],
});

export function useRoleGroupStatCards() {
  return useCrudStatCards({
    prefix: "/adm/role-group",
    storageKey: "adm-role-groups-stats",
    title: "角色分组概览",
    unit: "个",
    buckets: [
      {
        key: "all",
        label: "全部分组",
        query: {},
        icon: <FolderTree size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用分组",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用分组",
      },
    ],
  });
}

type RoleGroupStats = ReturnType<typeof useRoleGroupStatCards>;

/**
 * 角色分组是全局功能配置，全局只有一棵树（treeCode 全局唯一），与领域无关。
 * 领域只用于划分用户/组织的数据域，不参与角色、权限、应用的归属。
 */
export function RoleGroupsPage({ embedded = false }: { embedded?: boolean }) {
  const stats = useRoleGroupStatCards();
  return <RoleGroupsView embedded={embedded} stats={stats} />;
}

/** 嵌入到「角色管理」的分组页：统计卡由外层渲染在 tab 上方，这里只保留筛选联动。 */
export function EmbeddedRoleGroupsPage({ stats }: { stats: RoleGroupStats }) {
  return <RoleGroupsView embedded stats={stats} />;
}

function RoleGroupsView({ embedded, stats }: { embedded: boolean; stats: RoleGroupStats }) {
  const groupsQuery = useRoleGroupOptions();

  /** 全局一棵树，父分组列出全部节点；treeCode 由服务端按 parentCode 生成。 */
  const parentOptions = () =>
    (groupsQuery.data ?? []).map((group) => ({
      value: group.treeCode,
      label: `${"　".repeat(Math.max(0, group.treeCode.length / 3 - 1))}${group.name}`,
    }));

  const columns: CrudColumn<AdmRoleGroupVo>[] = [
    {
      key: "name",
      label: "分组",
      filter: true,
      render: (row) => {
        const depth = Math.max(0, row.treeCode.length / 3 - 1);
        return (
          <span className="inline-flex items-center gap-1.5">
            <span className="text-muted/50">{"·".repeat(depth)}</span>
            <span className="font-medium text-ink">{row.name}</span>
          </span>
        );
      },
    },
    { key: "remark", label: "备注", filter: true, truncate: true },
    { key: "enabled", label: "启用", filter: true, toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "parentCode",
      label: "父分组",
      type: "select",
      createOnly: true,
      options: parentOptions,
      hint: "不选上级分组则创建根分组；层级编码由系统自动生成。",
    },
    { name: "name", label: "名称", required: true, placeholder: "同一父节点下允许重名，靠 treeCode 区分" },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmRoleGroupVo): FormValues => ({
    parentCode: "",
    name: row.name,
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues, mode: "create" | "edit") => {
    const base: Record<string, unknown> = {
      name: String(values.name ?? "").trim(),
      remark: optionalText(values.remark),
    };
    if (mode === "create") base.parentCode = optionalText(values.parentCode);
    return base;
  };

  return (
    <CrudPage<AdmRoleGroupVo>
      title="角色分组"
      showHeader={!embedded}
      subtitle="角色按分组维护，可展开查看下级分组。"
      prefix="/adm/role-group"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="tree_code:asc"
      sortable={{ kind: "tree", treeCode: (row) => row.treeCode }}
      searchPlaceholder="搜索分组名 / 备注"
      createLabel="新建分组"
      emptyDescription="还没有分组。先建根分组，再用行内「添加子级」逐级补齐。"
      rowActions={(row, { openCreate, canCreate }) =>
        // 停用分组下的子分组在别处一律不可见，新建出来就是孤儿，所以停用行不给「添加子级」。
        canCreate && row.enabled ? (
          <Button
            size="sm"
            variant="ghost"
            title={`在「${row.name}」下新建子分组`}
            onClick={() => {
              openCreate(
                { parentCode: row.treeCode },
                `将在「${row.name}」下创建子分组，父分组已预填。`,
              );
            }}
          >
            <Plus size={13} /> 添加子级
          </Button>
        ) : null
      }
      toForm={toForm}
      toPayload={toPayload}
      importConfig={importConfig}
      extraQuery={stats.extraQuery}
      statCards={embedded ? undefined : stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
    />
  );
}
