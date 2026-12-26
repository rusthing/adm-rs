import { afterEach, describe, expect, it, vi } from "vitest";
import { crudApi } from "./crud-api";

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("crudApi.searchValues", () => {
  it("请求 {prefix}/search/values 并透传固定范围与下划线参数，解析 Ro.extra", async () => {
    const fetchMock = vi.fn(
      async () =>
        new Response(
          JSON.stringify({
            result: 1,
            code: "OK",
            msg: "查询成功",
            extra: {
              field: "person_id",
              values: [{ value: "1", count: 2 }],
              hasEmpty: false,
              truncated: true,
            },
          }),
          { status: 200, headers: { "Content-Type": "application/json" } },
        ),
    );
    vi.stubGlobal("fetch", fetchMock);
    const api = crudApi<{ id: string }>("/adm/user");
    const result = await api.searchValues({
      _field: "person_id",
      _value: "张",
      _limit: 20,
      _withCount: "1",
      org_id: "3",
    });
    expect(result).toEqual({
      field: "person_id",
      values: [{ value: "1", count: 2 }],
      hasEmpty: false,
      truncated: true,
    });
    const url = String((fetchMock.mock.calls[0] as unknown[])[0]);
    expect(url).toContain("/adm/user/search/values?");
    expect(url).toContain("_field=person_id");
    expect(url).toContain("_value=");
    expect(url).toContain("_limit=20");
    expect(url).toContain("_withCount=1");
    expect(url).toContain("org_id=3");
  });
});
