import { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { CheckCircle2, ClipboardPaste, Plus, Shield, X, XCircle } from "lucide-react";
import { activeRecords } from "@/lib/active";
import { opTypeApi } from "@/lib/api";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import type { PageQuery } from "@/lib/api-types";
import { Button, Input, PageHeader, Switch, Textarea } from "@/components/ui/primitives";
import { TabBar } from "@/components/ui/tabs";
import { treeGroupQuery } from "@/components/crud/scope";
import { EmbeddedPermissionGroupsPage, usePermGroupStatCards } from "@/pages/PermissionGroupsPage";
import { cn } from "@/lib/utils";
import type { AdmPermVo, FormValues } from "@/lib/types";
import { useAllPermGroupOptions, usePermGroupOptions } from "@/lib/queries";
import { PERM_SUBJECTS, subjectTreeCode } from "@/lib/perm-subject";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** URN 在表单里的一行；与提交 DTO `urns` 的元素同构。 */
interface UrnRow {
  urn: string;
  enabled: boolean;
}

const URN_MAX_LEN = 100;
/** 与后端 `normalize_urns` 同口径：方法限四种，路径以 / 开头且不含空白。 */
const URN_SHAPE = /^(GET|POST|PUT|DELETE):\/\S*$/;

/** 解析行列表；坏数据按空表处理，缺 enabled 的行按启用。 */
function parseUrnRows(value: FormValues[string]): UrnRow[] {
  if (typeof value !== "string" || !value.trim()) return [];
  try {
    const parsed: unknown = JSON.parse(value);
    if (!Array.isArray(parsed)) return [];
    return parsed.flatMap((item) => {
      if (!item || typeof item !== "object") return [];
      const { urn, enabled } = item as Record<string, unknown>;
      return typeof urn === "string" ? [{ urn, enabled: enabled !== false }] : [];
    });
  } catch {
    return [];
  }
}

function serializeUrnRows(rows: UrnRow[]): string {
  return JSON.stringify(rows.map(({ urn, enabled }) => ({ urn, enabled })));
}

/** 提交给后端的形态：trim 并去掉空白行，与 `normalize_urns` 跳过空行一致。 */
function urnPayloadOf(value: FormValues[string]): UrnRow[] {
  return parseUrnRows(value)
    .map((row) => ({ urn: row.urn.trim(), enabled: row.enabled }))
    .filter((row) => row.urn);
}

/**
 * URN 行编辑器：一行一条，URN 与启用开关在同一行。
 *
 * 不再拆成「文本域 + 开关列表」：那样开关状态按 URN 字符串存在旁路里，文本域里
 * 改掉一行 URN，旧的停用状态就成了孤儿，新字符串按默认启用提交，人工停用被静默覆盖。
 * 行列表里 URN 与开关是同一个对象，改文字不会丢状态。
 *
 * 「批量粘贴」保留文本域唯一的用处：从路由声明或网关日志一次贴多条。按行拆开、
 * trim、去重；已有的 URN 保留原启用状态，新来的默认启用。
 */
function UrnRowEditor({ value, onChange }: { value: string; onChange: (next: string) => void }) {
  const rows = parseUrnRows(value);
  // 空表也显示一条空行：新建权限不必先点「添加」
  const shown: UrnRow[] = rows.length > 0 ? rows : [{ urn: "", enabled: true }];
  const [pasting, setPasting] = useState(false);
  const [text, setText] = useState("");

  const commit = (next: UrnRow[]) => onChange(serializeUrnRows(next));
  const patchRow = (index: number, patch: Partial<UrnRow>) =>
    commit(shown.map((row, i) => (i === index ? { ...row, ...patch } : row)));

  const addPasted = () => {
    const seen = new Set(shown.map((row) => row.urn.trim()));
    const next = shown.filter((row) => row.urn.trim());
    for (const line of text.split(/\r?\n/)) {
      const urn = line.trim();
      if (!urn || seen.has(urn)) continue;
      seen.add(urn);
      next.push({ urn, enabled: true });
    }
    commit(next);
    setText("");
    setPasting(false);
  };

  return (
    <div className="space-y-2">
      <div className="space-y-2 rounded-md border border-line bg-surface px-3 py-2">
        {shown.map((row, index) => (
          <div key={index} className="flex items-center gap-2">
            <Input
              className="flex-1 font-mono"
              value={row.urn}
              placeholder="GET:/adm/user/page"
              spellCheck={false}
              onChange={(event) => patchRow(index, { urn: event.target.value })}
            />
            <Switch
              checked={row.enabled}
              onChange={(next) => patchRow(index, { enabled: next })}
              label={row.enabled ? "启用" : "停用"}
            />
            <Button
              variant="ghost"
              size="md"
              aria-label="删除这条 URN"
              title="删除这条 URN"
              onClick={() => commit(shown.filter((_, i) => i !== index))}
            >
              <X size={14} />
            </Button>
          </div>
        ))}
      </div>
      <div className="flex items-center gap-2">
        {rows.length > 0 && (
          <Button
            variant="secondary"
            size="sm"
            onClick={() => commit([...rows, { urn: "", enabled: true }])}
          >
            <Plus size={14} /> 添加一条
          </Button>
        )}
        <Button variant="ghost" size="sm" onClick={() => setPasting((open) => !open)}>
          <ClipboardPaste size={14} /> 批量粘贴
        </Button>
        {rows.length > 0 && (
          <span className="ml-auto text-[12.5px] text-ink-soft">
            共 {rows.length} 条，启用 {rows.filter((row) => row.enabled).length} 条
          </span>
        )}
      </div>
      {pasting && (
        <div className="space-y-2 rounded-md border border-line bg-sunken px-3 py-2">
          <Textarea
            rows={4}
            className="font-mono"
            value={text}
            placeholder={"一行一个，如：\nGET:/adm/user/page\nGET:/adm/user/{id}"}
            spellCheck={false}
            onChange={(event) => setText(event.target.value)}
          />
          <div className="flex items-center gap-2">
            <Button variant="primary" size="sm" onClick={addPasted} disabled={!text.trim()}>
              加入列表
            </Button>
            <Button
              variant="ghost"
              size="sm"
              onClick={() => {
                setPasting(false);
                setText("");
              }}
            >
              取消
            </Button>
            <span className="text-[12.5px] text-ink-soft">已在列表里的 URN 会跳过，保留原有启用状态。</span>
          </div>
        </div>
      )}
    </div>
  );
}

type PermsTab = "perms" | "groups";

const PERMS_TABS: { value: PermsTab; label: string }[] = [
  { value: "perms", label: "权限" },
  { value: "groups", label: "权限分组" },
];

export function PermissionsPage() {
  const [tab, setTab] = useState<PermsTab>("perms");
  const [scopeQuery, setScopeQuery] = useState<PageQuery>({});
  const groupStats = usePermGroupStatCards();
  const stats = useCrudStatCards({
    prefix: "/adm/perm",
    storageKey: "adm-perms-stats",
    title: "权限概览",
    unit: "个",
    cols: "sm:grid-cols-3",
    scopeQuery,
    buckets: [
      {
        key: "all",
        label: "全部权限",
        query: {},
        icon: <Shield size={20} />,
        clickable: false,
        footer: "当前分组可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用权限",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用权限",
      },
    ],
  });
  // 左侧分组栏只列启用分组；表单下拉与主体校验要用全量——编辑一条挂在停用分组下的权限时，
  // 当前分组要作为「已停用」的当前值保留，否则 Select 会静默丢值。
  const groupsQuery = usePermGroupOptions();
  const allGroupsQuery = useAllPermGroupOptions();
  const activeGroupIds = useMemo(
    () => new Set((groupsQuery.data ?? []).map((group) => group.id)),
    [groupsQuery.data],
  );
  const opTypesQuery = useQuery({
    queryKey: ["opType", "options"],
    queryFn: () => opTypeApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: 30_000,
  });

  const groupById = useMemo(() => {
    const map = new Map<string, { name: string; treeCode: string }>();
    for (const group of allGroupsQuery.data ?? []) {
      map.set(group.id, { name: group.name, treeCode: group.treeCode });
    }
    return map;
  }, [allGroupsQuery.data]);

  const groupByTree = useMemo(() => {
    const map = new Map<string, { name: string; treeCode: string }>();
    for (const group of allGroupsQuery.data ?? []) {
      map.set(group.treeCode, { name: group.name, treeCode: group.treeCode });
    }
    return map;
  }, [allGroupsQuery.data]);

  const opTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const opType of opTypesQuery.data ?? []) map.set(opType.code, opType.name);
    return map;
  }, [opTypesQuery.data]);

  /**
   * 分组的第三层就是主体：拿它校验「主体」与「权限分组」是否自洽，
   * 顺手拦住「把用户权限挂到组织分组下」这类手工录入错误。
   */
  const subjectOfGroup = (groupId: string | undefined) => {
    const group = groupId ? groupById.get(groupId) : undefined;
    if (!group) return undefined;
    const subjectGroup = groupByTree.get(subjectTreeCode(group.treeCode));
    if (!subjectGroup) return undefined;
    return PERM_SUBJECTS.find((item) => item.label === subjectGroup.name);
  };

  /** 选中父分组时连同全局分组树中的子孙分组一起展示。 */
  const groupQueryFor = (groupId: string) =>
    treeGroupQuery("group_id", groupId, groupsQuery.data ?? []);

  const columns: CrudColumn<AdmPermVo>[] = [
    {
      key: "name",
      label: "权限",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => <span className="font-medium text-ink">{row.name}</span>,
    },
    {
      key: "subject",
      label: "主体",
      filter: {
        options: PERM_SUBJECTS.map((item) => ({
          value: item.value,
          label: `${item.section} / ${item.label}`,
        })),
      },
      className: "whitespace-nowrap",
      render: (row) => <span>{row.subject}</span>,
    },
    {
      key: "opTypeCode",
      label: "类型",
      filter: {
        options: activeRecords(opTypesQuery.data).map((opType) => ({ value: opType.code, label: opType.name })),
      },
      className: "whitespace-nowrap",
      render: (row) => {
        const name = opTypeName.get(row.opTypeCode);
        return (
          <span title={`${name ?? row.opTypeCode}（${row.opTypeCode}）`}>
            {name ?? row.opTypeCode}
          </span>
        );
      },
    },
    {
      key: "urns",
      label: "URN",
      width: 320,
      sortable: false,
      className: "max-w-[28rem]",
      render: (row) => (
        <code
          className="block truncate font-mono text-[12px] text-accent-strong"
          title={row.urns.join("\n")}
        >
          {row.urns.join("、")}
        </code>
      ),
    },
    { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "groupId",
      label: "权限分组",
      type: "select",
      required: true,
      options: (allGroupsQuery.data ?? []).map((group) => ({
        value: group.id,
        label: `${"　".repeat(Math.max(0, group.treeCode.length / 3 - 1))}${group.name}`,
        disabled: !activeGroupIds.has(group.id),
      })),
      hint: groupsQuery.data?.length
        ? "按「菜单一级 / 主体 / 类型」四层选择，末层才挂权限；权限名在同一分组内唯一。"
        : "还没有启用的权限分组，请先到「权限分组」创建或启用。",
    },
    { name: "name", label: "名称", required: true, placeholder: "只写动作，如「按编号删除」，1-50 字" },
    {
      name: "subject",
      label: "主体",
      type: "select",
      required: true,
      options: PERM_SUBJECTS.map((item) => ({
        value: item.value,
        label: `${item.section} / ${item.label}`,
      })),
      hint: "权限作用的业务对象，直接存中文名，必须与所选分组的第三层一致；名称里不再重复写主体。",
      validate: (value, values) => {
        const expected = subjectOfGroup(String(values.groupId ?? ""));
        const actual = String(value ?? "").trim();
        if (!expected || !actual) return null;
        return actual === expected.value
          ? null
          : `该分组属于「${expected.label}」，主体请选 ${expected.label}`;
      },
    },
    {
      name: "opTypeCode",
      label: "类型",
      type: "select",
      required: true,
      options: (opTypesQuery.data ?? []).map((opType) => ({
        value: opType.code,
        label: `${opType.name}（${opType.code}）`,
      })),
      hint: "必填；取值受 op_type 字典限制。分组的第四层同样是类型，两者应保持一致。",
    },
    {
      name: "urnRows",
      label: "URN",
      span: 2,
      required: true,
      hint: "一行一条，URN 全局唯一；右侧开关控制是否为该 URN 授权。人工停用的 URN 只能在这里重新启用，服务上报路由不会自动恢复，停用后网关按未注册拒绝。保存时按 URN 合并，列表里没有的会删除。",
      render: (value, onChange) => <UrnRowEditor value={String(value ?? "")} onChange={onChange} />,
      validate: (value) => {
        const rows = urnPayloadOf(value);
        if (rows.length === 0) return "请至少填写一条 URN";
        const seen = new Set<string>();
        for (const { urn } of rows) {
          if ([...urn].length > URN_MAX_LEN) return `URN 长度不能超过 ${URN_MAX_LEN}：${urn}`;
          if (!URN_SHAPE.test(urn)) {
            return `URN 必须是 METHOD:路径 形态（方法限 GET/POST/PUT/DELETE，路径以 / 开头且不含空白）：${urn}`;
          }
          if (seen.has(urn)) return `URN 重复：${urn}`;
          seen.add(urn);
        }
        return null;
      },
    },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmPermVo): FormValues => ({
    groupId: row.groupId,
    name: row.name,
    subject: row.subject,
    opTypeCode: row.opTypeCode,
    urnRows: serializeUrnRows(
      row.urnItems?.length > 0
        ? row.urnItems.map((item) => ({ urn: item.urn, enabled: item.enabled }))
        : row.urns.map((urn) => ({ urn, enabled: true })),
    ),
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    groupId: values.groupId,
    name: String(values.name ?? "").trim(),
    subject: String(values.subject ?? "").trim(),
    opTypeCode: String(values.opTypeCode ?? "").trim(),
    urns: urnPayloadOf(values.urnRows),
    remark: optionalText(values.remark),
  });

  return (
    <>
      <PageHeader
        title="权限管理"
        subtitle="权限点由一个名称和对应的操作组成，左侧按分组切换查看。"
      />
      {tab === "perms" ? stats.statCards : groupStats.statCards}
      <TabBar
        ariaLabel="权限管理视图"
        className="mb-4"
        items={PERMS_TABS.map((option) => ({ key: option.value, label: option.label }))}
        value={tab}
        onChange={setTab}
      />

      <div className={cn("min-h-0 flex-1 flex-col", tab === "perms" ? "flex" : "hidden")}>
        <CrudPage<AdmPermVo>
        title="权限管理"
        showHeader={false}
        prefix="/adm/perm"
      columns={columns}
      extraQuery={stats.extraQuery}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
      onScopeChange={setScopeQuery}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="sort_order:asc"
      sortable={{ kind: "number", orderValue: (row) => row.sortOrder, scope: (row) => row.groupId, continuous: true }}
      searchPlaceholder="搜索权限名 / 主体 / URN / 备注"
      scope={{
        title: "权限分组",
        param: "group_id",
        field: "groupId",
        options: (groupsQuery.data ?? []).map((group) => ({
          value: group.id,
          label: group.name,
          treeCode: group.treeCode,
        })),
        queryFor: groupQueryFor,
        loading: groupsQuery.isLoading,
        emptyText: "还没有权限分组，请先到「权限分组」创建，再回来录入权限点。",
        hint: "选中分组后只列该分组（含子分组）的权限，新建时自动归入该分组；最末层（类型）才是权限的归属分组。",
      }}
      emptyDescription="这个分组下还没有权限。先到「权限分组」建好并启用分组，再按访问路径逐个添加。"
      toForm={toForm}
      toPayload={toPayload}
        />
      </div>

      <div className={cn("min-h-0 flex-1 flex-col", tab === "groups" ? "flex" : "hidden")}>
        <EmbeddedPermissionGroupsPage stats={groupStats} />
      </div>
    </>
  );
}
