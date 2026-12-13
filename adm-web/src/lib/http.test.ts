import { afterEach, describe, expect, it, vi } from "vitest";
import { SESSION_EXPIRED_EVENT } from "@/lib/auth-core";
import { request } from "@/lib/http";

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
