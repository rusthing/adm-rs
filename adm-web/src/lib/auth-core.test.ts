import { beforeEach, describe, expect, it, vi } from "vitest";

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
