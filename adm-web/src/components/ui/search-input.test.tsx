import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { SearchInput, SEARCH_KEYWORD_HINT } from "./primitives";

/**
 * 关键字搜索框的多关键字提示：
 * - 单关键字（或空）不显示徽标；
 * - ≥2 个关键字时显示「N 个关键字」徽标并列出关键字清单（hover title），输入框另有语法提示；
 * - 展示层不改写提交值（value 原样受控）。
 */
describe("SearchInput 多关键字", () => {
  const render = (value: string) =>
    renderToStaticMarkup(<SearchInput value={value} onChange={() => {}} placeholder="搜索" />);

  it("空串与单关键字不显示关键字计数徽标", () => {
    expect(render("")).not.toContain("data-keyword-count");
    expect(render("张三")).not.toContain("data-keyword-count");
    // 引号包起来的多词短语仍然算一个关键字
    expect(render('"张 三"')).not.toContain("data-keyword-count");
  });

  it("多个关键字显示数量徽标与清单提示", () => {
    const html = render("张三 138");
    expect(html).toContain('data-keyword-count="2"');
    expect(html).toContain("2 个关键字");
    expect(html).toContain("多关键字（全部命中）：张三、138");
    // 输入框本身保留原始提交值，并带多关键字语法提示
    expect(html).toContain('value="张三 138"');
    expect(html).toContain(SEARCH_KEYWORD_HINT.replaceAll('"', "&quot;"));
  });

  it("重复关键字去重后按实际个数显示", () => {
    const html = render("Admin admin 138");
    expect(html).toContain('data-keyword-count="2"');
    expect(html).toContain("多关键字（全部命中）：Admin、138");
  });
});