import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

/**
 * 窄容器（规范 §1「表头吸顶」）：`spec-table.css` 里的 `data-compact-pins` 只许放弃
 * **横向钉列**（left / right 归零，列回到普通横向滚动），一旦写成 `position: static`，
 * 窄容器里的表（总览页半屏小表、抽屉摘要表）表头立刻不吸顶。
 *
 * 放在 adm 自己的测试里而不是 kit 分发的 `table-states.test.ts`：那份文件要在 13 端
 * 各自 `tsc` 里过一遍，而只有 adm 装了 `@types/node`，读文件系统会在别的端报 TS2307。
 */
describe("窄容器固定列样式", () => {
  const css = readFileSync(new URL("./spec-table.css", import.meta.url), "utf8");

  it("放弃钉列但不放弃吸顶", () => {
    expect(css).toContain(".spec-scroll[data-compact-pins] .spec-table .spec-sticky-left");
    expect(css).toContain("left: auto !important");
    expect(css).toContain("right: auto !important");
    expect(css).not.toMatch(/compact-pins\][^{]*\{[^}]*position: static/);
  });

  it("宽度只够一组时按侧让位：右固定组单独失效、行身份列仍钉", () => {
    expect(css).toContain(".spec-scroll[data-compact-right] .spec-table .spec-sticky-right");
    expect(css).toMatch(/data-compact-right\]\s*\.spec-table\s*\.spec-sticky-right\s*\{[^}]*right:\s*auto\s*!important/);
    expect(css).not.toMatch(/data-compact-right\][^{]*spec-sticky-left/);
    expect(css).toMatch(/data-compact-left\]\s*\.spec-table\s*\.spec-sticky-left\s*\{[^}]*left:\s*auto\s*!important/);
    expect(css).not.toMatch(/data-compact-right\][^{]*\{[^}]*position: static/);
  });

  it("多选格去左右内边距并居中，固定列分隔线画在内侧不被相邻列盖住", () => {
    expect(css).toMatch(/\.spec-select-cell\s*\{[^}]*padding-left:\s*0[^}]*padding-right:\s*0/);
    expect(css).toMatch(/\.spec-select-cell\s*\{[^}]*text-align:\s*center/);
    expect(css).toMatch(/\.spec-sticky-left,\s*\.spec-sticky-right\s*\{[^}]*inset -1px 0 0/);
  });
});
