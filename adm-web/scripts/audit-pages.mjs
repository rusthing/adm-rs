#!/usr/bin/env node
/**
 * 全端菜单 cp → registry → page-components.json → 页面 URN 对账（只读）。
 *
 * 不 import TypeScript：与 export-page-components.mjs 一样只解析稳定的对象字面量，
 * 让 CI / 本地无需 tsx 即可运行。权限缺失和 URN 不存在默认只报告；--strict-perms
 * 时作为失败项，供 Task 15 全量收口后启用。
 */
import { existsSync, readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { validateExceptionMetadata } from "./page-perm-exceptions.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const master = resolve(here, "..");
const workspace = resolve(master, "../..");
const kit = JSON.parse(readFileSync(resolve(master, "frontend-kit.json"), "utf8"));
const exceptionLedger = JSON.parse(readFileSync(resolve(here, "page-perm-exceptions.json"), "utf8"));
const strictPerms = process.argv.includes("--strict-perms");
const jsonOutput = process.argv.includes("--format=json");
const only = process.argv.find((arg) => arg.startsWith("--app="))?.slice(6);
const report = [];

function readLines(path) {
  return readFileSync(path, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line));
}

function objectBody(source, name) {
  const start = source.indexOf(`export const ${name}`);
  if (start < 0) return "";
  const open = source.indexOf("{", start);
  const close = source.indexOf("\n};", open);
  return open >= 0 && close > open ? source.slice(open + 1, close) : "";
}

function objectKeys(source, name) {
  const keys = [];
  for (const line of objectBody(source, name).split("\n")) {
    const match = /^ {2}"?([A-Za-z0-9_-]+)"?\s*:/.exec(line);
    if (match) keys.push(match[1]);
  }
  return [...new Set(keys)];
}

function stringEntries(source, name) {
  const entries = {};
  for (const line of objectBody(source, name).split("\n")) {
    const match = /^ {2}"?([A-Za-z0-9_-]+)"?\s*:\s*["'`]([^"'`]+)["'`]/.exec(line);
    if (match) entries[match[1]] = match[2];
  }
  return entries;
}

/** 例外也允许多行模板字符串；审计只需要能否解释，不执行 registry 代码。 */
function exceptionEntries(source, name) {
  const entries = {};
  const body = objectBody(source, name);
  const re = /^ {2}"?([A-Za-z0-9_-]+)"?\s*:\s*["'`]([\s\S]*?)["'`]\s*,?\s*$/gm;
  for (const match of body.matchAll(re)) entries[match[1]] = match[2].replace(/\s+/g, " ").trim();
  return entries;
}

function seedAppCodes(repo) {
  const path = resolve(repo, "../data/app.jsonl");
  if (!existsSync(path)) return new Map();
  return new Map(readLines(path).map((app) => [app.c, app]));
}

const admGroupPath = resolve(master, "../data/group.jsonl");
const admGroups = existsSync(admGroupPath)
  ? new Set(readLines(admGroupPath).map((group) => group.t))
  : new Set();

let failed = 0;
for (const [app, config] of Object.entries(kit.apps)) {
  if (only && app !== only) continue;
  const repo = resolve(workspace, config.root);
  const dataDir = resolve(repo, "../data");
  const registryPath = resolve(repo, "src/pages/registry.ts");
  const menuPath = resolve(dataDir, "menu.jsonl");
  const manifestPath = resolve(dataDir, "page-components.json");
  const routePath = resolve(dataDir, "route.jsonl");
  const problems = [];
  const warnings = [];

  if (!existsSync(menuPath)) {
    console.log(`[${app}] BLOCKED 缺少 data/menu.jsonl`);
    failed++;
    continue;
  }
  if (!existsSync(registryPath)) {
    console.log(`[${app}] PENDING 缺少 src/pages/registry.ts`);
    failed++;
    continue;
  }

  const menus = readLines(menuPath);
  const cps = [...new Set(menus.filter((menu) => menu.cp).map((menu) => menu.cp))].sort();
  const registrySource = readFileSync(registryPath, "utf8");
  const components = objectKeys(registrySource, "PAGE_COMPONENTS");
  const perms = stringEntries(registrySource, "PAGE_PERMS");
  const exceptions = exceptionEntries(registrySource, "PAGE_PERM_EXCEPTIONS");
  const appCodes = seedAppCodes(repo);
  const appByCode = new Map(Object.entries(kit.apps).map(([code, value]) => [code, value]));
  const pageRows = new Map(components.map((component) => [component, {
    component,
    paths: new Set(),
    menuNames: new Set(),
    menuStates: new Set(),
    perm: perms[component] ?? null,
    exception: exceptions[component] ?? null,
  }]));
  for (const menu of menus.filter((item) => item.cp)) {
    const row = pageRows.get(menu.cp);
    if (!row) continue;
    if (menu.p) row.paths.add(menu.p);
    row.menuNames.add(menu.n);
    row.menuStates.add(menu.en === false || menu.v === false ? "hidden/disabled" : "visible");
  }

  let manifest = null;
  if (!existsSync(manifestPath)) problems.push("缺少 data/page-components.json");
  else {
    manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    if (manifest.app !== app) problems.push(`manifest.app=${manifest.app}，应为 ${app}`);
    const listed = new Set(manifest.components ?? []);
    for (const cp of cps) if (!listed.has(cp)) problems.push(`菜单 cp 未进 manifest：${cp}`);
    for (const cp of components) if (!listed.has(cp)) problems.push(`registry 未进 manifest：${cp}`);
    for (const cp of listed) if (!components.includes(cp)) problems.push(`manifest 不在 registry：${cp}`);
  }

  for (const cp of cps) if (!components.includes(cp)) problems.push(`菜单 cp 未在 registry：${cp}`);
  for (const component of components) {
    if (!perms[component] && !exceptions[component]) {
      const message = `缺少 PAGE_PERM/例外：${component}`;
      if (strictPerms) problems.push(message);
      else warnings.push(message);
    }
  }
  problems.push(...validateExceptionMetadata(app, exceptions, exceptionLedger));

  if (existsSync(routePath)) {
    const routes = readLines(routePath);
    const routeKeys = new Set(routes.map((route) => `${route.m}:${route.p}`));
    const localGroupPath = resolve(dataDir, "group.jsonl");
    const groups = new Set([
      ...admGroups,
      ...(existsSync(localGroupPath) ? readLines(localGroupPath).map((group) => group.t) : []),
    ]);
    const seenRoutes = new Set();
    for (const route of routes) {
      const key = `${route.m}:${route.p}`;
      if (!["GET", "POST", "PUT", "DELETE"].includes(route.m) || !route.p?.startsWith("/")) {
        problems.push(`非法路由方法/路径：${key}`);
      }
      if (seenRoutes.has(key)) problems.push(`route.jsonl 重复路由：${key}`);
      seenRoutes.add(key);
      if (!route.a) problems.push(`路由缺少 a=authz/authn/public：${key}`);
      if (route.a === "authz") {
        if (!route.g) problems.push(`authz 路由缺少权限分组：${key}`);
        else if (!groups.has(route.g)) problems.push(`路由 ${key} 的权限分组不存在：${route.g}`);
      }
    }
    for (const [component, urn] of Object.entries(perms)) {
      const match = /^(GET):(\/[^?]+)$/.exec(urn);
      if (!match) {
        problems.push(`${component} 的页面 URN 非 GET 精确路径：${urn}`);
      } else {
        // 权限模型允许把同一资源的 GET 根 URN 授给一组查询路由；但不能仅凭
        // `/jobx/job` 推断 `/jobx/job/page` 已登记。优先精确匹配，再兼容 GET 根。
        const exact = routeKeys.has(`${match[1]}:${match[2]}`);
        const resourceRoot = routeKeys.has(`${match[1]}:${match[2].replace(/\/(?:search\/)?(?:page|page-ex|list|list-ex)$/, "")}`);
        if (!exact && !resourceRoot) {
          const message = `${component} 的 URN 不在 route 清单：${urn}`;
          if (strictPerms) problems.push(message);
          else warnings.push(message);
        }
      }
    }
  } else {
    warnings.push("缺少 data/route.jsonl，未校验 URN");
  }

  // 种子使用 r=<source-app>/<source-tree-code> 声明引用；/me 投影成 refAppCode
  // 与 refAppHomeUrl。静态审计在 perm-sync 展开前先检查来源应用和承载地址。
  for (const menu of menus.filter((item) => item.r || item.refAppCode)) {
    const ref = typeof menu.r === "string" ? menu.r.split("/")[0] : menu.refAppCode;
    if (!ref) {
      problems.push(`引用菜单 ${menu.t} 缺少来源应用`);
      continue;
    }
    const source = appCodes.get(ref) ?? appByCode.get(ref);
    if (!source) problems.push(`引用菜单 ${menu.t} 的来源应用未登记：${ref}`);
    else if (!source.hu && !source.homeUrl) problems.push(`引用菜单 ${menu.t} 的来源应用缺少 homeUrl：${ref}`);
  }

  if (problems.length) failed++;
  const pages = [...pageRows.values()].map((row) => ({
    component: row.component,
    menuNames: [...row.menuNames],
    paths: [...row.paths],
    menuStates: [...row.menuStates],
    perm: row.perm,
    exception: row.exception,
    inManifest: Boolean(manifest?.components?.includes(row.component)),
  }));
  report.push({ app, status: problems.length ? "FAIL" : warnings.length ? "WARN" : "OK", problems, warnings, pages });
  if (!jsonOutput) {
    console.log(
      `[${app}] ${problems.length ? "FAIL" : warnings.length ? "WARN" : "OK"} ` +
        `菜单 cp=${cps.length} registry=${components.length} manifest=${manifest?.components?.length ?? 0} ` +
        `URN=${Object.keys(perms).length} 例外=${Object.keys(exceptions).length}`,
    );
    for (const item of problems) console.log(`  ✗ ${item}`);
    for (const item of warnings) console.log(`  ! ${item}`);
  }
}

if (jsonOutput) console.log(JSON.stringify({ generatedAt: new Date().toISOString(), apps: report }, null, 2));
if (failed) process.exitCode = 1;
