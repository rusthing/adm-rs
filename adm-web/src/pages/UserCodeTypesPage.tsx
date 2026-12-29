import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import type { AdmUserCodeTypeVo, FormValues } from "@/lib/types";
import { listImportConfig } from "@/lib/list-import";
import { Tags, CheckCircle2, XCircle } from "lucide-react";

/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/user-code-type`。 */
const importConfig = listImportConfig({
  prefix: "/adm/user-code-type",
  title: "用户编码类型",
  columns: [
    { label: "名称", field: "name", required: true },
    { label: "备注", field: "remark" },
  ],
});

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

const columns: CrudColumn<AdmUserCodeTypeVo>[] = [
  {
    key: "name",
    label: "编码类型",
    filter: true,
    className: "whitespace-nowrap",
    render: (row) => <span className="font-medium text-ink">{row.name}</span>,
  },
  { key: "remark", label: "备注", filter: true, truncate: true },
  { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
];

const fields: CrudField[] = [
  { name: "name", label: "名称", required: true, placeholder: "如 工号 / 学号" },
  { name: "remark", label: "备注", type: "textarea" },
];

/**
 * 用户编码类型决定「用户账号里的 code 是什么号」：工号、学号、外协编号……
 * 一个用户最多挂一个编码类型；(code_type_id, code) 唯一。
 */
export function UserCodeTypesPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/user-code-type",
    storageKey: "adm-user-code-types-stats",
    title: "编码类型概览",
    unit: "个",
    buckets: [
      {
        key: "all",
        label: "全部类型",
        query: {},
        icon: <Tags size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用编码类型",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用编码类型",
      },
    ],
  });
  const toForm = (row: AdmUserCodeTypeVo): FormValues => ({
    name: row.name,
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    name: String(values.name ?? "").trim(),
    remark: optionalText(values.remark),
  });

  return (
    <CrudPage<AdmUserCodeTypeVo>
      title="用户编码类型"
      subtitle="维护用户账号编号的类型，如工号、学号、外协编号。"
      prefix="/adm/user-code-type"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="sort_order:asc"
      sortable={{ kind: "number", orderValue: (row) => row.sortOrder }}
      searchPlaceholder="搜索类型名 / 备注"
      createLabel="新建编码类型"
      emptyDescription="还没有编码类型。先建「工号」这类类型，新建或编辑用户时才能填编号。"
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
