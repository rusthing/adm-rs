# `_sqlx_migrations` 补记录与 adm 启动验证（2026-12-05）

> 范围：只补 `20261206090000` 的迁移记录并验证。未部署新版本，未改 `data/` 数据文件，未切换 enforce。

## 1. 补记录方式

使用 sqlx 0.9 原生 runner（`sqlx::migrate::Migrator`）写入，未手工拼 `INSERT`。

- 迁移目录：线上已应用的 20 条 + `20261206090000`，共 21 条。
- `20261205100000_rename-iec-app.sql` 未纳入本轮 runner，保持待执行。
- `20261204140000_drop-route-self-report-columns.sql` 线上已应用但仓库缺失，本轮从线上
  `/root/backup/20261204140000_drop-route-self-report-columns.sql` 取回原文件，SHA-384
  `63aa6f14…a2569` 与 `_sqlx_migrations` 记录一致后纳入 runner。
- runner 输出：

```text
embedded migrations: 21
20261204140000 drop-route-self-report-columns 63aa6f14…a2569
20261206090000 restructure-perm-group-three-levels 558b3cc2…b069
before: 20261206090000 present=None
after: 20261206090000 description=restructure-perm-group-three-levels success=true checksum=558b3cc2…b069
failed migrations: 0
```

## 2. `_sqlx_migrations` 前后对比

| 项 | 写入前 | 写入后 |
|---|---|---|
| 记录数 | 20 | 21 |
| 内容 md5 | `fc36918e1c40544b0504c5d0ad639c3b` | `83e716211384143768e7949f33ad0c81` |
| `20261206090000` | 不存在 | 存在 |

新增行：

```text
version         20261206090000
description     restructure-perm-group-three-levels
success         true
checksum        558b3cc2ca3549673ef283455e22617cdcb484fd38c76df578cab372785e236baf2f7d0cd43a05b5ce6322fcb99eb069
installed_on    2026-12-05 16:20:18.774678+08
execution_time  1306128087
```

逐行 diff 只有新增这一行，其余 20 条的 `version/description/success/checksum/installed_on/execution_time` 均未变。

## 3. 重复执行的副作用及处理

`20261206090000` 中第 3 段会无条件更新 141 个 12 位叶子分组：

```sql
update adm_perm_group
   set enabled = false, updater_id = 0, update_ms = now()
 where length(tree_code) = 12;
```

runner 重跑该迁移时，`enabled/updater_id` 本来就是目标值，但 141 行的 `update_ms` 会变。
已在 runner 前快照 `id, update_ms`，runner 后按 id 原值恢复，恢复前后 md5 均为
`42c3d0ec566b8f15a1f8234715731b45`，141 行完全一致。

## 4. 业务数据校验

| 项 | 结果 |
|---|---|
| `adm_role_perm` | 349 行，md5 `a4746b3e…cc52`（未变） |
| `adm_perm_urn` | 725 行，md5 `7e4fd75f…b288`（未变） |
| 分组 | 启用 39、停用 141；12 位叶子 141 个且全部停用；9 位启用 32 个 |
| 权限 | 139 条，139 条中文名，旧“主体-操作码”名 0 条 |
| 失败迁移 | 0 |

## 5. adm 启动验证

用当前 main（含本节新增记录）构建 adm，启动时临时纳入线上那份 `20261204140000` 原文件、
排除未应用的 `20261205100000`，连接线上 PG（SSH 隧道）和本机临时 Redis，HTTP
`/adm/auth/public-key` 返回 200。

启动日志关键片段：

```text
DEBUG migrating database... [adm_svr] adm-svr/src/main.rs:45
INFO  relation "_sqlx_migrations" already exists, skipping
DEBUG SELECT version, checksum FROM _sqlx_migrations ORDER BY version
      rows_affected=21 rows_returned=21
INFO  adm option cache loaded, 4 entries
INFO  adm perm registry loaded, 139 entries
```

没有出现 `20261206090000` 的 apply/insert；启动后 `_sqlx_migrations` 内容 md5 仍为
`83e716211384143768e7949f33ad0c81`，141 个叶子的 `update_ms` 仍为恢复后的
`42c3d0ec566b8f15a1f8234715731b45`，确认未重复执行。

启动过程中出现一条与本次补记录无关、但影响合并的告警：

```text
WARN 写入权限快照失败，网关继续使用旧快照 reason=启动
     error=column adm_route_registry.version_hash does not exist
```

原因：线上已执行 `20261204140000`（删除 `version_hash/reported_template`），但当前 main
的 SeaORM 模型仍查询 `version_hash`。分支里的模型改动需要一并合入，否则新版本启动时
快照发布会一直失败（进程仍可启动）。

## 6. `20261205100000` 的处置

```sql
update adm_app
   set code = 'ieh', home_url = '/ieh-web/', remark = 'CSV/Excel/JSON 导入、导出与运行记录',
       updater_id = 0, update_ms = 1796400000
 where code = 'iec';
```

第二次执行匹配 0 行，幂等且安全；但它会把应用编码 `iec` 改成 `ieh`，属于业务数据变更。
本轮未执行，保持待执行，由正式发布时按迁移顺序应用。

## 7. 遗留项（需另一会话处理）

1. `origin/main` 仍缺 `20261204140000_drop-route-self-report-columns.sql`；线上已应用，
   且线上保存的原文件 SHA-384 为 `63aa6f14…a2569`。下次用 main 启动前必须补回，
   否则 sqlx 会报 “previously applied but missing”。
2. main 的 `adm_route_registry` 模型仍引用 `version_hash`，与已执行的
   `20261204140000` 不兼容，需合并分支里的模型改动。
3. `20261205100000_rename-iec-app` 仍待执行。

## 8. 证据文件

- 写入前快照：`/tmp/mig-before.txt`（md5 `fc36918e…c3b`）
- 写入后快照：`/tmp/mig-after.txt`（md5 `83e71621…c81`）
- 启动后快照：`/tmp/mig-poststart.txt`（与写入后一致）
- runner 日志：`/tmp/runner.log`
- 启动日志：`/tmp/adm-start.log`
- 叶子 `update_ms` 快照/恢复：`/tmp/leaf-ms-before.txt`、`/tmp/leaf-ms-restored.txt`
