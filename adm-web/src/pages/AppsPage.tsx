import { useState } from "react";
import { KeyRound, Trash2 } from "lucide-react";
import type { CrudColumn, CrudField } from "@/components/crud/CrudPage";
import { CrudPage } from "@/components/crud/CrudPage";
import { useCrudStatCards } from "@/components/crud/crud-stats";
import { AppAccessDrawer } from "@/components/apps/AppAccessDrawer";
import { RowActionsMenu } from "@/components/ui/row-actions-menu";
import { listImportConfig } from "@/lib/list-import";
import { Badge } from "@/components/ui/primitives";
import { useAuth } from "@/auth/AuthContext";
import type { AdmAppVo, FormValues } from "@/lib/types";
import { AppWindow, CheckCircle2, XCircle } from "lucide-react";

/**
 * 端类型（`adm_app.client_type`）。
 *
 * 与 `adm-api/src/dic/client_type.rs` 一一对应，**值是权威口径**：后端按这个值
 * 过滤应用目录，uiam 各端按它分组渲染桌面。加枚举值要两边一起改。
 */
const CLIENT_TYPE: Record<number, { label: string; tone: "info" | "warn" | "violet" | "success" }> = {
  1: { label: "Web", tone: "info" },
  2: { label: "移动端", tone: "success" },
  3: { label: "平板端", tone: "violet" },
  4: { label: "桌面客户端", tone: "warn" },
};

const CLIENT_TYPE_OPTIONS = Object.entries(CLIENT_TYPE).map(([value, item]) => ({
  value,
  label: `${value} · ${item.label}`,
}));

/**
 * 应用类型（`adm_app.kind`）。
 *
 * 独立应用的菜单树就是它自己的路由表；聚合应用不产出页面组件，菜单由「引用其它
 * 应用的菜单」+ 自定义内链 / 外链拼装，点入口跳到归属应用里打开。改回 1 之前必须先
 * 解除它下面的引用行，服务端会挡。
 *
 * 外部应用是本平台之外的既有前端（老 admin-web 这类）：没有 adm 菜单树，但和
 * adm-web 一样共用 adm 单点会话（同源 adm_auth_token Cookie），打开时不用再登一次。
 * 桌面只按入口地址打开——站内路径开窗口，完整 http(s) 地址开新标签页。
 */
const APP_KIND: Record<number, { label: string; tone: "info" | "violet" | "warn" }> = {
  1: { label: "独立应用", tone: "info" },
  2: { label: "聚合应用", tone: "violet" },
  3: { label: "外部应用", tone: "warn" },
};

const APP_KIND_OPTIONS = Object.entries(APP_KIND).map(([value, item]) => ({
  value,
  label: `${value} · ${item.label}`,
}));

function optionalText(value: FormValues[string]): string | null {
  const text = typeof value === "string" ? value.trim() : "";
  // 空串显式传 null：ModifyDto 的 Option<String> 用 Some(None) 表达清空
  return text ? text : null;
}

/**
 * 应用是全局功能配置，与领域无关：
 * 领域只用于划分用户/组织的数据域，不参与应用、菜单、角色、权限的归属与隔离。
 *
 * 除了「菜单树归属」，这里还是**应用目录**本身：uiam 桌面壳启动时按端类型拉
 * `GET /adm/app/directory`，用 `code` 匹配本地渲染器、用 `homeUrl` 兜底打开。
 * 所以 `code` 不是随手起的标识——内置面板（settings / api / about / life）
 * 改了就找不到对应窗口。
 */
/** 列表导入：经 adm 代理走 IEH，逐行调用 `POST /adm/app`。 */
const importConfig = listImportConfig({
  prefix: "/adm/app",
  title: "应用",
  columns: [
    { label: "应用编码", field: "code", required: true },
    { label: "名称", field: "name", required: true },
    { label: "端类型", field: "clientType", kind: 1 },
    { label: "应用类型", field: "kind", kind: 1 },
    { label: "入口地址", field: "homeUrl" },
    { label: "图标", field: "icon" },
    { label: "联邦远程模块名", field: "remoteName" },
    { label: "联邦导出模块", field: "remoteModule" },
    { label: "联邦入口地址", field: "remoteEntry" },
    { label: "备注", field: "remark" },
    { label: "启用", field: "enabled", kind: 3 },
  ],
});

export function AppsPage() {
  const stats = useCrudStatCards({
    prefix: "/adm/app",
    storageKey: "adm-apps-stats",
    title: "应用概览",
    unit: "个",
    buckets: [
      {
        key: "all",
        label: "全部应用",
        query: {},
        icon: <AppWindow size={20} />,
        clickable: false,
        footer: "当前列表可见范围",
      },
      {
        key: "on",
        label: "启用",
        query: { enabled: true },
        icon: <CheckCircle2 size={20} />,
        accent: "success",
        footer: "点击只看启用应用",
      },
      {
        key: "off",
        label: "停用",
        query: { enabled: false },
        icon: <XCircle size={20} />,
        accent: "danger",
        footer: "点击只看停用应用",
      },
    ],
  });
  const { hasPerm } = useAuth();
  const canReadAccess = hasPerm("GET:/adm/app/{id}/access");
  const [accessApp, setAccessApp] = useState<AdmAppVo | null>(null);
  const [accessOpen, setAccessOpen] = useState(false);

  const openAccess = (row: AdmAppVo) => {
    setAccessApp(row);
    setAccessOpen(true);
  };

  const columns: CrudColumn<AdmAppVo>[] = [
    { key: "name", label: "应用", filter: true, render: (row) => <span className="font-medium text-ink">{row.name}</span> },
    { key: "code", label: "编码", width: 160, filter: true, render: (row) => <code className="font-mono text-[12px] text-ink-soft">{row.code}</code> },
    {
      key: "clientType",
      label: "端类型",
      type: "number",
      filter: {
        options: CLIENT_TYPE_OPTIONS.map((item) => ({
          value: item.value,
          label: item.label.split(" · ")[1] ?? item.label,
        })),
      },
      className: "whitespace-nowrap",
      render: (row) => {
        const type = CLIENT_TYPE[row.clientType] ?? { label: `类型 ${row.clientType}`, tone: "info" as const };
        return <Badge tone={type.tone}>{type.label}</Badge>;
      },
    },
    {
      key: "kind",
      label: "类型",
      type: "number",
      filter: {
        options: APP_KIND_OPTIONS.map((item) => ({
          value: item.value,
          label: item.label.split(" · ")[1] ?? item.label,
        })),
      },
      className: "whitespace-nowrap",
      render: (row) => {
        const kind = APP_KIND[row.kind] ?? { label: `类型 ${row.kind}`, tone: "info" as const };
        return <Badge tone={kind.tone}>{kind.label}</Badge>;
      },
    },
    {
      key: "homeUrl",
      label: "入口地址",
      width: 280,
      filter: true,
      truncate: true,
      truncateClassName: "max-w-[240px] max-[1400px]:max-w-[130px]",
      render: (row) =>
        row.homeUrl ? (
          <code className="font-mono text-[12px] text-ink-soft">{row.homeUrl}</code>
        ) : (
          <span className="text-ink-soft/60">前端内置</span>
        ),
    },
    { key: "enabled", label: "启用", filter: true, toggle: {} },
  ];

  const fields: CrudField[] = [
    { name: "code", label: "应用编码", required: true, placeholder: "全局唯一，如 syn（内置面板靠它匹配渲染器）" },
    { name: "name", label: "名称", required: true, placeholder: "全局唯一" },
    {
      name: "clientType",
      label: "端类型",
      type: "select",
      required: true,
      fixedOptions: true,
      defaultValue: "1",
      options: CLIENT_TYPE_OPTIONS,
      hint: "消费方按端拉取目录：移动端 App 只看到「移动端」的应用。",
    },
    {
      name: "kind",
      label: "应用类型",
      type: "select",
      required: true,
      fixedOptions: true,
      defaultValue: "1",
      options: APP_KIND_OPTIONS,
      hint: "聚合应用不产出页面：它的菜单由引用其它应用的菜单拼装，点入口跳到归属应用；外部应用（老系统）没有菜单树，共用 adm 单点登录，只按入口地址打开。",
    },
    {
      name: "homeUrl",
      label: "入口地址",
      type: "text",
      placeholder: "/syn-web/ 或 https://example.com/app",
      validate: (value) => {
        const url = String(value ?? "").trim();
        if (!url) return null;
        // 与后端 DTO 的 @len / 语义一致：站内路径以 / 开头，或者完整 http(s)
        if (url.length > 200) return "入口地址不超过 200 个字符";
        if (url.startsWith("/")) return null;
        return /^https?:\/\//i.test(url) ? null : "填站内路径（以 / 开头）或完整 http(s) 地址";
      },
      hint: "内置面板（系统设置 / 接口速查等）留空，由前端按编码渲染。",
    },
    {
      name: "icon",
      label: "图标",
      placeholder: "/icons/syn.svg 或 https://…/icon.png",
      validate: (value) => {
        const url = String(value ?? "").trim();
        if (!url) return null;
        if (url.length > 200) return "图标地址不超过 200 个字符";
        if (url.startsWith("/")) return null;
        return /^https?:\/\//i.test(url) ? null : "填站内路径（以 / 开头）或完整 http(s) 地址";
      },
      hint: "留空时桌面用应用名首字兜底。",
    },
    {
      name: "remoteName",
      label: "联邦远程模块名",
      placeholder: "msg-web",
      validate: (_value, values) => {
        const parts = [values.remoteName, values.remoteModule, values.remoteEntry].map((v) =>
          String(v ?? "").trim(),
        );
        const filled = parts.filter(Boolean).length;
        return filled === 0 || filled === 3
          ? null
          : "联邦三列（远程模块名 / 导出模块 / 入口地址）要么全填、要么全空";
      },
      hint: "与子应用 vite.config 的 federation.name 一致。三列（远程模块名 / 导出模块 / 入口）要么全填、要么全空：全填后 uiam 桌面按联邦应用动态加载，留空则按入口地址开 iframe / 新标签页。",
    },
    {
      name: "remoteModule",
      label: "联邦导出模块",
      placeholder: "msg-app",
      hint: "子应用 exposes 里的键，完整模块 id 为「远程模块名/导出模块」，如 msg-web/msg-app。",
    },
    {
      name: "remoteEntry",
      label: "联邦入口地址",
      placeholder: "/msg-web/remoteEntry.js 或 https://…/remoteEntry.js",
      validate: (value) => {
        const url = String(value ?? "").trim();
        if (!url) return null;
        if (url.length > 200) return "联邦入口地址不超过 200 个字符";
        if (url.startsWith("/")) return null;
        return /^https?:\/\//i.test(url) ? null : "填站内路径（以 / 开头）或完整 http(s) 地址";
      },
      hint: "remoteEntry.js 的地址。生产同源前缀带 -rs 的按实际填（adm-rs-web / dtw-rs-web）。",
    },
    { name: "remark", label: "备注", type: "textarea", hint: "应用目录里作为一句话简介展示。" },
  ];

  const toForm = (row: AdmAppVo): FormValues => ({
    code: row.code,
    name: row.name,
    clientType: String(row.clientType ?? 1),
    kind: String(row.kind ?? 1),
    homeUrl: row.homeUrl ?? "",
    icon: row.icon ?? "",
    remoteName: row.remoteName ?? "",
    remoteModule: row.remoteModule ?? "",
    remoteEntry: row.remoteEntry ?? "",
    remark: row.remark ?? "",
  });

  const toPayload = (values: FormValues) => ({
    code: String(values.code ?? "").trim(),
    name: String(values.name ?? "").trim(),
    clientType: Number(values.clientType ?? 1),
    kind: Number(values.kind ?? 1),
    homeUrl: optionalText(values.homeUrl),
    icon: optionalText(values.icon),
    remoteName: optionalText(values.remoteName),
    remoteModule: optionalText(values.remoteModule),
    remoteEntry: optionalText(values.remoteEntry),
    remark: optionalText(values.remark),
  });

  return (
    <>
    <CrudPage<AdmAppVo>
      title="应用管理"
      importConfig={importConfig}
      subtitle="应用既是菜单树的归属单位，也是 uiam 桌面的应用目录：端类型决定谁看得见，入口地址决定点开去哪。"
      prefix="/adm/app"
      columns={columns}
      fields={fields}
      itemLabel={(row) => row.name}
      defaultOrderBy="sort_order:asc"
      sortable={{ kind: "number", orderValue: (row) => row.sortOrder }}
      searchPlaceholder="搜索应用名 / 编码"
      emptyDescription="种子带平台管理、各控制台与内置面板；老 admin-web 以「外部应用」登记。新建应用后，再到「菜单管理」给它建菜单树（外部应用不需要菜单）。"
      toForm={toForm}
      toPayload={toPayload}
      extraQuery={stats.extraQuery}
      statCards={stats.statCards}
      onStatFiltersChange={stats.onStatFiltersChange}
      onResetFilters={stats.onResetFilters}
      extraFilterActive={stats.extraFilterActive}
      // 删除属于低频高危操作：有「更多」时收进更多菜单，复用 CrudPage 审核口令确认。
      canDelete={!canReadAccess}
      rowMore={
        canReadAccess
          ? (row, helpers) => (
              <RowActionsMenu
                items={[
                  {
                    key: "access",
                    label: "访问认证",
                    icon: KeyRound,
                    onSelect: () => openAccess(row),
                  },
                  {
                    key: "delete",
                    label: "删除",
                    icon: Trash2,
                    danger: true,
                    onSelect: () => void helpers.remove(row),
                  },
                ]}
              />
            )
          : undefined
      }
    />
    {accessApp && (
      <AppAccessDrawer
        app={accessApp}
        open={accessOpen}
        onClose={() => setAccessOpen(false)}
      />
    )}
  </>
  );
}
