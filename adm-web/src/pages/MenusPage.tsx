import { useEffect, useMemo, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Download, Eye, EyeOff, ListTree, Plus, RefreshCw, XCircle } from "lucide-react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { PAGE_COMPONENTS } from "@/pages/registry";
import { ICON_NAMES } from "@/components/layout/nav";
import { Badge, Button, Checkbox, Field, Select } from "@/components/ui/primitives";
import { Modal, useToast } from "@/components/ui/overlay";
import { OptionButtons } from "@/components/ui/OptionButtons";
import { activeRecords } from "@/lib/active";
import { menuApi, menuRefApi } from "@/lib/api";
import type { AdmAppVo, AdmMenuRefImportVo, AdmMenuVo, FormValues, PageQuery } from "@/lib/types";
import {
  useAllAppOptions,
  useAllMenuOptions,
  useAppOptions,
  useMenuOptions,
} from "@/lib/queries";
import { shortId } from "@/lib/utils";

const LINK_TYPE: Record<number, { label: string; tone: "info" | "warn" | "violet" }> = {
  1: { label: "内链", tone: "info" },
  2: { label: "外链", tone: "warn" },
  3: { label: "iframe", tone: "violet" },
};

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/**
 * 「从应用引入」：把来源应用的若干子树整体摘进当前聚合应用。
 *
 * 只做装配、不做授权：引用行不复制来源的 `menu_perm`（设计文档 §4.4、§8），装配完把
 * 「没绑 perm 的裸入口」列出来，由管理员显式去绑。勾目录即整棵子树，一个都不勾表示
 * 整棵源树——开新门户时最常用。
 */
function ImportMenusModal({
  open,
  onClose,
  portal,
  apps,
  menus,
}: {
  open: boolean;
  onClose: () => void;
  portal: AdmAppVo | undefined;
  apps: AdmAppVo[];
  menus: AdmMenuVo[];
}) {
  const toast = useToast();
  const queryClient = useQueryClient();
  const [srcAppId, setSrcAppId] = useState("");
  const [picked, setPicked] = useState<Set<string>>(() => new Set());
  const [parentCode, setParentCode] = useState("");
  const [mode, setMode] = useState<"subtree" | "flat">("subtree");
  const [saving, setSaving] = useState(false);
  const [result, setResult] = useState<AdmMenuRefImportVo | null>(null);

  /** 候选来源只列独立应用（`kind = 1`）、启用中、且与门户同端：跨端引用的行本壳画不出来。 */
  const sourceApps = useMemo(
    () =>
      apps.filter((app) => app.kind === 1 && app.enabled && app.clientType === portal?.clientType),
    [apps, portal],
  );
  const srcApp = sourceApps.find((app) => app.id === srcAppId);

  // 每次打开回到默认状态；关闭期间不重置，避免动画中途闪烁。
  useEffect(() => {
    if (!open) return;
    setSrcAppId(sourceApps[0]?.id ?? "");
    setPicked(new Set());
    setParentCode("");
    setMode("subtree");
    setResult(null);
    // 只响应「打开」这一件事：来源列表刷新不该打断用户已做的勾选。
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  const srcMenus = useMemo(
    () => (srcApp ? menus.filter((menu) => menu.appId === srcApp.id) : []),
    [menus, srcApp],
  );
  const portalMenus = useMemo(
    () => (portal ? menus.filter((menu) => menu.appId === portal.id) : []),
    [menus, portal],
  );

  /**
   * 勾选按子树去重：勾父级就摘掉已勾的子级（已被覆盖），取消父级就一并取消子级。
   * 后端拿到的是前缀并集，允许父子都勾只会让「取消父级却还有行被装配」这种歧义出现。
   */
  const toggle = (treeCode: string) =>
    setPicked((current) => {
      const next = new Set(current);
      if (next.has(treeCode)) {
        for (const code of [...next]) if (code.startsWith(treeCode)) next.delete(code);
      } else {
        for (const code of [...next]) {
          if (code.startsWith(treeCode) || treeCode.startsWith(code)) next.delete(code);
        }
        next.add(treeCode);
      }
      return next;
    });

  /** 预演将装配的行：一个都没勾 = 整棵源树；`flat` 再滤掉还有下级的行。 */
  const preview = useMemo(() => {
    const roots = picked.size
      ? [...picked]
      : srcMenus.filter((menu) => menu.treeCode.length === 3).map((menu) => menu.treeCode);
    const inScope = srcMenus.filter((menu) => roots.some((root) => menu.treeCode.startsWith(root)));
    if (mode === "subtree") return inScope;
    return inScope.filter(
      (menu) =>
        !inScope.some(
          (other) =>
            other.treeCode.length > menu.treeCode.length && other.treeCode.startsWith(menu.treeCode),
        ),
    );
  }, [mode, picked, srcMenus]);

  const confirm = async () => {
    if (!portal || !srcApp) return;
    setSaving(true);
    try {
      const response = await menuRefApi.import({
        appId: portal.id,
        srcAppCode: srcApp.code,
        srcTreeCodes: [...picked],
        parentCode: parentCode || null,
        mode,
      });
      setResult(response ?? null);
      const imported = Number(response?.imported ?? 0);
      const skipped = Number(response?.skipped ?? 0);
      if (imported > 0) {
        toast.success(
          `已装配 ${imported} 行`,
          skipped ? `另有 ${skipped} 行被跳过，原因见清单` : undefined,
        );
      } else {
        toast.info("没有新增引用行", skipped ? `${skipped} 行被跳过，原因见清单` : undefined);
      }
      await queryClient.invalidateQueries({ queryKey: [menuApi.prefix] });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "装配失败，请稍后重试");
    } finally {
      setSaving(false);
    }
  };

  return (
    <Modal
      open={open}
      onClose={onClose}
      title="从应用引入菜单"
      description={
        portal
          ? `把其它应用的菜单摘进「${portal.name}」。引用行只记来源与跳转地址，不复制页面、不复制权限。`
          : "先选择一个聚合应用。"
      }
      width="max-w-[760px]"
      dismissable={!saving}
      footer={
        result ? (
          <Button variant="primary" onClick={onClose}>
            完成
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={onClose} disabled={saving}>
              取消
            </Button>
            <Button
              variant="primary"
              onClick={() => void confirm()}
              disabled={saving || !srcApp || preview.length === 0}
            >
              {saving ? "装配中…" : `装配（${preview.length} 行）`}
            </Button>
          </>
        )
      }
    >
      <div className="space-y-3">
        {sourceApps.length === 0 ? (
          <p className="rounded-lg border border-line bg-sunken px-3 py-6 text-center text-[12px] text-muted">
            没有可引入的来源应用。来源必须是启用中、与本应用同端的独立应用。
          </p>
        ) : (
          <>
            <div className="flex flex-wrap items-start gap-3">
              <Field label="来源应用" className="min-w-[200px]">
                <Select
                  value={srcAppId}
                  onChange={(event) => {
                    setSrcAppId(event.target.value);
                    setPicked(new Set());
                  }}
                  className="h-8 text-[12.5px]"
                  disabled={Boolean(result)}
                >
                  {sourceApps.map((app) => (
                    <option key={app.id} value={app.id}>
                      {`${app.name}（${app.code}）`}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="装配方式">
                <OptionButtons
                  ariaLabel="装配方式"
                  value={mode}
                  onChange={(next) => setMode(next === "flat" ? "flat" : "subtree")}
                  disabled={Boolean(result)}
                  options={[
                    { value: "subtree", label: "保留层级" },
                    { value: "flat", label: "只要叶子" },
                  ]}
                />
              </Field>
              <Field label="挂到" className="min-w-[200px]">
                <Select
                  value={parentCode}
                  onChange={(event) => setParentCode(event.target.value)}
                  className="h-8 text-[12.5px]"
                  disabled={Boolean(result)}
                >
                  <option value="">聚合应用的根</option>
                  {portalMenus.map((menu) => (
                    <option key={menu.treeCode} value={menu.treeCode}>
                      {`${"　".repeat(Math.max(0, menu.treeCode.length / 3 - 1))}${menu.name}`}
                    </option>
                  ))}
                </Select>
              </Field>
            </div>

            <div className="max-h-[300px] overflow-auto rounded-lg border border-line">
              {srcMenus.length === 0 ? (
                <p className="px-3 py-8 text-center text-[12px] text-muted">该来源应用还没有菜单。</p>
              ) : (
                srcMenus.map((menu) => {
                  const depth = Math.max(0, menu.treeCode.length / 3 - 1);
                  // 已被勾中的祖先覆盖：仍显示勾选态，但点它只会取消自己那条前缀，故置灰。
                  const covered = [...picked].some(
                    (code) => code !== menu.treeCode && menu.treeCode.startsWith(code),
                  );
                  return (
                    <label
                      key={menu.id}
                      className="flex cursor-pointer items-center gap-2 border-b border-line/70 px-3 py-2 transition-colors last:border-b-0 hover:bg-row-hover"
                    >
                      <Checkbox
                        checked={picked.has(menu.treeCode) || covered}
                        onChange={() => toggle(menu.treeCode)}
                        label={undefined}
                        disabled={covered || Boolean(result)}
                      />
                      <span className="min-w-0 flex-1" style={{ paddingLeft: depth * 14 }}>
                        <span className="flex items-center gap-1.5">
                          <span className="truncate font-medium text-ink">{menu.name}</span>
                          {!menu.component && <Badge tone="info">目录</Badge>}
                          {(!menu.enabled || !menu.visible) && (
                            <Badge tone="warn">{menu.enabled ? "隐藏" : "停用"}</Badge>
                          )}
                        </span>
                        <span className="block truncate text-[11px] text-muted">
                          {menu.path || "--"}
                        </span>
                      </span>
                      <span className="shrink-0 text-[11px] text-muted">{menu.code}</span>
                    </label>
                  );
                })
              )}
            </div>

            <p className="text-[11.5px] leading-relaxed text-muted">
              一个都不勾表示引入整棵源树。勾目录即带上它的全部下级，要单独摘某个叶子就勾它自己。
              停用 / 隐藏的源菜单会被跳过，不会装配出来。
            </p>

            {result && (
              <div className="space-y-2 rounded-lg border border-line bg-sunken px-3 py-2.5">
                <p className="text-[12px] text-ink">
                  新建 <b>{Number(result.imported)}</b> 行，跳过{" "}
                  <b>{Number(result.skipped)}</b> 行。
                </p>
                {result.skippedItems.length > 0 && (
                  <div>
                    <p className="text-[11.5px] font-medium text-ink-soft">跳过明细</p>
                    <ul className="mt-1 max-h-[120px] space-y-0.5 overflow-auto text-[11.5px] text-muted">
                      {result.skippedItems.map((item) => (
                        <li key={item}>{item}</li>
                      ))}
                    </ul>
                  </div>
                )}
                {result.unbind.length > 0 && (
                  <div>
                    <p className="text-[11.5px] font-medium text-ink-soft">
                      裸入口（未绑权限，所有可见者都能点）
                    </p>
                    <p className="mt-1 max-h-[120px] overflow-auto text-[11.5px] leading-relaxed text-muted">
                      {result.unbind.join("、")}
                    </p>
                  </div>
                )}
                <p className="text-[11.5px] leading-relaxed text-muted">
                  装配不复制权限：接口能不能调仍由来源应用里的 perm URN 决定，需要时到权限分配里补绑。
                </p>
              </div>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}

export function MenusPage() {
  // tab 只列启用应用；「应用」列的名称映射用全量，停用应用下的菜单在维护页仍要能翻出应用名。
  const appsQuery = useAppOptions();
  const allAppsQuery = useAllAppOptions();
  const menusQuery = useMenuOptions();
  /** 引入弹窗要看停用 / 隐藏的源菜单（要标出来、也要能解释「为什么被跳过」），所以另取一份全量。 */
  const allMenusQuery = useAllMenuOptions();
  const apps = appsQuery.data ?? [];
  const toast = useToast();
  const queryClient = useQueryClient();
  const [importOpen, setImportOpen] = useState(false);
  /** 正在纠偏的引用行 id：逐行互斥，避免同一行连点两次。 */
  const [resyncing, setResyncing] = useState<string | null>(null);
  /** 应用多于一个时顶部 tab 分应用；选中态由页面持有，收窄条件折进 extraQuery。 */
  const [appTab, setAppTab] = useState<string | null>(null);
  const showAppTabs = apps.length > 1;
  const activeApp = appTab && apps.some((app) => app.id === appTab) ? appTab : null;
  /**
   * 「当前正在编辑的应用」：tab 选中优先，只有一个应用时就是它。
   * 引入菜单、判断是否聚合应用都看这个而不是看 tab——单应用时页面上根本没有 tab。
   */
  const currentApp =
    apps.find((app) => app.id === activeApp) ?? (apps.length === 1 ? apps[0] : undefined);
  const extraQuery = useMemo<PageQuery>(
    () => (activeApp ? { app_id: activeApp } : {}),
    [activeApp],
  );

  const stats = useCrudStatCards({
    prefix: "/adm/menu",
    storageKey: "adm-menus-stats",
    title: "菜单概览",
    unit: "个",
    cols: "sm:grid-cols-2 lg:grid-cols-4",
    scopeQuery: extraQuery,
    buckets: [
      {
        key: "all",
        label: "全部菜单",
        query: {},
        icon: <ListTree size={20} />,
        clickable: false,
        footer: "当前应用可见范围",
      },
      {
        key: "visible",
        label: "显示",
        query: { visible: true },
        icon: <Eye size={20} />,
        accent: "success",
        footer: "点击只看显示菜单",
      },
      {
        key: "hidden",
        label: "隐藏",
        query: { visible: false },
        icon: <EyeOff size={20} />,
        accent: "warn",
        footer: "点击只看隐藏菜单",
      },
      {
        key: "disabled",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用菜单",
      },
    ],
  });

  const appName = useMemo(() => {
    const map = new Map<string, string>();
    for (const app of allAppsQuery.data ?? []) map.set(app.id, app.name);
    return map;
  }, [allAppsQuery.data]);

  /**
   * 父节点下拉按表单里当前 appId 过滤：treeCode 只在应用内唯一，
   * 跨应用选父节点一定会被后端拒绝，没必要让用户选得到。
   */
  const parentOptions = (values: FormValues) => {
    const appId = String(values.appId ?? "");
    return (menusQuery.data ?? [])
      .filter((menu) => !appId || menu.appId === appId)
      .map((menu) => ({
        value: menu.treeCode,
        label: `${"　".repeat(Math.max(0, menu.treeCode.length / 3 - 1))}${menu.name}`,
      }));
  };

  /** 单行纠偏：按来源菜单重刷快照。来源已不可用时服务端把这行停用，而不是删掉。 */
  const resync = async (row: AdmMenuVo) => {
    setResyncing(row.id);
    try {
      const response = await menuRefApi.resync({ id: row.id });
      const updated = Number(response?.updated ?? 0);
      const disabled = Number(response?.disabled ?? 0);
      if (disabled > 0) {
        toast.info(
          "来源已不可用，该入口已停用",
          "来源菜单被删 / 停用 / 隐藏时不会删掉引用行，只停用它。",
        );
      } else if (updated > 0) {
        toast.success("快照已同步", "已按来源菜单重刷路径 / 页面 / 类型 / 图标。");
      } else {
        toast.info("快照已是最新");
      }
      await queryClient.invalidateQueries({ queryKey: [menuApi.prefix] });
    } catch (error) {
      toast.error(error instanceof Error ? error.message : "同步失败，请稍后重试");
    } finally {
      setResyncing(null);
    }
  };

  const columns: CrudColumn<AdmMenuVo>[] = [
    {
      key: "name",
      label: "菜单",
      filter: true,
      className: "whitespace-nowrap",
      render: (row) => {
        const depth = Math.max(0, row.treeCode.length / 3 - 1);
        return (
          <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
            <span className="text-muted/50">{"·".repeat(depth)}</span>
            <span className="font-medium text-ink">{row.name}</span>
          </span>
        );
      },
    },
    ...(allAppsQuery.data !== undefined && allAppsQuery.data.length > 1
      ? [
          {
            key: "appId",
            label: "应用",
            filter: {
              options: activeRecords(allAppsQuery.data).map((app) => ({ value: app.id, label: app.name })),
            },
            className: "whitespace-nowrap",
            render: (row: AdmMenuVo) => appName.get(row.appId) ?? shortId(row.appId),
          } satisfies CrudColumn<AdmMenuVo>,
        ]
      : []),
    {
      key: "code",
      label: "编码",
      type: "code",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[220px] max-[1400px]:max-w-[100px]",
    },
    {
      key: "path",
      label: "路径",
      type: "code",
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[220px] max-[1400px]:max-w-[110px]",
    },
    {
      key: "linkType",
      label: "类型",
      type: "number",
      filter: {
        options: Object.entries(LINK_TYPE).map(([value, meta]) => ({ value, label: meta.label })),
      },
      className: "whitespace-nowrap",
      render: (row) => {
        const type = LINK_TYPE[row.linkType] ?? { label: `类型 ${row.linkType}`, tone: "info" as const };
        return <Badge tone={type.tone}>{type.label}</Badge>;
      },
    },
    {
      key: "refMenuId",
      label: "来源",
      filter: { exact: true, placeholder: "来源菜单 ID" },
      className: "whitespace-nowrap",
      render: (row) =>
        row.refMenuId ? (
          <span
            className="inline-flex"
            title="引用行：路径 / 页面 / 类型 / 图标跟随来源菜单（快照），名称与层级由本应用决定"
          >
            <Badge tone="violet">引用</Badge>
          </span>
        ) : (
          <span className="text-ink-soft/50">--</span>
        ),
    },
    {
      key: "visible",
      label: "显示",
      filter: true,
      className: "whitespace-nowrap",
      toggle: { labels: { on: "显示", off: "隐藏" } },
    },
    { key: "enabled", label: "启用", filter: true, className: "whitespace-nowrap", toggle: {} },
  ];

  const fields: CrudField[] = [
    {
      name: "appId",
      label: "所属应用",
      type: "select",
      required: true,
      createOnly: true,
      options: activeRecords(appsQuery.data).map((app) => ({ value: app.id, label: `${app.name}（${app.code}）` })),
      hint: appsQuery.data?.length ? "treeCode 只在应用内唯一。" : "还没有启用的应用，请先到「应用管理」创建或启用。",
    },
    {
      name: "parentCode",
      label: "父节点",
      type: "select",
      createOnly: true,
      options: parentOptions,
      resetOn: ["appId"],
      hint: "只列出同一应用下的菜单；不选上级则创建根节点，层级编码由系统生成。",
    },
    { name: "code", label: "编码", required: true, placeholder: "同一应用内唯一，如 system:user" },
    { name: "name", label: "名称", required: true, placeholder: "同一应用内唯一" },
    {
      name: "path",
      label: "路径",
      required: true,
      placeholder: "内链以 / 开头；外链/iframe 填完整 URL",
      hint: "「来源」列显示「引用」的行，路径 / 页面 / 类型 / 图标由来源菜单决定，在这里改不会生效。",
    },
    {
      name: "component",
      label: "对应页面",
      type: "select",
      options: Object.keys(PAGE_COMPONENTS).map((key) => ({ value: key, label: key })),
      hint: "留空表示这是一个目录节点。只能选系统里已登记的页面；没登记的页面不会出现在侧栏。",
    },
    {
      name: "linkType",
      label: "链接类型",
      type: "select",
      required: true,
      fixedOptions: true,
      defaultValue: "1",
      options: [
        { value: "1", label: "1 · 内链" },
        { value: "2", label: "2 · 外链" },
        { value: "3", label: "3 · iframe" },
      ],
      validate: (_value, values) => {
        const path = String(values.path ?? "").trim();
        const type = Number(values.linkType ?? 1);
        if (!path) return null;
        if (type === 1 && !path.startsWith("/")) return "内链路径需以 / 开头";
        if (type !== 1 && !/^https?:\/\//i.test(path)) return "外链 / iframe 需填写完整 URL（http(s)://…）";
        return null;
      },
    },
    {
      name: "icon",
      label: "图标",
      type: "select",
      options: ICON_NAMES.map((name) => ({ value: name, label: name })),
      hint: "从当前前端图标表里选择；留空则用默认图标。",
    },
    { name: "keepAlive", label: "页面缓存", type: "switch", defaultValue: false },
    { name: "remark", label: "备注", type: "textarea" },
  ];

  const toForm = (row: AdmMenuVo): FormValues => ({
    appId: row.appId,
    parentCode: "",
    code: row.code,
    name: row.name,
    path: row.path,
    component: row.component ?? "",
    linkType: String(row.linkType ?? 1),
    icon: row.icon ?? "",
    keepAlive: row.keepAlive,
    remark: row.remark ?? "",
  });

  /**
   * 引用行的 `path / component / linkType / icon / keepAlive` 是来源菜单的快照：不提交。
   * 快照靠 `/ref/resync` 纠偏，让表单随手改会把「快照与来源一致」交给客户端保证（§6.3）。
   */
  const toPayload = (values: FormValues, mode: "create" | "edit", row?: AdmMenuVo) => {
    const base: Record<string, unknown> = {
      code: String(values.code ?? "").trim(),
      name: String(values.name ?? "").trim(),
      path: String(values.path ?? "").trim(),
      component: optionalText(values.component),
      linkType: Number(values.linkType ?? 1),
      icon: optionalText(values.icon),
      keepAlive: Boolean(values.keepAlive),
      remark: optionalText(values.remark),
    };
    if (mode === "create") {
      base.appId = values.appId;
      base.parentCode = optionalText(values.parentCode);
    }
    if (row?.refMenuId) {
      for (const key of ["path", "component", "linkType", "icon", "keepAlive"]) delete base[key];
    }
    return base;
  };

  return (
    <>
      <CrudPage<AdmMenuVo>
        title="菜单管理"
        subtitle="菜单按应用分开维护，排列顺序决定侧栏的显示顺序。"
        prefix="/adm/menu"
        columns={columns}
        fields={fields}
        itemLabel={(row) => row.name}
        defaultOrderBy="tree_code:asc"
        sortable={{ kind: "tree", treeCode: (row) => row.treeCode, scope: (row) => row.appId }}
        searchPlaceholder="搜索菜单名 / 编码 / 路径"
        toolbarExtra={
          <Button
            variant="ghost"
            onClick={() => setImportOpen(true)}
            disabled={currentApp?.kind !== 2}
            title={
              currentApp?.kind === 2
                ? "把其它应用的菜单摘进本应用"
                : "只有聚合应用（应用类型 = 聚合）才需要拼装别人的菜单"
            }
          >
            <Download size={14} /> 从应用引入
          </Button>
        }
        extraQuery={stats.extraQuery}
        statCards={stats.statCards}
        onStatFiltersChange={stats.onStatFiltersChange}
        onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
        createDefaults={activeApp ? { appId: activeApp } : undefined}
        tabs={
          showAppTabs
            ? {
                ariaLabel: "应用",
                options: apps.map((app) => ({
                  value: app.id,
                  label: app.name,
                })),
                selected: activeApp,
                onSelect: setAppTab,
              }
            : undefined
        }
        createLabel="新建菜单"
        emptyDescription="该应用下还没有菜单行；先建根菜单，再用行内「添加子级」逐级补齐。"
        rowActions={(row, { openCreate, canCreate }) => (
          <>
            {/* 停用菜单下的子菜单在侧栏与授权里一律不可见，新建出来就是孤儿，所以停用行不给「添加子级」。 */}
            {canCreate && row.enabled && (
              <Button
                size="sm"
                variant="ghost"
                title={`在「${row.name}」下新建子菜单`}
                onClick={() => {
                  // 先切到父节点所属应用：否则新子节点会因为列表仍停在别的应用而「消失」。
                  setAppTab(row.appId);
                  openCreate(
                    { appId: row.appId, parentCode: row.treeCode },
                    `将在「${row.name}」下创建子菜单，所属应用与父节点已预填。`,
                  );
                }}
              >
                <Plus size={13} /> 添加子级
              </Button>
            )}
            {row.refMenuId && (
              <Button
                size="sm"
                variant="ghost"
                disabled={resyncing === row.id}
                title={`按来源菜单重刷「${row.name}」的路径 / 页面 / 类型 / 图标`}
                onClick={() => void resync(row)}
              >
                <RefreshCw size={13} className={resyncing === row.id ? "animate-spin" : undefined} />
                重新同步
              </Button>
            )}
          </>
        )}
        toForm={toForm}
        toPayload={toPayload}
      />

      <ImportMenusModal
        open={importOpen}
        onClose={() => setImportOpen(false)}
        portal={currentApp}
        apps={allAppsQuery.data ?? []}
        menus={allMenusQuery.data ?? []}
      />
    </>
  );
}
