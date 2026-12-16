import { useEffect, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { KeyRound, ShieldCheck, Trash2 } from "lucide-react";
import { useAuth } from "@/auth/AuthContext";
import { AuditPasswordField } from "@/components/ui/audit-password";
import { Drawer, useToast } from "@/components/ui/overlay";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  Input,
  Select,
  Spinner,
  Textarea,
} from "@/components/ui/primitives";
import { appAccessApi } from "@/lib/api";
import { ApiError } from "@/lib/http";
import { sm3 } from "@/lib/sm3";
import type { AdmAppVo } from "@/lib/types";
import {
  sharedBaselineFromStatus,
  type SharedCredentialBaseline,
} from "@/lib/appAccessWriteContract";
import { nextSharedBaselineTransition } from "@/lib/sharedCredentialDraft";

/**
 * 适配器编码必须与 adm-svr `ADAPTERS` 及数据库 CHECK 约束保持一致。
 * 尚未实现的适配器允许先保存协议参数，但 gateway 会 fail-closed，不会绕过登录。
 */
const ADAPTERS: { value: string; label: string; hint: string }[] = [
  { value: "none", label: "无需认证", hint: "不注入认证头；适用于 AMIS、Unity 或平台已统一认证的入口。" },
  { value: "basic", label: "HTTP Basic", hint: "使用用户名 + 密码生成 Authorization: Basic。" },
  { value: "bearer", label: "Bearer Token", hint: "把密码/token 写入 Authorization: Bearer。" },
  { value: "consul-token", label: "Consul Token", hint: "写入 X-Consul-Token，同时覆盖客户端伪造值。" },
  { value: "static-header", label: "自定义 Header", hint: "在 configJson 的 headerName 指定非敏感头名。" },
  { value: "node-red", label: "Node-RED", hint: "用户名+密码由网关换取上游会话；也可直接配置 Bearer 访问 token。" },
  { value: "dbx-session", label: "DBX 会话", hint: "只需密码；遇到验证码时拒绝自动登录并提示手动处理。" },
  { value: "adminer-form", label: "Adminer 表单", hint: "新标签页打开；JSON 填 driver/server/db，数据库密码填下方秘密。" },
  { value: "powerjob-app", label: "PowerJob（暂未开放）", hint: "4.3.9 的 appId 不是用户会话，且有历史越权风险；适配保持阻断。" },
  { value: "magic-token", label: "Magic-API Token", hint: "用户名+密码登录，从 magic-token 响应头换票并按用户缓存。" },
  { value: "redis-insight", label: "Redis Insight（暂未开放）", hint: "无应用级登录时选 none；子路径用 /redisweb + Keep 保留前缀。" },
];

const OPEN_MODES = [
  { value: "iframe", label: "窗口内嵌（iframe）" },
  { value: "external", label: "新标签页" },
];

function errorText(error: unknown): string {
  if (error instanceof ApiError) {
    if (error.code === "ADM00007") return "审核口令不正确";
    if (error.code === "ADM00008") return "口令尝试过于频繁，请稍后再试";
    if (error.code === "ADM00009") return "当前账号不可用，无法完成审核";
  }
  return error instanceof Error ? error.message : "请求失败，请稍后重试";
}

function isCredentialConflict(error: unknown): boolean {
  return error instanceof Error && error.message.includes("凭证已被其他操作修改");
}

function statusBadge(status?: string) {
  if (!status) return <Badge tone="neutral">未测试</Badge>;
  if (status === "success") return <Badge tone="success">测试通过</Badge>;
  if (status === "unsupported") return <Badge tone="warn">暂不支持测试</Badge>;
  return <Badge tone="danger">测试失败</Badge>;
}

/**
 * 应用访问认证配置抽屉。
 *
 * 策略保存与共享凭证保存是两个独立接口：秘密输入框始终为空，留空表示保留，
 * 任何读取接口都不返回秘密。清除共享凭证属于高危操作，复用统一审核口令校验。
 */
export function AppAccessDrawer({
  app,
  open,
  onClose,
  onChanged,
}: {
  app: AdmAppVo | null;
  open: boolean;
  onClose: () => void;
  onChanged?: () => void;
}) {
  const { hasPerm } = useAuth();
  const toast = useToast();
  const canConfig = hasPerm("PUT:/adm/app/{id}/access/config");
  const canShared = hasPerm("PUT:/adm/app/{id}/access/shared");

  const appId = app?.id ?? "";
  // 每次打开或切换应用都使用新的 query key，不复用旧缓存恢复可写基线；
  // 否则关闭重开/切回时，后台 GET 尚未完成就可能发出旧 expectedVersion 的写请求。
  const querySessionRef = useRef({ open: false, appId: "", epoch: 0 });
  if (open) {
    if (!querySessionRef.current.open || querySessionRef.current.appId !== appId) {
      querySessionRef.current = {
        open: true,
        appId,
        epoch: querySessionRef.current.epoch + 1,
      };
    }
  } else if (querySessionRef.current.open || querySessionRef.current.appId !== appId) {
    querySessionRef.current = { ...querySessionRef.current, open: false, appId };
  }
  const queryEpoch = querySessionRef.current.epoch;
  const query = useQuery({
    queryKey: ["app-access", appId, queryEpoch],
    queryFn: () => appAccessApi.status(appId),
    enabled: open && Boolean(appId),
    staleTime: 0,
    gcTime: 0,
  });
  const status = query.data;

  const [adapter, setAdapter] = useState("none");
  const [openMode, setOpenMode] = useState("iframe");
  const [personalEnabled, setPersonalEnabled] = useState(false);
  const [sharedEnabled, setSharedEnabled] = useState(false);
  const [fallback, setFallback] = useState(false);
  const [configJson, setConfigJson] = useState("");
  const [username, setUsername] = useState("");
  const [secret, setSecret] = useState("");
  const [auditPassword, setAuditPassword] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [savingConfig, setSavingConfig] = useState(false);
  const [savingShared, setSavingShared] = useState(false);
  const [clearing, setClearing] = useState(false);
  const initializedAppRef = useRef<string | null>(null);
  const usernameDirtyRef = useRef(false);
  const sharedBaselineRef = useRef<SharedCredentialBaseline | null>(null);
  const appliedBaselineKeyRef = useRef("");
  const [pendingSharedVersion, setPendingSharedVersion] = useState(false);

  useEffect(() => {
    if (open) {
      initializedAppRef.current = null;
      usernameDirtyRef.current = false;
      sharedBaselineRef.current = null;
      appliedBaselineKeyRef.current = "";
      setPendingSharedVersion(false);
      setError(null);
    }
  }, [open, appId]);

  useEffect(() => {
    if (!open || !status || status.appId !== appId) return;
    const nextBaseline = sharedBaselineFromStatus(status);
    const transition = nextSharedBaselineTransition(
      {
        appId,
        initializedAppId: initializedAppRef.current,
        usernameDirty: usernameDirtyRef.current,
        baseline: sharedBaselineRef.current,
        appliedBaselineKey: appliedBaselineKeyRef.current,
      },
      nextBaseline,
    );

    if (transition.kind === "unchanged") return;
    appliedBaselineKeyRef.current = transition.baselineKey;

    if (transition.kind === "first-init") {
      initializedAppRef.current = appId;
      usernameDirtyRef.current = false;
      sharedBaselineRef.current = transition.baseline;
      setPendingSharedVersion(false);
      setAdapter(status.adapter ?? "none");
      setOpenMode(status.openMode ?? "iframe");
      setPersonalEnabled(Boolean(status.personalEnabled));
      setSharedEnabled(Boolean(status.sharedEnabled));
      setFallback(Boolean(status.allowSharedFallback));
      setConfigJson(status.configJson ?? "");
      setUsername(status.sharedUsername ?? "");
      setSecret("");
      setAuditPassword("");
      return;
    }

    if (transition.kind === "draft-conflict") {
      // 他人已推进共享凭证版本。不能静默使用新基线覆盖管理员尚未提交的用户名；
      // 由管理员明确采用服务端值，或确认保留自己的输入后再推进基线。
      setPendingSharedVersion(true);
      return;
    }

    sharedBaselineRef.current = transition.baseline;
    setPendingSharedVersion(false);
    setUsername(status.sharedUsername ?? "");
  }, [open, status, appId]);

  const adoptLatestSharedUsername = () => {
    if (!status || status.appId !== appId) return;
    setUsername(status.sharedUsername ?? "");
    usernameDirtyRef.current = false;
    sharedBaselineRef.current = sharedBaselineFromStatus(status);
    setPendingSharedVersion(false);
  };

  const keepDraftAndAcceptBaseline = () => {
    sharedBaselineRef.current = sharedBaselineFromStatus(status);
    setPendingSharedVersion(false);
  };

  const reload = async () => {
    await query.refetch();
    onChanged?.();
  };

  const requireCurrentStatus = (): boolean => {
    if (query.isPending || query.isFetching) {
      setError("正在重新读取最新访问配置，请完成后再保存；本次未写入。");
      return false;
    }
    if (query.isError || !status || status.appId !== appId) {
      setError("尚未取得当前应用的最新访问配置，请先重试读取；本次未写入。");
      return false;
    }
    return true;
  };

  const saveConfig = async () => {
    if (!appId || !requireCurrentStatus()) return;
    let normalized: string | null = configJson.trim() || null;
    if (normalized) {
      try {
        const parsed: unknown = JSON.parse(normalized);
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
          throw new Error("适配器参数必须是 JSON 对象");
        }
        normalized = JSON.stringify(parsed);
      } catch (cause) {
        setError(cause instanceof Error ? cause.message : "适配器参数不是合法 JSON");
        return;
      }
    }
    setSavingConfig(true);
    setError(null);
    try {
      await appAccessApi.saveConfig(appId, {
        adapter,
        openMode,
        personalEnabled,
        sharedEnabled,
        allowSharedFallback: fallback,
        configJson: normalized,
      });
      toast.success("访问策略已保存", app?.name);
      await reload();
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setSavingConfig(false);
    }
  };

  const requireSharedBaseline = () => {
    if (pendingSharedVersion) {
      setError("共享凭证已在其他窗口更新。请先采用最新用户名，或明确保留当前输入并使用最新基线；本次未写入。");
      return null;
    }
    if (sharedBaselineRef.current) return sharedBaselineRef.current;
    setError("当前 adm 版本未返回写入基线，请刷新页面并确认所有后端副本已升级后再操作；本次未写入。");
    return null;
  };

  const saveShared = async () => {
    if (!appId || !requireCurrentStatus()) return;
    const baseline = requireSharedBaseline();
    if (!baseline) return;
    if (!status?.sharedConfigured && !secret) {
      setError("首次保存共享凭证时必须输入密码或 token");
      return;
    }
    if (!auditPassword.trim()) {
      setError("保存或替换共享凭证前请输入审核口令");
      return;
    }
    setSavingShared(true);
    setError(null);
    try {
      await appAccessApi.saveShared(appId, {
        username: username.trim() || null,
        secret: secret || undefined,
        expectedCredentialId: baseline.id,
        expectedCredentialVersion: baseline.version,
        auditPswd: sm3(auditPassword.trim()),
      });
      setSecret("");
      setAuditPassword("");
      usernameDirtyRef.current = false;
      toast.success("共享凭证已保存", "秘密不会回显；留空再次保存表示保留原凭证");
      await reload();
    } catch (cause) {
      if (isCredentialConflict(cause)) await query.refetch();
      setError(errorText(cause));
    } finally {
      setSavingShared(false);
    }
  };

  const clearShared = async () => {
    if (!appId || !requireCurrentStatus()) return;
    const baseline = requireSharedBaseline();
    if (!baseline) return;
    if (!auditPassword.trim()) {
      setError("清除共享凭证前请输入审核口令");
      return;
    }
    setClearing(true);
    setError(null);
    try {
      await appAccessApi.saveShared(appId, {
        username: null,
        expectedCredentialId: baseline.id,
        expectedCredentialVersion: baseline.version,
        clearSecret: true,
        auditPswd: sm3(auditPassword.trim()),
      });
      setUsername("");
      setSecret("");
      setAuditPassword("");
      usernameDirtyRef.current = false;
      toast.success("共享凭证已清除", "上游密文已覆盖，网关将不再选用该凭证");
      await reload();
    } catch (cause) {
      if (isCredentialConflict(cause)) await query.refetch();
      setError(errorText(cause));
    } finally {
      setClearing(false);
    }
  };

  const adapterHint = ADAPTERS.find((item) => item.value === adapter)?.hint;
  const busy = savingConfig || savingShared || clearing;

  return (
    <Drawer
      open={open}
      onClose={onClose}
      title="访问认证"
      description={app ? `${app.name} · ${app.code}` : undefined}
      width="w-full max-w-[600px]"
      dismissable={!busy}
      footer={
        <>
          <Button variant="ghost" onClick={onClose} disabled={busy}>
            关闭
          </Button>
          {canConfig && (
            <Button variant="primary" loading={savingConfig} onClick={() => void saveConfig()}>
              保存策略
            </Button>
          )}
        </>
      }
    >
      {query.isLoading ? (
        <div className="space-y-3">
          {error && (
            <p role="alert" className="rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">
              {error}
            </p>
          )}
          <Spinner label="读取访问认证配置…" />
        </div>
      ) : query.isError ? (
        <div className="space-y-3">
          {error && (
            <p role="alert" className="rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">
              {error}
            </p>
          )}
          <p role="alert" className="rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">
            {errorText(query.error)}
          </p>
          <Button onClick={() => void query.refetch()}>重试</Button>
        </div>
      ) : (
        <div className="space-y-5">
          {error && (
            <p role="alert" className="rounded-lg bg-danger/10 px-3 py-2 text-[12px] text-danger">
              {error}
            </p>
          )}

          <section className="space-y-3">
            <div className="flex items-center gap-2 text-[13px] font-semibold text-ink">
              <ShieldCheck size={15} /> 登录策略
            </div>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <Field label="认证适配器" htmlFor="app-access-adapter" required hint={adapterHint}>
                <Select
                  id="app-access-adapter"
                  value={adapter}
                  disabled={!canConfig || savingConfig}
                  onChange={(event) => setAdapter(event.target.value)}
                >
                  {ADAPTERS.map((item) => (
                    <option key={item.value} value={item.value}>
                      {item.label}
                    </option>
                  ))}
                </Select>
              </Field>
              <Field label="桌面打开方式" htmlFor="app-access-open-mode">
                <Select
                  id="app-access-open-mode"
                  value={openMode}
                  disabled={!canConfig || savingConfig}
                  onChange={(event) => setOpenMode(event.target.value)}
                >
                  {OPEN_MODES.map((item) => (
                    <option key={item.value} value={item.value}>
                      {item.label}
                    </option>
                  ))}
                </Select>
              </Field>
            </div>
            <div className="space-y-2 rounded-lg border border-line bg-sunken/40 px-3 py-2.5">
              <Checkbox
                checked={personalEnabled}
                disabled={!canConfig || savingConfig || adapter === "none"}
                onChange={setPersonalEnabled}
                label="允许用户配置个人凭证（个人优先）"
              />
              <Checkbox
                checked={sharedEnabled}
                disabled={!canConfig || savingConfig || adapter === "none"}
                onChange={setSharedEnabled}
                label="允许使用管理员配置的共享凭证"
              />
              <Checkbox
                checked={fallback}
                disabled={!canConfig || savingConfig || !personalEnabled || !sharedEnabled}
                onChange={setFallback}
                label="个人凭证失效时允许回退共享凭证"
              />
              <p className="text-[11.5px] leading-relaxed text-muted">
                未配置个人凭证时，是否可用共享凭证由上面的共享开关决定；此回退项只影响“已有个人凭证但上游失效”的情况。
              </p>
            </div>
            <Field
              label="适配器参数（JSON，可选）"
              htmlFor="app-access-config"
              hint={'只允许非敏感参数。static-header 用 {"headerName":"X-Token"}；Adminer 用 {"driver":"pgsql","server":"db","db":"verifydb"}；上游自身有子路径时加 "basePath":"/dbx"（不是网关对外前缀）。禁止填写 password、secret、token、cookie、authorization。'}
            >
              <Textarea
                id="app-access-config"
                className="min-h-[88px] font-mono text-[12px]"
                value={configJson}
                disabled={!canConfig || savingConfig}
                placeholder='{"headerName":"X-Custom-Token"}'
                onChange={(event) => setConfigJson(event.target.value)}
              />
            </Field>
          </section>

          <section className="space-y-3 border-t border-line pt-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2 text-[13px] font-semibold text-ink">
                <KeyRound size={15} /> 共享凭证
              </div>
              <div className="flex items-center gap-2">
                {statusBadge(status?.sharedLastTestStatus)}
                {status?.sharedConfigured ? (
                  <Badge tone="success">已配置</Badge>
                ) : (
                  <Badge tone="neutral">未配置</Badge>
                )}
              </div>
            </div>
            <p className="text-[11.5px] leading-relaxed text-muted">
              所有可见该应用的用户都可按上述策略使用共享身份。用户名可回显，密码/token
              加密保存且永不回显；输入新值会替换旧凭证。
            </p>
            {status?.sharedLastTestMessage && (
              <p className="text-[11.5px] text-muted">{status.sharedLastTestMessage}</p>
            )}
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <Field label="用户名（可选）" htmlFor="app-access-shared-username">
                <Input
                  id="app-access-shared-username"
                  value={username}
                  autoComplete="off"
                  disabled={!canShared || savingShared || clearing}
                  placeholder={adapter === "basic" ? "上游登录账号" : "如需要用户名，否则留空"}
                  onChange={(event) => {
                    usernameDirtyRef.current = true;
                    setUsername(event.target.value);
                  }}
                />
              </Field>
              <Field
                label="密码 / Token"
                htmlFor="app-access-shared-secret"
                hint={status?.sharedConfigured ? "留空保存表示保留原秘密；输入新值则替换。" : "保存后不再显示。"}
              >
                <Input
                  id="app-access-shared-secret"
                  type="password"
                  value={secret}
                  autoComplete="new-password"
                  disabled={!canShared || savingShared || clearing}
                  placeholder={status?.sharedConfigured ? "••••••••（留空保留）" : "输入密码或 token"}
                  onChange={(event) => setSecret(event.target.value)}
                />
              </Field>
            </div>
            {pendingSharedVersion && (
              <div className="space-y-2 rounded-lg border border-warning/40 bg-warning/[0.06] px-3 py-2.5">
                <p className="text-[12px] text-warning" role="alert">
                  共享凭证已在其他窗口更新。当前用户名输入尚未提交，请选择如何继续；选择前不会使用新基线写入。
                </p>
                <div className="flex flex-wrap gap-2">
                  <Button size="sm" variant="secondary" onClick={adoptLatestSharedUsername}>
                    采用最新用户名
                  </Button>
                  <Button size="sm" variant="ghost" onClick={keepDraftAndAcceptBaseline}>
                    保留我的输入并使用最新基线
                  </Button>
                </div>
              </div>
            )}
            {canShared && (
              <div className="space-y-3 rounded-lg border border-line bg-sunken/30 px-3 py-3">
                <p className="text-[11.5px] leading-relaxed text-muted">
                  新增、替换或仅修改共享用户名均需再次输入审核口令；口令只用于本次校验，不会随凭证保存。
                </p>
                <AuditPasswordField
                  id="app-access-audit-password"
                  value={auditPassword}
                  disabled={clearing || savingShared}
                  onChange={setAuditPassword}
                />
                <div className="flex justify-end">
                  <Button
                    variant="primary"
                    loading={savingShared}
                    disabled={clearing || !auditPassword.trim()}
                    onClick={() => void saveShared()}
                  >
                    保存共享凭证
                  </Button>
                </div>
              </div>
            )}
          </section>

          {canShared && status?.sharedConfigured && (
            <section className="space-y-3 rounded-lg border border-danger/30 bg-danger/[0.04] px-3 py-3">
              <div className="flex items-center gap-2 text-[12.5px] font-semibold text-danger">
                <Trash2 size={14} /> 清除共享凭证
              </div>
              <p className="text-[11.5px] leading-relaxed text-muted">
                清除后立即禁用共享来源并覆盖已存密文；正在使用的网关缓存最长 60
                秒后失效。此操作需要审核口令。
              </p>
              <div className="flex justify-end">
                <Button
                  variant="danger"
                  loading={clearing}
                  disabled={!auditPassword.trim() || savingShared}
                  onClick={() => void clearShared()}
                >
                  清除共享凭证
                </Button>
              </div>
            </section>
          )}

          <section className="border-t border-line pt-3 text-[11.5px] text-muted">
            <div className="flex flex-wrap gap-x-5 gap-y-1">
              <span>个人凭证：{status?.personalConfigured ? `已配置（${status.personalUsername || "未填用户名"}）` : "当前管理员未配置"}</span>
              <span>策略版本：{status?.credentialVersion ?? "0"}</span>
            </div>
            <p className="mt-1">个人凭证由用户本人在桌面个人设置中维护，管理员不能查看或代填。</p>
          </section>
        </div>
      )}
    </Drawer>
  );
}
