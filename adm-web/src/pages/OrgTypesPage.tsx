import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import type { AdmOrgTypeVo, FormValues } from "@/lib/types";
import { listImportConfig } from "@/lib/list-import";
import { Building2, CheckCircle2, XCircle } from "lucide-react";

/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/org-type`。 */
const importConfig = listImportConfig({
  prefix: "/adm/org-type",
  title: "组织类型",
  columns: [
    { label: "编码", field: "code", required: true },
    { label: "名称", field: "name", required: true },
    { label: "备注", field: "remark" },
  ],
});

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

const columns: CrudColumn<AdmOrgTypeVo>[] = [
  {
    key: "name",
    label: "组织类型",
    filter: true,
    className: "whitespace-nowrap",
    render: (row) => <span className="font-medium text-ink">{row.name}</span>,
  },
  {
    key: "code",
    label: "编码",
    width: 160,
    filter: true,
    className: "whitespace-nowrap",
    render: (row) => <code className="font-mono text-[12px] text-ink-soft">{row.code}</code>,
  },
  { key: "remark", label: "备注", width: 240, filter: true, truncate: true },
  { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
];

const fields: CrudField[] = [
  {
    name: "code",
    label: "编码",
    required: true,
    placeholder: "全局唯一，建议用英文小写下划线",
    hint: "编码用于组织数据的分类标识，创建后不要改。",
  },
  { name: "name", label: "名称", required: true, placeholder: "如 集团 / 分公司 / 部门" },
  { name: "remark", label: "备注", type: "textarea" },
];

/**
 * 组织类型是组织档案的分类字典：组织在「组织管理」里选一个类型，
 * 类型本身不参与鉴权，也不与领域绑定。
 */
export function OrgTypesPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/org-type",
    storageKey: "adm-org-types-stats",
    title: "组织类型概览",
    unit: "个",
    buckets: [
      {
        key: "all",
        label: "全部类型",
        query: {},
        icon: <Building2 size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用组织类型",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用组织类型",
      },
    ],
  });
  const toForm = (row: AdmOrgTypeVo): FormValues => ({
    code: row.code,
    name: row.name,
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    code: String(values.code ?? "").trim(),
    name: String(values.name ?? "").trim(),
    remark: optionalText(values.remark),
  });

  return (
    <CrudPage<AdmOrgTypeVo>
      title="组织类型"
      subtitle="维护组织类型，如集团、分公司、部门；新建组织时从这里选择。"
      prefix="/adm/org-type"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="sort_order:asc"
      sortable={{ kind: "number", orderValue: (row) => row.sortOrder }}
      searchPlaceholder="搜索类型名 / 编码 / 备注"
      createLabel="新建组织类型"
      emptyDescription="还没有组织类型。先建几个常用类型，组织建档时才有分类可选。"
      toForm={toForm}
      toPayload={toPayload}
      importConfig={importConfig}
      extraQuery={stats.extraQuery}
      statCards={stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
    />
  );
}
