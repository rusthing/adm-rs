import { afterEach, describe, expect, it, vi } from "vitest";
import { SESSION_EXPIRED_EVENT } from "@/lib/auth-core";
import { downloadFile, isAllowedDownloadContentType, request } from "@/lib/http";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("HTTP 401 会话清理", () => {
  it("非 JSON 401 也先广播会话失效，再返回状态错误", async () => {
    const host = new EventTarget();
    const removeItem = vi.fn();
    vi.stubGlobal("window", host);
    vi.stubGlobal("localStorage", { removeItem });
    const onExpired = vi.fn();
    host.addEventListener(SESSION_EXPIRED_EVENT, onExpired);
    try {
      vi.stubGlobal("fetch", vi.fn(async () => new Response("<html>login required</html>", {
        status: 401,
        headers: { "Content-Type": "text/html" },
      })));
      await expect(request("/adm/auth/me")).rejects.toMatchObject({ status: 401 });
      expect(onExpired).toHaveBeenCalledTimes(1);
    } finally {
      host.removeEventListener(SESSION_EXPIRED_EVENT, onExpired);
    }
  });
});

describe("downloadFile Content-Type 校验", () => {
  it("只接受二进制/表格响应类型", () => {
    expect(isAllowedDownloadContentType("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")).toBe(true);
    expect(isAllowedDownloadContentType("text/csv; charset=utf-8")).toBe(true);
    expect(isAllowedDownloadContentType("application/octet-stream")).toBe(true);
    expect(isAllowedDownloadContentType("text/html; charset=utf-8")).toBe(false);
    expect(isAllowedDownloadContentType("application/json")).toBe(false);
    expect(isAllowedDownloadContentType("")).toBe(false);
  });

  it("HTTP 200 但返回 HTML 时拒绝保存为附件", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("<!doctype html><html></html>", {
      status: 200,
      headers: { "Content-Type": "text/html; charset=utf-8" },
    })));
    await expect(downloadFile("/adm/login-log/export", { body: { format: "csv" } }))
      .rejects.toMatchObject({ message: "服务返回了非文件内容，导出已取消" });
  });

  it("合法 xlsx 响应正常返回 Blob 与文件名", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("xlsx-bytes", {
      status: 200,
      headers: {
        "Content-Type": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "Content-Disposition": "attachment; filename=\"login-log.xlsx\"",
      },
    })));
    const file = await downloadFile("/adm/login-log/export", { body: { format: "xlsx" } });
    expect(file.filename).toBe("login-log.xlsx");
    expect(await file.blob.text()).toBe("xlsx-bytes");
  });
});
