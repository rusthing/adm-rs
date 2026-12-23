import { useMemo } from "react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { activeRecords } from "@/lib/active";
import type { AdmPersonVo, FormValues } from "@/lib/types";
import {
  useAllPersonCodeTypeOptions,
  useAllPersonTypeOptions,
  usePersonCodeTypeOptions,
  usePersonTypeOptions,
} from "@/lib/queries";
import { joinTags, shortId, splitTags } from "@/lib/utils";
import { Badge } from "@/components/ui/primitives";
import { UserRound, CheckCircle2, XCircle } from "lucide-react";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

function optionalNumber(value: FormValues[string]): number | null {
  const text = typeof value === "string" ? value.trim() : "";
  return text ? Number(text) : null;
}

/** 身份证只露前 6 后 4：列表是高频扫视的页面，没必要把完整证件号摆在屏幕上。 */
function maskIdCard(value: string | undefined): string {
  if (!value) return "";
  if (value.length <= 10) return `${value.slice(0, 2)}****`;
  return `${value.slice(0, 6)}********${value.slice(-4)}`;
}

/**
 * 人员是「自然人」主数据（姓名 / 证件 / 联系方式），一个自然人可以有零个或多个账号；
 * 账号在「用户管理」里建，通过 user.person_id 回指。编码取决于所选的编码类型（工号 / 学号）。
 */
export function PersonsPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/person",
    storageKey: "adm-persons-stats",
    title: "人员档案概览",
    unit: "人",
    cols: "sm:grid-cols-3",
    buckets: [
      {
        key: "all",
        label: "全部人员",
        query: {},
        icon: <UserRound size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用人员",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用人员",
      },
    ],
  });
  // 表单下拉只列启用类型；列表的「编码 / 人员类型」列用全量翻名称，
  // 类型停用后已有人员行仍要能显示出类型名，而不是一串短 ID。
  const allCodeTypesQuery = useAllPersonCodeTypeOptions();
  const allPersonTypesQuery = useAllPersonTypeOptions();
  const codeTypesQuery = usePersonCodeTypeOptions();
  const personTypesQuery = usePersonTypeOptions();

  const codeTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const type of allCodeTypesQuery.data ?? []) map.set(type.id, type.name);
    return map;
  }, [allCodeTypesQuery.data]);

  const personTypeName = useMemo(() => {
    const map = new Map<number, string>();
    for (const type of allPersonTypesQuery.data ?? []) map.set(type.value, type.name);
    return map;
  }, [allPersonTypesQuery.data]);

  const columns: CrudColumn<AdmPersonVo>[] = [
    {
      key: "name",
      label: "姓名",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => <span className="font-medium text-ink">{row.name}</span>,
    },
    {
      key: "code",
      label: "编码",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => {
        if (!row.code) return <span className="text-muted">--</span>;
        const type = row.codeTypeId ? codeTypeName.get(row.codeTypeId) : undefined;
        return (
          <span className="inline-flex items-baseline gap-1.5">
            <code className="font-mono text-[11.5px] text-ink-soft">{row.code}</code>
            <span className="text-[10.5px] text-muted">{type ?? (row.codeTypeId ? shortId(row.codeTypeId) : "无类型")}</span>
          </span>
        );
      },
    },
    {
      key: "codeTypeId",
      label: "编码类型",
      filter: {
        options: activeRecords(allCodeTypesQuery.data).map((type) => ({ value: type.id, label: type.name })),
      },
      className: "whitespace-nowrap",
      render: (row) =>
        row.codeTypeId ? (
          <span>{codeTypeName.get(row.codeTypeId) ?? shortId(row.codeTypeId)}</span>
        ) : (
          <span className="text-muted">无类型</span>
        ),
    },
    { key: "mobile", label: "手机", filter: true, className: "whitespace-nowrap" },
    {
      key: "personType",
      label: "人员类型",
      type: "number",
      filter: {
        options: (personTypesQuery.data ?? []).map((type) => ({
          value: String(type.value),
          label: type.name,
        })),
      },
      className: "whitespace-nowrap",
      render: (row) =>
        row.personType === undefined ? (
          <span className="text-muted">--</span>
        ) : (
          <span>{personTypeName.get(row.personType) ?? String(row.personType)}</span>
        ),
    },
    {
      key: "tags",
      filter: true,
      label: "标签",
      render: (row) => {
        const tags = splitTags(row.tags);
        return tags.length ? (
          <div className="flex flex-wrap gap-1">
            {tags.map((tag) => (
              <Badge key={tag} tone="neutral">
                {tag}
              </Badge>
            ))}
          </div>
        ) : (
          <span className="text-muted">--</span>
        );
      },
    },
    {
      key: "email",
      label: "邮箱",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[200px]",
    },
    {
      key: "idCard",
      label: "身份证",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) =>
        row.idCard ? (
          <code className="font-mono text-[11px] text-ink-soft" title="列表脱敏展示，编辑时会回显完整值">
            {maskIdCard(row.idCard)}
          </code>
        ) : (
          <span className="text-muted">--</span>
        ),
    },
    { key: "remark", label: "备注", filter: true, truncate: true },
    { key: "createMs", label: "创建时间", type: "datetime", filter: true, className: "whitespace-nowrap" },
    { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
  ];

  const fields: CrudField[] = [
    { name: "name", label: "姓名", required: true, placeholder: "真实姓名，可用间隔号连接长姓名" },
    {
      name: "namePinyinCustom",
      label: "拼音来源",
      type: "select",
      options: [
        { value: "false", label: "按姓名自动生成" },
        { value: "true", label: "手工填写" },
      ],
      fixedOptions: true,
      defaultValue: "false",
      hint: "默认按姓名自动生成；选择「手工填写」后，下面两列按填写值保存，不再自动计算。",
    },
    {
      name: "namePinyinAbbr",
      label: "拼音首字母",
      placeholder: "ZS",
      hint: "仅「手工填写」时生效：大写、无分隔，用于拼音首字母检索。",
    },
    {
      name: "namePinyinFull",
      label: "拼音全拼",
      placeholder: "zhangsan",
      hint: "仅「手工填写」时生效：小写、音节间无分隔，用于拼音检索。",
    },
    {
      name: "personType",
      label: "人员类型",
      type: "select",
      options: (allPersonTypesQuery.data ?? []).map((type) => ({
        value: String(type.value),
        label: type.name,
        disabled: !type.enabled,
      })),
      hint: personTypesQuery.data?.length
        ? "来自「人员类型」字典，可留空表示未分类。"
        : "还没有人员类型，可先到「人员类型」维护。",
    },
    {
      name: "tags",
      label: "标签",
      placeholder: "例如：施工, 参观",
      hint: "多个标签用逗号分隔；保存时归一化为 `|施工|参观|`，留空即清空。",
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
        : "还没有编码类型，可先到「人员编码类型」建一个。",
    },
    {
      name: "code",
      label: "编码",
      placeholder: "工号 / 学号，选了类型才填",
      hint: "与编码类型组成唯一键；没有工号的人员可以留空。",
    },
    { name: "mobile", label: "手机", placeholder: "档案联系方式，可与登录手机号不同" },
    { name: "email", label: "邮箱", placeholder: "全局唯一，一个邮箱对应一个人员" },
    { name: "idCard", label: "身份证", placeholder: "18 位，末位可为 X", hint: "全局唯一；列表里脱敏展示。" },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmPersonVo): FormValues => ({
    name: row.name,
    namePinyinCustom: row.namePinyinCustom ? "true" : "false",
    namePinyinAbbr: row.namePinyinAbbr ?? "",
    namePinyinFull: row.namePinyinFull ?? "",
    codeTypeId: row.codeTypeId ?? "",
    code: row.code ?? "",
    personType: row.personType === undefined ? "" : String(row.personType),
    tags: splitTags(row.tags).join(", "),
    mobile: row.mobile ?? "",
    email: row.email ?? "",
    idCard: row.idCard ?? "",
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    name: String(values.name ?? "").trim(),
    namePinyinCustom: values.namePinyinCustom === "true",
    namePinyinAbbr: optionalText(values.namePinyinAbbr),
    namePinyinFull: optionalText(values.namePinyinFull),
    codeTypeId: optionalText(values.codeTypeId),
    code: optionalText(values.code),
    personType: optionalNumber(values.personType),
    tags: joinTags(String(values.tags ?? "").split(/[,，|]/)),
    mobile: optionalText(values.mobile),
    email: optionalText(values.email),
    idCard: optionalText(values.idCard),
    remark: optionalText(values.remark),
  });

  return (
    <CrudPage<AdmPersonVo>
      title="人员管理"
      subtitle="人员档案保存姓名、证件和联系方式；登录账号请在「用户管理」里添加。列表中的敏感信息默认隐藏，编辑时显示完整内容。"
      prefix="/adm/person"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="update_ms:desc"
      searchPlaceholder="搜索姓名 / 编码 / 手机 / 邮箱 / 拼音 / 标签"
      createLabel="新建人员"
      emptyDescription="还没有人员档案。先录人员，再在「用户管理」里给他建登录账号。"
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
