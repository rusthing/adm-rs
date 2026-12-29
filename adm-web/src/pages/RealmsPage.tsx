import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import type { AdmRealmVo, FormValues } from "@/lib/types";
import { listImportConfig } from "@/lib/list-import";
import { Globe2, CheckCircle2, XCircle } from "lucide-react";

/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/realm`。 */
const importConfig = listImportConfig({
  prefix: "/adm/realm",
  title: "领域",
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

const columns: CrudColumn<AdmRealmVo>[] = [
  { key: "name", label: "领域", filter: true, render: (row) => <span className="font-medium text-ink">{row.name}</span> },
  { key: "code", label: "编码", width: 160, filter: true, render: (row) => <code className="font-mono text-[12px] text-ink-soft">{row.code}</code> },
  { key: "remark", label: "备注", width: 240, filter: true, truncate: true },
  { key: "enabled", label: "启用", filter: true, toggle: {} },
];

const fields: CrudField[] = [
  { name: "code", label: "编码", required: true, placeholder: "全局唯一，创建后不改", hint: "编码全局唯一，创建后不改；其它配置都按 code 定位领域。" },
  { name: "name", label: "名称", required: true, placeholder: "全局唯一，展示用" },
  { name: "remark", label: "备注", type: "textarea" },
];

export function RealmsPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/realm",
    storageKey: "adm-realms-stats",
    title: "领域概览",
    unit: "个",
    buckets: [
      {
        key: "all",
        label: "全部领域",
        query: {},
        icon: <Globe2 size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用领域",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用领域",
      },
    ],
  });
  const toForm = (row: AdmRealmVo): FormValues => ({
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
    <CrudPage<AdmRealmVo>
      title="领域管理"
      subtitle="领域用于划分用户和组织的数据范围。"
      prefix="/adm/realm"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="sort_order:asc"
      sortable={{ kind: "number", orderValue: (row) => row.sortOrder }}
      searchPlaceholder="搜索领域名 / 编码"
      emptyDescription="种子只带一个「平台」领域（platform）。用户与组织要按领域隔离时，再在这里补建领域。"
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
