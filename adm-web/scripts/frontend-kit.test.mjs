import { afterEach, describe, expect, it } from "vitest";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const cli = resolve(here, "frontend-kit.mjs");
const fixtures = [];

function run(args, cwd = here) {
  const result = spawnSync(process.execPath, [cli, ...args], { cwd, encoding: "utf8" });
  return { code: result.status, output: `${result.stdout ?? ""}${result.stderr ?? ""}` };
}

function makeTarget() {
  const target = mkdtempSync(resolve(tmpdir(), "frontend-kit-"));
  fixtures.push(target);
  mkdirSync(resolve(target, "src/auth"), { recursive: true });
  writeFileSync(resolve(target, "src/auth/perm.ts"), "// 已人工合并的 dtw/ieh 权限匹配实现\nexport const reviewed = true;\n");
  writeFileSync(resolve(target, "frontend-kit.json"), `${JSON.stringify({
    profile: "contracts",
    localOverrides: [{
      file: "src/auth/perm.ts",
      owner: "kit-test",
      reason: "验证人工合并批准",
      review: "母版 perm 变化时",
    }],
  }, null, 2)}\n`);
  return target;
}

afterEach(() => {
  for (const path of fixtures.splice(0)) rmSync(path, { recursive: true, force: true });
});

// 该组会多次启动真实 CLI 并复制完整 kit；慢机/并发构建时默认 5s 容易误报超时。
describe("frontend-kit localOverrides", () => {
  it("首次同步不隐式批准；普通 sync 不刷新批准哈希；approve 后才通过", () => {
    const target = makeTarget();
    const file = resolve(target, "src/auth/perm.ts");
    const lockPath = resolve(target, "frontend-kit.lock.json");

    const firstSync = run(["sync", "--to", target]);
    expect(firstSync.code, firstSync.output).toBe(1);
    expect(firstSync.output).toContain("尚未批准");
    let lock = JSON.parse(readFileSync(lockPath, "utf8"));
    expect(lock.files["src/auth/perm.ts"]).toBeUndefined();

    const unapproved = run(["check", "--to", target]);
    expect(unapproved.code).toBe(1);
    expect(unapproved.output).toContain("尚未批准");

    const approved = run(["approve", "--to", target]);
    expect(approved.code, approved.output).toBe(0);
    lock = JSON.parse(readFileSync(lockPath, "utf8"));
    const approvedHash = lock.files["src/auth/perm.ts"];
    expect(approvedHash).toBeTruthy();
    expect(lock.localOverrides["src/auth/perm.ts"].source).toBeTruthy();
    expect(lock.localOverrides["src/auth/perm.ts"].target).toBe(approvedHash);
    expect(run(["check", "--to", target]).code).toBe(0);

    const original = readFileSync(file, "utf8");
    writeFileSync(file, `${original}\n// local drift\n`);
    const syncDrift = run(["sync", "--to", target]);
    expect(syncDrift.code).toBe(1);
    lock = JSON.parse(readFileSync(lockPath, "utf8"));
    expect(lock.files["src/auth/perm.ts"]).toBe(approvedHash);

    const drift = run(["check", "--to", target]);
    expect(drift.code).toBe(1);
    expect(drift.output).toContain("相对已批准版本有本地改动");

    // 独立仓脚本只信自己的 lock；本地漂移同样必须失败。
    const standalone = spawnSync(process.execPath, [resolve(target, "scripts/frontend-kit.mjs"), "check"], {
      cwd: target,
      encoding: "utf8",
    });
    expect(standalone.status).toBe(1);
    expect(standalone.stderr + standalone.stdout).toContain("相对已批准版本有本地改动");

    expect(run(["approve", "--to", target]).code).toBe(0);
    expect(run(["check", "--to", target]).code).toBe(0);

    // 即使普通文件的旧哈希仍在 files 中，缺少独立 target 批准记录也不能放行。
    delete lock.localOverrides["src/auth/perm.ts"].target;
    writeFileSync(lockPath, `${JSON.stringify(lock, null, 2)}\n`);
    const missingTargetApproval = run(["check", "--to", target]);
    expect(missingTargetApproval.code).toBe(1);
    expect(missingTargetApproval.output).toContain("尚未批准");
    expect(existsSync(file)).toBe(true);
  }, 30_000);

  it("packageManager 缺失或与 kit 基线不一致时报告漂移，独立仓脚本同样生效", () => {
    const target = makeTarget();
    const manifestPath = resolve(target, "frontend-kit.json");
    const packagePath = resolve(target, "package.json");
    const manifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    manifest.profile = "full";
    writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`);
    writeFileSync(packagePath, `${JSON.stringify({ packageManager: "npm@11.0.0" }, null, 2)}\n`);

    const wrongVersion = run(["check", "--to", target]);
    expect(wrongVersion.code).toBe(1);
    expect(wrongVersion.output).toContain("packageManager=npm@11.0.0");
    expect(wrongVersion.output).toContain("pnpm@12.14.0");

    // 同步器会把 packageManager 基线和独立仓脚本一起写入目标；之后直接运行目标脚本，
    // 验证检查使用的是目标自己的 manifest，而不是只在 adm 母版测试里有效。
    expect(run(["sync", "--to", target]).code, "sync 用于准备独立仓脚本与锁").toBe(1);
    const standaloneCli = resolve(target, "scripts/frontend-kit.mjs");
    expect(existsSync(standaloneCli)).toBe(true);
    const standaloneWrong = spawnSync(process.execPath, [standaloneCli, "check"], {
      cwd: target,
      encoding: "utf8",
    });
    expect(standaloneWrong.status).toBe(1);
    expect(standaloneWrong.stdout + standaloneWrong.stderr).toContain("packageManager=npm@11.0.0");

    const pkg = JSON.parse(readFileSync(packagePath, "utf8"));
    delete pkg.packageManager;
    writeFileSync(packagePath, `${JSON.stringify(pkg, null, 2)}\n`);
    const missingPackageManager = spawnSync(process.execPath, [standaloneCli, "check"], {
      cwd: target,
      encoding: "utf8",
    });
    expect(missingPackageManager.status).toBe(1);
    expect(missingPackageManager.stdout + missingPackageManager.stderr).toContain("packageManager=缺失");

    const targetManifest = JSON.parse(readFileSync(manifestPath, "utf8"));
    delete targetManifest.packageManager;
    writeFileSync(manifestPath, `${JSON.stringify(targetManifest, null, 2)}\n`);
    const missingBaseline = spawnSync(process.execPath, [standaloneCli, "check"], {
      cwd: target,
      encoding: "utf8",
    });
    expect(missingBaseline.status).toBe(1);
    expect(missingBaseline.stdout + missingBaseline.stderr).toContain("frontend-kit.json 缺少 packageManager 基线");
  }, 30_000);

  it("同步器自身也纳入锁文件，独立仓旧版或被篡改时 check 失败", () => {
    const target = makeTarget();
    const firstSync = run(["sync", "--to", target]);
    expect(firstSync.code, firstSync.output).toBe(1);
    // 唯一业务覆盖尚未批准，但脚本与其他普通文件应已写入。
    const script = resolve(target, "scripts/frontend-kit.mjs");
    expect(existsSync(script)).toBe(true);
    let lock = JSON.parse(readFileSync(resolve(target, "frontend-kit.lock.json"), "utf8"));
    expect(lock.files["scripts/frontend-kit.mjs"]).toBeTruthy();

    const original = readFileSync(script, "utf8");
    writeFileSync(script, `${original}\n// tampered runner\n`);
    const drift = spawnSync(process.execPath, [script, "check"], { cwd: target, encoding: "utf8" });
    expect(drift.status).toBe(1);
    expect(drift.stdout + drift.stderr).toContain("漂移 scripts/frontend-kit.mjs");
  }, 30_000);
});
