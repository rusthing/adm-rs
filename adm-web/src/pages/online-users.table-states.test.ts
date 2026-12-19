import { describe, expect, it } from "vitest";
import onlineUsersPage from "./OnlineUsersPage.tsx?raw";

describe("在线会话主表三态", () => {
  it("加载、错误、空数据只占用 tbody 状态行，表头常驻", () => {
    expect(onlineUsersPage).toContain("query.isLoading || query.isError || rows.length === 0");
    expect(onlineUsersPage).toContain('<td colSpan={7}');
    expect(onlineUsersPage).toContain('title="在线会话加载失败"');
    expect(onlineUsersPage).toContain("当前没有在线会话");
    expect(onlineUsersPage.indexOf("<thead")).toBeLessThan(onlineUsersPage.indexOf("query.isLoading || query.isError"));
  });
});
