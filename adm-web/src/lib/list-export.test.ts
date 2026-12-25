import { afterEach, describe, expect, it, vi } from "vitest";
import { createElement } from "react";
import { listMetaForRows, listQuerySignature, rememberListResponse } from "./list-meta";
import { buildExportMatrix, exportCellText, exportMatrixViaAdm, exportRawText, isAllowedExportContentType } from "./list-export";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("list-meta", () => {
  it("把列表请求 URL 贴到响应行上，展开行对象后仍可反查", () => {
    const page = { total: 12, pageNum: 1, list: [{ id: "1", name: "甲" }, { id: "2", name: "乙" }] };
    rememberListResponse(page, "/alarm/alarm/event-source/search/page?_page=2&_size=10&name-op=ct&name=x");
    const copied = page.list.map((row) => ({ ...row }));
    expect(listMetaForRows(copied)?.url).toContain("_page=2");
    // 元信息是不可序列化的 Symbol：提交接口时不会带出
    expect(JSON.stringify(copied[0])).toBe('{"id":"1","name":"甲"}');
  });

  it("空列表或非分页响应不产生导出元信息", () => {
    rememberListResponse({ total: 0, list: [] }, "/x/search/page");
    expect(listMetaForRows([])).toBeUndefined();
    rememberListResponse([{ id: "1" }], "/x/list");
    expect(listMetaForRows([{ id: "1" }])).toBeUndefined();
  });

  it("筛选口径指纹剔除分页与排序参数：翻页、改每页条数、改排序都不变", () => {
    const page1 = listQuerySignature({ url: "/x/search/page?_page=1&_size=20&_orderBy=id:desc&name-op=ct&name=a", total: 40 });
    const page2 = listQuerySignature({ url: "/x/search/page?_page=2&_size=20&_orderBy=id:desc&name-op=ct&name=a", total: 40 });
    const resized = listQuerySignature({ url: "/x/search/page?_page=1&_size=50&_orderBy=name:asc&name-op=ct&name=a", total: 40 });
    const reordered = listQuerySignature({ url: "/x/search/page?name=a&name-op=ct&_size=10&_page=3", total: 40 });
    expect(page2).toBe(page1);
    expect(resized).toBe(page1);
    expect(reordered).toBe(page1);
  });

  it("筛选条件 / 路径变化会改变指纹，空元信息返回空串", () => {
    const base = listQuerySignature({ url: "/x/search/page?_page=1&_size=20&name=a", total: 40 });
    const otherKeyword = listQuerySignature({ url: "/x/search/page?_page=1&_size=20&name=b", total: 10 });
    const otherPath = listQuerySignature({ url: "/y/search/page?_page=1&_size=20&name=a", total: 40 });
    expect(otherKeyword).not.toBe(base);
    expect(otherPath).not.toBe(base);
    expect(listQuerySignature(undefined)).toBe("");
  });
});

describe("list-export 单元格", () => {
  it("优先提取 React 渲染文本，识别状态标签的 label", () => {
    expect(exportCellText(createElement("span", null, ["启用", " ", createElement("b", null, "A")]))).toBe("启用 A");
    expect(exportCellText({ label: "运行中" })).toBe("运行中");
    expect(exportCellText({ label: "运行中" }).length).toBe(3);
  });

  it("原始字段兜底处理空值/布尔/数组", () => {
    expect(exportRawText(null)).toBe("");
    expect(exportRawText(true)).toBe("是");
    expect(exportRawText(["a", 2])).toBe("a、2");
  });

  it("按列顺序构造行矩阵", () => {
    const columns = [
      { key: "name", label: "名称", read: (row: { name: string }) => row.name },
      { key: "id", label: "编号", read: (row: { id: string }) => row.id },
    ];
    expect(buildExportMatrix(columns, [{ id: "1", name: "甲" }])).toEqual([["甲", "1"]]);
  });
});

describe("list-export 响应校验", () => {
  it("只接受表格/二进制响应类型", () => {
    expect(isAllowedExportContentType("text/csv; charset=utf-8")).toBe(true);
    expect(isAllowedExportContentType("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")).toBe(true);
    expect(isAllowedExportContentType("text/html")).toBe(false);
    expect(isAllowedExportContentType("application/json")).toBe(false);
  });

  it("渲染代理返回 HTML 时提示失败而不是保存坏文件", async () => {
    vi.stubGlobal("fetch", vi.fn(async () => new Response("<html>gateway</html>", {
      status: 200,
      headers: { "Content-Type": "text/html" },
    })));
    await expect(exportMatrixViaAdm("列表", [{ key: "name", label: "名称", read: (row: { name: string }) => row.name }], [{ name: "甲" }], "csv"))
      .rejects.toThrow("服务返回了非文件内容");
    vi.unstubAllGlobals();
  });
});
