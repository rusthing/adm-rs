import { describe, expect, it } from "vitest";
import { validateExceptionMetadata } from "./page-perm-exceptions.mjs";

const exceptions = { overview: "聚合页无单一 URN", playground: "调试页例外" };
const complete = {
  apps: {
    demo: {
      overview: { owner: "frontend+backend", review: "稳定 GET URN 后改为 PAGE_PERMS" },
      playground: { owner: "frontend", review: "调试权限明确后复核" },
    },
  },
};

describe("页面权限例外 owner/review 台账", () => {
  it("完整 owner/review 台账通过", () => {
    expect(validateExceptionMetadata("demo", exceptions, complete)).toEqual([]);
  });

  it("缺整条台账、缺 owner、空 review 均失败", () => {
    const missing = validateExceptionMetadata("demo", { overview: exceptions.overview }, { apps: { demo: {} } });
    expect(missing.length).toBe(1);
    expect(missing[0]).toMatch(/缺少 owner\/review/);

    const noOwner = structuredClone(complete);
    delete noOwner.apps.demo.overview.owner;
    expect(validateExceptionMetadata("demo", exceptions, noOwner).join("\n")).toMatch(/overview.*owner/);

    const blankReview = structuredClone(complete);
    blankReview.apps.demo.playground.review = "   ";
    expect(validateExceptionMetadata("demo", exceptions, blankReview).join("\n")).toMatch(/playground.*review/);
  });

  it("过期台账条目失败，避免例外移除后无人清理", () => {
    const problems = validateExceptionMetadata("demo", { playground: exceptions.playground }, complete);
    expect(problems.some(item => item.includes("overview") && item.includes("过期"))).toBe(true);
  });
});
