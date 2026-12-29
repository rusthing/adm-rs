import { memo, useEffect, useMemo, useState } from "react";
import { keywordMatcher } from "@/lib/keyword";
import { useQueryClient } from "@tanstack/react-query";
import { Building2, CheckCircle2, Plus, XCircle } from "lucide-react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { listImportConfig } from "@/lib/list-import";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { idInQuery, narrowToSubtrees, subtreeIds } from "@/components/crud/scope";
import { ManagedPicker } from "@/components/picker/ManagedPicker";
import type { PickerColumn } from "@/components/picker/ManagedPicker";
import { Button, Checkbox, Input, Select } from "@/components/ui/primitives";
import { Modal, useToast } from "@/components/ui/overlay";
import { OptionButtons } from "@/components/ui/OptionButtons";
import { activeRecords } from "@/lib/active";
import { orgApi, realmOrgApi } from "@/lib/api";
import type { AdmOrgVo, AdmRealmOrgVo, AdmRealmVo, FormValues, PageQuery } from "@/lib/types";
import {
  optionKeys,
  useAllOrgTypeOptions,
  useOrgOptions,
  useOrgTypeOptions,
  useRealmOptions,
  useRealmOrgBindings,
} from "@/lib/queries";
import { shortId } from "@/lib/utils";

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/** 树层级：treeCode 每层 3 位，深度 0 为根。 */
function depthOf(treeCode: string): number {
  return Math.max(0, Math.floor(treeCode.length / 3) - 1);
}

/** 缩进只在「组织」列画一次，避免多列各写一份重复逻辑。 */
const OrgNameCell = memo(function OrgNameCell({ row }: { row: AdmOrgVo }) {
  const depth = depthOf(row.treeCode);
  return (
    <div className="flex min-w-0 flex-col">
      <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
        <span className="text-muted/50">{"·".repeat(depth)}</span>
        <span className="font-medium text-ink">{row.name}</span>
      </span>
      {row.fullName && (
        <span className="truncate text-[11px] text-muted" title={row.fullName}>
          {row.fullName}
        </span>
      )}
    </div>
  );
});

/**
 * 「添加组织」：从已有组织里多选，加入领域或移动到指定组织下。
 * 不新建组织，只写 realm_org 绑定或调整 parent_code。
 */
function AddOrgsModal({
  open,
  onClose,
  orgs,
  realms,
  activeRealm,
  realmOrgBindings,
  orgTypeName,
}: {
  open: boolean;
  onClose: () => void;
  orgs: AdmOrgVo[];
  realms: AdmRealmVo[];
  activeRealm: string | null;
  realmOrgBindings: AdmRealmOrgVo[];
  orgTypeName: Map<string, string>;
}) {
  const toast = useToast();
  const queryClient = useQueryClient();
  const [mode, setMode] = useState<"realm" | "move">("realm");
  const [realmId, setRealmId] = useState("");
  const [parentCode, setParentCode] = useState("");
  const [keyword, setKeyword] = useState("");
  const [selected, setSelected] = useState<Set<string>>(() => new Set());
  const [saving, setSaving] = useState(false);

  // 每次打开都回到默认状态；关闭期间不重置，避免动画中途闪烁。
  useEffect(() => {
    if (!open) return;
    setMode("realm");
    setRealmId(activeRealm ?? realms[0]?.id ?? "");
    setParentCode("");
    setKeyword("");
    setSelected(new Set());
    // 只响应「打开」这一件事，领域/组织数据在弹窗内保持当前选择。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  /** 已属于所选领域（绑定子树根及其全部子孙）的组织 id。 */
  const realmBound = useMemo(() => {
    const bound = new Set<string>();
    for (const binding of realmOrgBindings) {
      if (binding.realmId !== realmId) continue;
      for (const id of subtreeIds(orgs, binding.orgId)) bound.add(id);
    }
    return bound;
  }, [orgs, realmId, realmOrgBindings]);

  const target = orgs.find((org) => org.treeCode === parentCode);
  /**
   * 移动目标自身、它的整棵子树，以及它的所有祖先都不能作为被移动对象：
   * 前两者会挂到自己下面，祖先移到自己下面同样会形成环。
   */
  const moveLocked = useMemo(() => {
    const locked = new Set(target ? subtreeIds(orgs, target.id) : []);
    if (target) {
      const idByCode = new Map(orgs.map((org) => [org.treeCode, org.id]));
      for (let length = target.treeCode.length - 3; length >= 3; length -= 3) {
        const id = idByCode.get(target.treeCode.slice(0, length));
        if (id) locked.add(id);
      }
    }
    return locked;
  }, [orgs, target]);

  const candidates = useMemo(() => {
    const matches = keywordMatcher(keyword);
    return orgs.filter((org) => {
      if (mode === "realm" && realmBound.has(org.id)) return false;
      if (mode === "move" && moveLocked.has(org.id)) return false;
      return matches([org.name, org.fullName, org.code].filter(Boolean).join("\n"));
    });
  }, [keyword, mode, moveLocked, orgs, realmBound]);

  const toggle = (id: string) =>
    setSelected((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const switchMode = (next: string) => {
    setMode(next === "move" ? "move" : "realm");
    setSelected(new Set());
  };

  const confirm = async () => {
    const ids = [...selected];
    if (ids.length === 0) return;
    if (mode === "realm" && !realmId) {
      toast.error("请先选择领域");
      return;
    }
    setSaving(true);
    try {
      if (mode === "realm") {
        await Promise.all(ids.map((orgId) => realmOrgApi.add({ realmId, orgId })));
      } else {
        for (const id of ids) {
          await orgApi.modify({ id, parentCode: target?.treeCode ?? null });
        }
      }
      toast.success(
        mode === "realm" ? `已把 ${ids.length} 个组织加入领域` : `已移动 ${ids.length} 个组织`,
      );
      onClose();
    } catch (error) {
      toast.error(
        error instanceof Error
          ? error.message
          : mode === "realm"
            ? "部分组织加入领域失败，请刷新后确认"
            : "部分组织移动失败，请刷新后确认",
      );
    } finally {
      // 可能部分成功：无论成败都重新拉取绑定与组织树，保持界面与库一致。
      await queryClient.invalidateQueries({ queryKey: optionKeys.realmOrg });
      await queryClient.invalidateQueries({ queryKey: [orgApi.prefix] });
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="添加已有组织"
      description="从已有组织中选择，加入领域或移动到指定组织下；不会新建组织。"
      width="max-w-[720px]"
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={saving}>
            取消
          </Button>
          <Button
            variant="primary"
            onClick={() => void confirm()}
            disabled={saving || selected.size === 0 || (mode === "realm" && !realmId)}
          >
            {saving ? "提交中…" : `添加（${selected.size}）`}
          </Button>
        </>
      }
    >
      <div className="space-y-3">
        <OptionButtons
          ariaLabel="添加方式"
          value={mode}
          onChange={switchMode}
          options={[
            { value: "realm", label: "加入领域" },
            { value: "move", label: "移动到组织下" },
          ]}
        />

        {mode === "realm" ? (
          <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
            领域
            <Select
              value={realmId}
              onChange={(event) => {
                setRealmId(event.target.value);
                setSelected(new Set());
              }}
              className="h-8 w-auto min-w-[180px] text-[12.5px]"
            >
              {realms.length === 0 && <option value="">还没有领域</option>}
              {realms.map((realm) => (
                <option key={realm.id} value={realm.id}>
                  {realm.name}
                </option>
              ))}
            </Select>
          </label>
        ) : (
          <label className="flex items-center gap-2 text-[12.5px] text-ink-soft">
            上级组织
            <Select
              value={parentCode}
              onChange={(event) => {
                setParentCode(event.target.value);
                setSelected(new Set());
              }}
              className="h-8 w-auto min-w-[220px] text-[12.5px]"
            >
              <option value="">作为根组织</option>
              {orgs.map((org) => (
                <option key={org.treeCode} value={org.treeCode}>
                  {`${"　".repeat(depthOf(org.treeCode))}${org.name}`}
                </option>
              ))}
            </Select>
          </label>
        )}

        <Input
          value={keyword}
          onChange={(event) => setKeyword(event.target.value)}
          placeholder="搜索组织名 / 全名 / 编码"
          className="h-8 text-[12.5px]"
        />

        <div className="max-h-[300px] overflow-auto rounded-lg border border-line">
          {candidates.length === 0 ? (
            <p className="px-3 py-8 text-center text-[12.5px] text-muted">没有可添加的组织。</p>
          ) : (
            candidates.map((org) => (
              <label
                key={org.id}
                className="flex cursor-pointer items-center gap-2 border-b border-line/70 px-3 py-2 transition-colors last:border-b-0 hover:bg-row-hover"
              >
                <Checkbox
                  checked={selected.has(org.id)}
                  onChange={() => toggle(org.id)}
                  label={undefined}
                />
                <span className="min-w-0 flex-1">
                  <span className="flex items-center gap-1.5">
                    <span className="truncate font-medium text-ink">{org.name}</span>
                  </span>
                  <span className="block truncate text-[11px] text-muted">
                    {org.fullName || org.code || "--"}
                  </span>
                </span>
                <span className="shrink-0 text-[11px] text-muted">
                  {org.orgTypeId ? orgTypeName.get(org.orgTypeId) ?? "未分类" : "未分类"}
                </span>
              </label>
            ))
          )}
        </div>
        <p className="text-[12px] leading-relaxed text-muted">
          已选 {selected.size} 个组织。
          {mode === "realm"
            ? "已属于该领域（含下级）的组织不会重复出现。"
            : "目标组织自身及其下级不可选，避免形成环。"}
        </p>
      </div>
    </Modal>
  );
}

/**
 * 组织是全局一棵树（treeCode 全局唯一），与领域多对多：领域只决定「哪些组织属于该域」，
 * 不在组织表上存领域列。类型来自组织类型字典，成员关系在 org_user 上维护。
 */
/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/org`。 */
const importConfig = listImportConfig({
  prefix: "/adm/org",
  title: "组织",
  columns: [
    { label: "名称", field: "name", required: true },
    { label: "编码", field: "code" },
    { label: "全名", field: "fullName" },
    { label: "上级组织树编码", field: "parentCode" },
    { label: "组织类型 ID", field: "orgTypeId", kind: 1 },
    { label: "备注", field: "remark" },
  ],
});

export function OrgsPage() {
  const toast = useToast();
  const queryClient = useQueryClient();
  const orgsQuery = useOrgOptions();
  const orgs = orgsQuery.data ?? [];
  // 名称映射用全量（停用类型也要能翻出名字）；表单下拉用启用项，停用的只作为当前值保留。
  const allOrgTypesQuery = useAllOrgTypeOptions();
  const orgTypesQuery = useOrgTypeOptions();
  const realmsQuery = useRealmOptions();
  const realms = realmsQuery.data ?? [];
  /** 领域 tab 只在领域数 > 1 时出现；选中态由页面持有，收窄条件折进 extraQuery。 */
  const [realmTab, setRealmTab] = useState<string | null>(null);
  const showRealmTabs = realms.length > 1;
  // 新建表单按领域收窄上级组织、保存后写 realm_org 绑定，所以无论 tab 是否显示都要加载。
  const realmOrgBindings = useRealmOrgBindings();
  const activeRealm = realmTab && realms.some((realm) => realm.id === realmTab) ? realmTab : null;
  const [addOpen, setAddOpen] = useState(false);

  /**
   * 选中领域 → 该领域绑定的组织及其全部子孙 → `id` 的 is_in 条件；未选领域不收窄。
   * 领域绑定的是子树根（与可见范围同一套语义），展开子孙才能在该 tab 下看到完整的组织树。
   */
  const extraQuery = useMemo<PageQuery>(() => {
    if (!activeRealm) return {};
    const boundIds = (realmOrgBindings.data ?? [])
      .filter((binding) => binding.realmId === activeRealm)
      .map((binding) => binding.orgId);
    return idInQuery(narrowToSubtrees(orgs, boundIds).map((org) => org.id));
  }, [activeRealm, realmOrgBindings.data, orgs]);

  /** 组织 → 领域：领域绑定的是子树根，根下所有子孙都归该领域。 */
  const orgRealmMap = useMemo(() => {
    const map = new Map<string, string[]>();
    for (const binding of realmOrgBindings.data ?? []) {
      for (const id of subtreeIds(orgs, binding.orgId)) {
        const list = map.get(id) ?? [];
        list.push(binding.realmId);
        map.set(id, list);
      }
    }
    return map;
  }, [orgs, realmOrgBindings.data]);

  const orgTypeName = useMemo(() => {
    const map = new Map<string, string>();
    for (const type of allOrgTypesQuery.data ?? []) map.set(type.id, type.name);
    return map;
  }, [allOrgTypesQuery.data]);

  /**
   * 上级组织下拉：只在新建时出现，所以不存在「选到自己」的问题；缩进按 treeCode 深度。
   * 选了领域后只列该领域绑定组织（含子孙）作为上级，避免把组织挂到别的领域树下；
   * 该领域还没有任何绑定时退回全量，否则新建第一个组织会无从下手。
   */
  const parentCandidates = (values: FormValues): AdmOrgVo[] => {
    let candidates = orgsQuery.data ?? [];
    const realmId = String(values.realmId ?? "");
    if (realmId) {
      const boundIds = (realmOrgBindings.data ?? [])
        .filter((binding) => binding.realmId === realmId)
        .map((binding) => binding.orgId);
      if (boundIds.length > 0) {
        candidates = narrowToSubtrees(candidates, boundIds);
      }
    }
    return candidates;
  };

  const orgPickerColumns: PickerColumn<AdmOrgVo>[] = [
    {
      key: "name",
      label: "组织",
      render: (org) => (
        <div className="min-w-0">
          <div className="truncate font-medium text-ink">{org.name}</div>
          <div className="truncate text-[11px] text-muted">{org.fullName || org.code || "--"}</div>
        </div>
      ),
    },
    {
      key: "code",
      label: "编码",
      className: "w-[110px]",
      render: (org) => <span className="font-mono text-[11px] text-ink-soft">{org.code || "--"}</span>,
    },
    {
      key: "type",
      label: "类型",
      className: "w-[90px]",
      render: (org) => (
        <span className="truncate text-[11px] text-ink-soft">
          {org.orgTypeId ? orgTypeName.get(org.orgTypeId) ?? shortId(org.orgTypeId) : "未分类"}
        </span>
      ),
    },
  ];

  const stats = useCrudStatCards({
    prefix: "/adm/org",
    storageKey: "adm-orgs-stats",
    title: "组织概览",
    unit: "个",
    scopeQuery: extraQuery,
    buckets: [
      {
        key: "all",
        label: "全部组织",
        query: {},
        icon: <Building2 size={20} />,
        clickable: false,
        footer: "当前领域可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用组织",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用组织",
      },
    ],
  });

  const columns: CrudColumn<AdmOrgVo>[] = [
    {
      key: "name",
      label: "名称 / 全名",
      filter: {
        fields: [
          { label: "名称", field: "name", type: "text", required: true, placeholder: "组织名称包含…" },
          { label: "全名", field: "full_name", type: "text", required: false, placeholder: "组织全名包含…" },
        ],
      },
      className: "whitespace-nowrap",
      render: (row) => <OrgNameCell row={row} />,
    },
    {
      key: "orgTypeId",
      label: "类型",
      filter: {
        options: activeRecords(allOrgTypesQuery.data).map((type) => ({ value: type.id, label: type.name })),
      },
      className: "whitespace-nowrap",
      // 类型是字典列：按「表头 + 内容」实测宽度，不再均分剩余空间（规范 §6b）。
      fitWidth: true,
      render: (row) =>
        row.orgTypeId ? (
          <span>{orgTypeName.get(row.orgTypeId) ?? shortId(row.orgTypeId)}</span>
        ) : (
          <span className="text-muted">未分类</span>
        ),
    },
    {
      key: "code",
      label: "编码",
      type: "code",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[180px]",
      // 外部组织编号长度稳定，给固定宽度，避免自适应把剩余空间全塞给编码列。
      width: 160,
    },
    { key: "remark", label: "备注", filter: true, truncate: true, width: 240 },
    { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
  ];

  const realmPickerColumns: PickerColumn<AdmRealmVo>[] = [
    {
      key: "name",
      label: "领域",
      render: (realm) => (
        <div className="min-w-0">
          <div className="truncate font-medium text-ink">{realm.name}</div>
          <div className="truncate font-mono text-[11px] text-muted">{realm.code}</div>
        </div>
      ),
    },
  ];

  const fields: CrudField[] = [
    {
      name: "realmId",
      label: "领域",
      createOnly: true,
      render: (value, onChange) => (
        <ManagedPicker<AdmRealmVo>
          value={String(value ?? "")}
          onChange={(next) => onChange(next)}
          items={realms}
          rowId={(realm) => realm.id}
          rowLabel={(realm) => realm.name}
          rowSearchText={(realm) => [realm.name, realm.code, realm.id].filter(Boolean).join(" ")}
          columns={realmPickerColumns}
          title="选择领域"
          placeholder="选择领域"
          loading={realmsQuery.isLoading}
          emptyText="还没有领域，请先到「领域管理」创建。"
        />
      ),
      hint: "领域用于把组织归类隔离；保存后会建立领域↔组织绑定，上级组织也只列该领域的树。",
    },
    { name: "name", label: "名称", required: true, placeholder: "同一父节点下允许重名，靠 treeCode 区分" },
    {
      name: "parentCode",
      label: "上级组织",
      createOnly: true,
      resetOn: ["realmId"],
      span: 2,
      render: (value, onChange, values) => {
        const candidates = parentCandidates(values);
        // 已选领域时上级组织只能落在该领域内，只保留一个 tab；未选时可按领域切换。
        const realmId = String(values.realmId ?? "");
        const pickerRealms = (realmId ? realms.filter((realm) => realm.id === realmId) : realms).map(
          (realm) => ({ id: realm.id, label: realm.name }),
        );
        return (
          <ManagedPicker<AdmOrgVo>
            value={String(value ?? "")}
            onChange={(next) => onChange(next)}
            items={candidates}
            rowId={(org) => org.treeCode}
            rowLabel={(org) => org.name}
            rowSearchText={(org) => [org.name, org.fullName, org.treeCode, org.code, org.id].filter(Boolean).join(" ")}
            rowGroups={(org) => [org.id]}
            realms={pickerRealms}
            rowRealms={(org) => orgRealmMap.get(org.id) ?? []}
            treeNodeRealms={(node) => orgRealmMap.get(node.id) ?? []}
            tree={candidates.map((org) => ({
              id: org.id,
              label: org.name,
              treeCode: org.treeCode,
            }))}
            treeTitle="组织"
            treeEmptyText="该领域下还没有组织。"
            columns={orgPickerColumns}
            title="选择上级组织"
            placeholder="不选则创建根组织"
            loading={orgsQuery.isLoading}
            emptyText="没有匹配的组织"
          />
        );
      },
      hint: "不选上级则创建根组织。上级建好后不能再改，挂错层级只能删除重建；行内排序只调整同级之间的先后。",
    },
    {
      name: "fullName",
      label: "全名",
      placeholder: "如 集团.分厂.车间",
      hint: "可选，便于按路径检索；填写后在列表里作为副标题展示。",
    },
    {
      name: "code",
      label: "编码",
      placeholder: "可选，对接外部系统的组织编号",
      hint: "全局唯一；留空表示纯内部组织。",
    },
    {
      name: "orgTypeId",
      label: "组织类型",
      type: "select",
      options: (allOrgTypesQuery.data ?? []).map((type) => ({
        value: type.id,
        label: type.name,
        disabled: !type.enabled,
      })),
      hint: orgTypesQuery.data?.length
        ? "为空表示未分类。"
        : "还没有组织类型，可先到「组织类型」建一个。",
    },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmOrgVo): FormValues => ({
    parentCode: "",
    name: row.name,
    code: row.code ?? "",
    fullName: row.fullName ?? "",
    orgTypeId: row.orgTypeId ?? "",
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues, mode: "create" | "edit") => {
    const base: Record<string, unknown> = {
      name: String(values.name ?? "").trim(),
      code: optionalText(values.code),
      fullName: optionalText(values.fullName),
      orgTypeId: optionalText(values.orgTypeId),
      remark: optionalText(values.remark),
    };
    if (mode === "create") base.parentCode = optionalText(values.parentCode);
    return base;
  };

  return (
    <>
      <CrudPage<AdmOrgVo>
      title="组织管理"
      subtitle="组织按层级维护，可展开查看下级；有多个领域时用顶部标签切换。"
      prefix="/adm/org"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="tree_code:asc"
      sortable={{ kind: "tree", treeCode: (row) => row.treeCode }}
      extraQuery={stats.extraQuery}
      statCards={stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
      tabs={
        showRealmTabs
          ? {
              ariaLabel: "领域",
              options: activeRecords(realms).map((realm) => ({ value: realm.id, label: realm.name })),
              selected: activeRealm,
              onSelect: setRealmTab,
            }
          : undefined
      }
      searchPlaceholder="搜索组织名 / 全名 / 编码 / 备注"
      createLabel="新建组织"
      toolbarExtra={
        <Button variant="secondary" onClick={() => setAddOpen(true)}>
          <Plus size={15} /> 添加组织
        </Button>
      }
      createDefaults={{ realmId: activeRealm ?? realms[0]?.id ?? "" }}
      afterCreate={async (values, created) => {
        const realmId = String(values.realmId ?? "");
        if (!realmId || !created?.id) return;
        try {
          await realmOrgApi.add({ realmId, orgId: created.id });
          await queryClient.invalidateQueries({ queryKey: optionKeys.realmOrg });
        } catch (error) {
          toast.error(
            `组织已创建，但登记到所选领域失败：${error instanceof Error ? error.message : "请稍后重试绑定"}`,
          );
        }
      }}
      emptyDescription="还没有组织。先建根组织，再用行内「添加子级」逐级建成分厂 / 部门。"
      rowActions={(row, { openCreate, canCreate }) =>
        canCreate ? (
          <Button
            size="sm"
            variant="ghost"
            title={`在「${row.name}」下新建子组织`}
            onClick={() => {
              const prefix = row.fullName ?? row.name;
              openCreate(
                { parentCode: row.treeCode, fullName: `${prefix}.` },
                `将在「${row.name}」下创建子组织，上级组织已预填。`,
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
      />
      <AddOrgsModal
        open={addOpen}
        onClose={() => setAddOpen(false)}
        orgs={orgs}
        realms={realms}
        activeRealm={activeRealm}
        realmOrgBindings={realmOrgBindings.data ?? []}
        orgTypeName={orgTypeName}
      />
    </>
  );
}
