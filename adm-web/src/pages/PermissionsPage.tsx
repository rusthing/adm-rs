import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";
import { opTypeApi } from "@/lib/api";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { Switch } from "@/components/ui/primitives";
import { treeGroupQuery } from "@/components/crud/scope";
import type { AdmPermVo, FormValues } from "@/lib/types";
import { usePermGroupOptions } from "@/lib/queries";
import { PERM_SUBJECTS, subjectTreeCode } from "@/lib/perm-subject";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** 从 URN 文本域解析出去重后的 URN 列表。 */
function urnListOf(value: FormValues[string]): string[] {
  return Array.from(
    new Set(
      String(value ?? "")
        .split(/\r?\n/)
        .map((urn) => urn.trim())
        .filter(Boolean),
    ),
  );
}

/** 解析逐 URN 开关状态；坏数据按空表处理，未出现的新 URN 默认启用。 */
function urnTogglesOf(value: FormValues[string]): Record<string, boolean> {
  if (typeof value !== "string" || !value.trim()) return {};
  try {
    const parsed: unknown = JSON.parse(value);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    return Object.fromEntries(
      Object.entries(parsed as Record<string, unknown>)
        .filter(([, enabled]) => typeof enabled === "boolean")
        .map(([urn, enabled]) => [urn, Boolean(enabled)]),
    );
  } catch {
    return {};
  }
}

export function PermissionsPage() {
  const groupsQuery = usePermGroupOptions();
  const opTypesQuery = useQuery({
    queryKey: ["opType", "options"],
    queryFn: () => opTypeApi.list({ _orderBy: "sort_order:asc" }),
    staleTime: 30_000,
  });

  const groupById = useMemo(() => {
    const map = new Map<string, { name: string; treeCode: string }>();
    for (const group of groupsQuery.data ?? []) {
      map.set(group.id, { name: group.name, treeCode: group.treeCode });
    }
    return map;
  }, [groupsQuery.data]);

  const groupByTree = useMemo(() => {
    const map = new Map<string, { name: string; treeCode: string }>();
    for (const group of groupsQuery.data ?? []) {
      map.set(group.treeCode, { name: group.name, treeCode: group.treeCode });
    }
    return map;
  }, [groupsQuery.data]);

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
      className: "whitespace-nowrap",
      render: (row) => <span className="font-medium text-ink">{row.name}</span>,
    },
    {
      key: "subject",
      label: "主体",
      className: "whitespace-nowrap",
      render: (row) => <span>{row.subject}</span>,
    },
    {
      key: "opTypeCode",
      label: "类型",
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
      className: "max-w-[28rem]",
      render: (row) => (
        <code
          className="block truncate font-mono text-[11.5px] text-accent-strong"
          title={row.urns.join("\n")}
        >
          {row.urns.join("、")}
        </code>
      ),
    },
    { key: "enabled", label: "启用", className: "whitespace-nowrap", toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "groupId",
      label: "权限分组",
      type: "select",
      required: true,
      options: (groupsQuery.data ?? []).map((group) => ({
        value: group.id,
        label: `${"　".repeat(Math.max(0, group.treeCode.length / 3 - 1))}${group.name}`,
      })),
      hint: groupsQuery.data?.length
        ? "按「菜单一级 / 主体 / 类型」四层选择，末层才挂权限；权限名在同一分组内唯一。"
        : "还没有权限分组，请先到「权限分组」创建。",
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
      name: "urns",
      label: "URN",
      type: "textarea",
      required: true,
      placeholder: "一行一个，如：\nGET:/adm/user/page\nGET:/adm/user/{id}",
      hint: "一条权限可以挂多条 URN，URN 全局唯一；表单提交时按 URN 合并，不再提交的会删除。",
    },
    {
      name: "urnToggles",
      label: "URN 启用状态",
      hint: "逐条控制是否为该 URN 授权。人工停用的 URN 只能在这里重新启用，服务上报路由不会自动恢复；停用后网关按未注册拒绝，可在管理面查询停用状态。",
      render: (value, onChange, values) => {
        const urns = urnListOf(values.urns);
        const toggles = urnTogglesOf(value);
        if (urns.length === 0) {
          return (
            <p className="text-[12px] text-ink-soft">
              先在上方填写 URN 列表，再逐条设置启用状态。
            </p>
          );
        }
        return (
          <div className="space-y-2 rounded-md border border-line bg-surface px-3 py-2">
            {urns.map((urn) => {
              const enabled = toggles[urn] !== false;
              return (
                <div key={urn} className="flex items-center justify-between gap-3">
                  <code
                    className="truncate font-mono text-[11.5px] text-accent-strong"
                    title={urn}
                  >
                    {urn}
                  </code>
                  <Switch
                    checked={enabled}
                    onChange={(next) =>
                      onChange(JSON.stringify({ ...toggles, [urn]: next }))
                    }
                    label={enabled ? "启用" : "停用"}
                  />
                </div>
              );
            })}
          </div>
        );
      },
    },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmPermVo): FormValues => {
    const toggleEntries =
      row.urnItems?.length > 0
        ? row.urnItems.map((item) => [item.urn, item.enabled] as const)
        : row.urns.map((urn) => [urn, true] as const);
    return {
      groupId: row.groupId,
      name: row.name,
      subject: row.subject,
      opTypeCode: row.opTypeCode,
      urns: row.urns.join("\n"),
      urnToggles: JSON.stringify(Object.fromEntries(toggleEntries)),
      remark: row.remark ?? "",
    };
  };

  const toPayload = (values: FormValues) => {
    const toggles = urnTogglesOf(values.urnToggles);
    return {
      groupId: values.groupId,
      name: String(values.name ?? "").trim(),
      subject: String(values.subject ?? "").trim(),
      opTypeCode: String(values.opTypeCode ?? "").trim(),
      urns: urnListOf(values.urns).map((urn) => ({
        urn,
        enabled: toggles[urn] !== false,
      })),
      remark: optionalText(values.remark),
    };
  };

  return (
    <CrudPage<AdmPermVo>
      title="权限管理"
      subtitle="权限点由一个名称和对应的操作组成，左侧按分组切换查看。"
      prefix="/adm/perm"
      columns={columns}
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
          disabled: !group.enabled,
        })),
        queryFor: groupQueryFor,
        loading: groupsQuery.isLoading,
        emptyText: "还没有权限分组，请先到「权限分组」创建，再回来录入权限点。",
        hint: "选中分组后只列该分组（含子分组）的权限，新建时自动归入该分组；最末层（类型）才是权限的归属分组。",
      }}
      filters={[
        {
          type: "select",
          name: "subject",
          label: "主体",
          options: PERM_SUBJECTS.map((item) => ({
            value: item.value,
            label: `${item.section} / ${item.label}`,
          })),
        },
        { type: "boolean", name: "enabled", label: "启用" },
      ]}
      emptyDescription="这个分组下还没有权限。先到「权限分组」建好分组，再按访问路径逐个添加。"
      toForm={toForm}
      toPayload={toPayload}
    />
  );
}
