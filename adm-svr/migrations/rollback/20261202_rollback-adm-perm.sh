#!/usr/bin/env bash
# 硬约束：回滚 SQL 只允许在「当前 adm 二进制仍是旧快照结构」时执行。
#
# adm 新二进制会下发 schemaVersion=1（用户 → URN 集合）；只回库不回程序会让新
# 二进制读到旧表结构，判权结果不可信。因此先探测运行中 adm 的快照结构，不匹配
# 就拒绝执行 SQL。宁可失败，也不能出现「只回库、不回程序」。
set -euo pipefail

ADM_BASE_URL="${ADM_BASE_URL:-http://127.0.0.1:9007}"
DB_URL="${DB_URL:?必须设置 DB_URL（例如 postgres://user:pass@host/db）}"
SQL_FILE="$(cd "$(dirname "$0")" && pwd)/20261202_rollback-adm-perm.sql"

snapshot="$(curl -fsS --max-time 5 "${ADM_BASE_URL%/}/adm/route-registry/snapshot")"
schema_version="$(
  printf '%s' "$snapshot" | python3 -c '
import json, sys

body = json.load(sys.stdin)
extra = body.get("extra") if isinstance(body, dict) else None
extra = extra if isinstance(extra, dict) else body
print(extra.get("schemaVersion", "") if isinstance(extra, dict) else "")
'
)"

if [[ -n "$schema_version" ]]; then
  echo "拒绝回滚：当前 adm 二进制仍在下发 schemaVersion=${schema_version} 的新结构快照。" >&2
  echo "请先把 adm 二进制回滚到旧版本，确认快照不再带 schemaVersion，再执行本脚本。" >&2
  exit 1
fi

echo "当前快照 schemaVersion='${schema_version:-<legacy>}'，校验通过，开始执行回滚 SQL..."
psql "$DB_URL" -v ON_ERROR_STOP=1 -f "$SQL_FILE"
