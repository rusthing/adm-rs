/**
 * 页面权限例外的责任人与复核条件。
 *
 * 注册表中的 exception 文本只解释“为什么没有单一 GET URN”；本台账补齐
 * owner/review，不参与运行时鉴权，也不改变 PAGE_PERM_EXCEPTIONS 的存在性语义。
 * 新增例外时必须同时登记 owner 与可执行的 review/remove condition。
 */
export function validateExceptionMetadata(app, exceptions, ledger) {
  const problems = [];
  const entries = ledger?.apps?.[app] ?? {};
  for (const component of Object.keys(exceptions)) {
    const meta = entries[component];
    if (!meta || typeof meta !== "object") {
      problems.push(`${component} 的权限例外缺少 owner/review 台账`);
      continue;
    }
    for (const field of ["owner", "review"]) {
      if (typeof meta[field] !== "string" || !meta[field].trim()) {
        problems.push(`${component} 的权限例外缺少有效 ${field}`);
      }
    }
  }
  for (const component of Object.keys(entries)) {
    if (!exceptions[component]) problems.push(`例外台账 ${component} 已不在注册表，请删除过期条目`);
  }
  return problems;
}
