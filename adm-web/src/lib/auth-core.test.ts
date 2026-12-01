import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// auth-core 读 import.meta.env，测试里固定 required 模式。
vi.stubEnv("VITE_AUTH_MODE", "required");

// Vitest 默认 node 环境没有 localStorage：给一个最小实现。
const store = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (key: string) => store.get(key) ?? null,
  setItem: (key: string, value: string) => void store.set(key, value),
  removeItem: (key: string) => void store.delete(key),
});
beforeEach(() => store.clear());

const { authHeaders, SESSION_KEY, handleUnauthorized } = await import("./auth-core");

describe("authHeaders", () => {
  it("只带 Authorization，绝不带 X-User-Id", () => {
    localStorage.setItem(
      SESSION_KEY,
      JSON.stringify({
        token: "jwt-token",
        userId: "1024",
        name: "admin",
        loginName: "admin",
        expireMs: String(Date.now() + 60_000),
      }),
    );
    const headers = authHeaders();
    expect(headers).toEqual({ Authorization: "Bearer jwt-token" });
    expect(Object.keys(headers)).not.toContain("X-User-Id");
    expect(Object.keys(headers)).not.toContain("X-Session-Id");
    handleUnauthorized();
  });

  it("无会话时不带任何头", () => {
    localStorage.removeItem(SESSION_KEY);
    expect(authHeaders()).toEqual({});
  });
});

// authUrl 需要 window.location：给一个最小实现，用例结束再置回 undefined，
// 让其它用例仍走「无 window」分支（notifySessionExpired 会直接返回）。
const fakeWindow = {
  location: {
    href: "https://adm.example.com/adm-rs-web/",
    origin: "https://adm.example.com",
    host: "adm.example.com",
  },
  addEventListener: () => {},
  removeEventListener: () => {},
  dispatchEvent: () => true,
};

const { authUrl, TOKEN_QUERY_PARAM } = await import("./auth-core");

function seedSession() {
  localStorage.setItem(
    SESSION_KEY,
    JSON.stringify({
      token: "jwt-token",
      userId: "1024",
      name: "admin",
      expireMs: String(Date.now() + 60_000),
    }),
  );
}

describe("authUrl", () => {
  beforeEach(() => {
    vi.stubGlobal("window", fakeWindow);
    seedSession();
  });
  afterEach(() => {
    vi.stubGlobal("window", undefined);
  });

  it("同源相对路径拼上 access_token", () => {
    const out = new URL(authUrl("/msg/ws?targetCategory=screen"));
    expect(out.searchParams.get(TOKEN_QUERY_PARAM)).toBe("jwt-token");
    expect(out.searchParams.get("targetCategory")).toBe("screen");
  });

  it("ws:// 与页面 http 同源，也要拼", () => {
    const out = authUrl("ws://adm.example.com/msg/ws");
    expect(out).toContain(`${TOKEN_QUERY_PARAM}=jwt-token`);
  });

  it("跨源地址原样返回，令牌不外送", () => {
    const url = "https://cdn.example.net/logo.png";
    expect(authUrl(url)).toBe(url);
  });

  it("没有会话时原样返回", () => {
    localStorage.removeItem(SESSION_KEY);
    expect(authUrl("/msg/ws")).toBe("/msg/ws");
  });
});
