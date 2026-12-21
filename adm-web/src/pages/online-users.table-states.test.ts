import { describe, expect, it } from "vitest";
import onlineUsersPage from "./OnlineUsersPage.tsx?raw";

/**
 * 在线会话主表已收编到 SpecTable（规范：不得各页手写表格）。
 * 三态由 SpecTable 统一承担：loading 走加载块、空数据走空状态、错误在上方提示，
 * 表头列名行始终常驻。这里只钉住「页面必须把这三件事交给表格」这个契约。
 */
describe("在线会话主表", () => {
  it("列表走 SpecTable，条件栏与工具栏同一行，三态交给表格", () => {
    expect(onlineUsersPage).toContain("<SpecTable");
    expect(onlineUsersPage).toContain('pageKey="adm-online-users"');
    expect(onlineUsersPage).toContain('toolbarRow="panel"');
    expect(onlineUsersPage).toContain("loading={query.isLoading}");
    expect(onlineUsersPage).toContain("pagination={{ current: page, pageSize: PAGE_SIZE, total, onChange: setPage }}");
    expect(onlineUsersPage).toContain('title="在线会话加载失败"');
    // 手写表格已经删干净
    expect(onlineUsersPage).not.toContain("<table");
    expect(onlineUsersPage).not.toContain("<thead");
  });

  it("操作列由表格定宽与右固定，页面不写死宽度", () => {
    expect(onlineUsersPage).toContain('key: "__actions"');
    expect(onlineUsersPage).not.toContain("width: 92");
  });
});
