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

const { authHeaders, authUrl, SESSION_KEY, handleUnauthorized, loginErrorText } = await import("./auth-core");

function seedSession() {
  localStorage.setItem(
    SESSION_KEY,
    JSON.stringify({
      token: "",
      userId: "1024",
      name: "admin",
      expireMs: String(Date.now() + 60_000),
    }),
  );
}

describe("登录错误文案", () => {
  it("全局同时在线数限额拒绝登录时给出可读提示", () => {
    expect(loginErrorText({ code: "ADM00012", msg: "raw" })).toBe(
      "当前同时在线人数已达上限，请稍后再试",
    );
  });
});

describe("v1.2 Cookie 通道", () => {
  it("Web 端不拼 Authorization，也不带身份头", () => {
    seedSession();
    expect(authHeaders()).toEqual({});
    expect(Object.keys(authHeaders())).not.toContain("X-User-Id");
    handleUnauthorized();
  });

  it("authUrl 原样返回：Cookie 自动附带，不往 query 塞令牌", () => {
    const url = "/msg/ws?targetCategory=screen";
    expect(authUrl(url)).toBe(url);
    expect(authUrl("https://cdn.example.net/logo.png")).toBe(
      "https://cdn.example.net/logo.png",
    );
  });
});

// 保留 window 桩，验证 authUrl 在有 window 时同样原样返回。
const fakeWindow = {
  location: { href: "https://adm.example.com/adm-rs-web/" },
  addEventListener: () => {},
  removeEventListener: () => {},
  dispatchEvent: () => true,
};

describe("authUrl with window", () => {
  beforeEach(() => {
    vi.stubGlobal("window", fakeWindow);
    seedSession();
  });
  afterEach(() => vi.stubGlobal("window", undefined));

  it("同源与 ws 地址都不被改写", () => {
    expect(authUrl("/msg/ws?targetCategory=screen")).toBe("/msg/ws?targetCategory=screen");
    expect(authUrl("ws://adm.example.com/msg/ws")).toBe("ws://adm.example.com/msg/ws");
  });
});
