#!/usr/bin/env bash
# 组织主管（部门主管）批量导入：CSV → adm_org_user_role
#
# 默认只体检不写库；--verify 在事务里真跑一遍再回滚；--apply 才落库。
# 详见同目录 README-org-leaders.md。
set -euo pipefail

usage() {
  cat <<'TXT'
用法: DSN=postgres://user:pwd@host:5432/db bash import-org-leaders.sh <名单.csv> [选项]
选项:
  --verify    事务内执行后回滚，确认真实影响行数（不写库）
  --apply     正式写入
  --replace   组织已有其他主管时先卸旧任职（不加则直接报错）
TXT
}

CSV=""
MODE="check"
REPLACE=0
for arg in "$@"; do
  case "$arg" in
    --apply)   MODE="apply" ;;
    --verify)  MODE="verify" ;;
    --replace) REPLACE=1 ;;
    -h|--help) usage; exit 0 ;;
    -*)        echo "未知选项: $arg" >&2; usage; exit 1 ;;
    *)         CSV="$arg" ;;
  esac
done

if [ -z "$CSV" ] || [ ! -f "$CSV" ]; then
  usage >&2
  exit 1
fi
if [ -z "${DSN:-}" ]; then
  echo "缺少 DSN 环境变量（postgres 连接串）" >&2
  exit 1
fi

CSV_ABS="$(cd "$(dirname "$CSV")" && pwd)/$(basename "$CSV")"
WORK="$(mktemp -t org-leaders.XXXXXX)"
trap 'rm -f "$WORK"' EXIT

# 名单先原样装进临时表：组织/用户/岗位的对齐、重复、冲突都是集合问题，
# 用 SQL 表达比在 shell 里拼判断可靠。
load_block() {
  cat <<SQL
create temp table _org_leaders (org_code text, user_name text, role_name text);
\\copy _org_leaders from '$CSV_ABS' with (format csv, header true)
delete from _org_leaders
 where coalesce(trim(org_code), '') = '' or trim(org_code) like '\\#%';
SQL
}

# ---------- 1. 人读体检报告 ----------
{
  echo "\\set ON_ERROR_STOP on"
  load_block
  cat <<'SQL'
create temp table _resolved as
select trim(l.org_code) as org_code, trim(l.user_name) as user_name,
       coalesce(nullif(trim(l.role_name), ''), '部门主管') as role_name,
       o.id as org_id, o.enabled as org_enabled,
       u.id as user_id, u.enabled as user_enabled,
       r.id as role_id
from _org_leaders l
left join adm_org  o on o.code = trim(l.org_code)
left join adm_user u on u.name = trim(l.user_name)
left join adm_role r
       on r.name = coalesce(nullif(trim(l.role_name), ''), '部门主管')
      and r.enabled
      and r.group_id in (
            select rg.id
              from adm_role_group rg
             where rg.enabled
               and rg.tree_code like (
                     select pg.tree_code
                       from adm_role_group pg
                      where length(pg.tree_code) = 3
                        and pg.name = '岗位'
                        and pg.enabled
                      limit 1
                   ) || '%'
          );

\echo '--- 解析失败（组织 / 用户 / 岗位对不上） ---'
select org_code, user_name, role_name,
       case when org_id is null then '组织不存在'
            when user_id is null then '用户不存在'
            else '岗位不存在（须为「岗位」分组下启用角色）' end as problem
from _resolved where org_id is null or user_id is null or role_id is null;

\echo '--- 已停用（能写进去，但派单时解析不到人） ---'
select org_code, user_name, role_name,
       case when org_enabled is false then '组织已停用' else '用户已停用' end as warn
from _resolved
where org_id is not null and user_id is not null and role_id is not null
  and (org_enabled is false or user_enabled is false);

\echo '--- 名单内重复（同一组织出现多次） ---'
select org_code, count(*) as rows
from _resolved where org_id is not null group by org_code having count(*) > 1;

\echo '--- 组织已有其他现任主管（要换人需 --replace） ---'
select o.code as org_code, ou.name as current_leader, iu.name as incoming_leader
from _resolved n
join adm_org_user_role t on t.org_id = n.org_id and t.role_id = n.role_id and t.user_id <> n.user_id
join adm_org o on o.id = n.org_id
join adm_user ou on ou.id = t.user_id
join adm_user iu on iu.id = n.user_id
where n.org_id is not null;

\echo '--- 统计 ---'
select (select count(*) from _resolved) as rows_in_csv,
       (select count(*) from _resolved where org_id is null or user_id is null or role_id is null) as broken,
       (select count(*) from _resolved n join adm_org_user_role t
          on t.org_id = n.org_id and t.role_id = n.role_id and t.user_id <> n.user_id) as conflicts,
       (select coalesce(sum(c - 1), 0) from (
          select count(*) c from _resolved where org_id is not null group by org_code having count(*) > 1
        ) d) as duplicate_rows,
       (select count(*) from _resolved n
         where n.org_id is not null and n.user_id is not null and n.role_id is not null
           and not exists (select 1 from adm_org_user_role t
                            where t.org_id = n.org_id and t.user_id = n.user_id and t.role_id = n.role_id)
       ) as will_insert;
SQL
} > "$WORK"

echo "== 名单：$CSV_ABS"
psql -X -q -v ON_ERROR_STOP=1 -d "$DSN" -f "$WORK"

# ---------- 2. 取机器可读统计（与报告同口径，单独再跑一遍） ----------
{
  echo "\\set ON_ERROR_STOP on"
  echo "\\pset tuples_only on"
  echo "\\pset format unaligned"
  load_block
  cat <<'SQL'
with r as (
  select trim(l.org_code) as org_code, trim(l.user_name) as user_name,
         coalesce(nullif(trim(l.role_name), ''), '部门主管') as role_name
  from _org_leaders l
), j as (
  select r.*, o.id as org_id, u.id as user_id, ro.id as role_id
  from r left join adm_org o on o.code = r.org_code
         left join adm_user u on u.name = r.user_name
         left join adm_role ro
                on ro.name = r.role_name
               and ro.enabled
               and ro.group_id in (
                     select rg.id
                       from adm_role_group rg
                      where rg.enabled
                        and rg.tree_code like (
                              select pg.tree_code
                                from adm_role_group pg
                               where length(pg.tree_code) = 3
                                 and pg.name = '岗位'
                                 and pg.enabled
                               limit 1
                            ) || '%'
                   )
)
select
  (select count(*) from j where org_id is null or user_id is null or role_id is null) || '|' ||
  (select count(*) from j n join adm_org_user_role t
     on t.org_id = n.org_id and t.role_id = n.role_id and t.user_id <> n.user_id) || '|' ||
  (select coalesce(sum(c - 1), 0) from (
     select count(*) c from j where org_id is not null group by org_code having count(*) > 1) d);
SQL
} > "$WORK"

COUNTS="$(psql -X -q -v ON_ERROR_STOP=1 -At -d "$DSN" -f "$WORK")"
BROKEN="$(echo "$COUNTS" | awk -F'|' '{print $1}')"
CONFLICT="$(echo "$COUNTS" | awk -F'|' '{print $2}')"
DUPLICATE="$(echo "$COUNTS" | awk -F'|' '{print $3}')"
echo "-- 解析失败=$BROKEN 冲突=$CONFLICT 重复=$DUPLICATE"

if [ "${DUPLICATE:-0}" != "0" ]; then
  echo "名单里同一组织出现多次，先把歧义改掉" >&2
  exit 2
fi
if [ "${BROKEN:-0}" != "0" ]; then
  echo "有 $BROKEN 行解析不到组织/用户/岗位，先对齐名单" >&2
  exit 2
fi
if [ "${CONFLICT:-0}" != "0" ] && [ "$REPLACE" != "1" ]; then
  echo "有 $CONFLICT 个组织已有其他主管，确认换人请加 --replace" >&2
  exit 3
fi

if [ "$MODE" = "check" ]; then
  echo "体检通过（未写库）。确认无误后加 --verify 试算，或 --apply 落库。"
  exit 0
fi

# ---------- 3. 试算 / 落库 ----------
{
  echo "\\set ON_ERROR_STOP on"
  echo "begin;"
  load_block
  cat <<'SQL'
create temp table _resolved as
select trim(l.org_code) as org_code, trim(l.user_name) as user_name,
       coalesce(nullif(trim(l.role_name), ''), '部门主管') as role_name,
       o.id as org_id, u.id as user_id, r.id as role_id
from _org_leaders l
join adm_org  o on o.code = trim(l.org_code) and o.enabled
join adm_user u on u.name = trim(l.user_name) and u.enabled
join adm_role r
  on r.name = coalesce(nullif(trim(l.role_name), ''), '部门主管')
 and r.enabled
 and r.group_id in (
       select rg.id
         from adm_role_group rg
        where rg.enabled
          and rg.tree_code like (
                select pg.tree_code
                  from adm_role_group pg
                 where length(pg.tree_code) = 3
                   and pg.name = '岗位'
                   and pg.enabled
                 limit 1
              ) || '%'
     );
SQL
  if [ "$REPLACE" = "1" ]; then
    cat <<'SQL'
delete from adm_org_user_role t using _resolved n
 where t.org_id = n.org_id and t.role_id = n.role_id and t.user_id <> n.user_id;
SQL
  fi
  cat <<'SQL'
insert into adm_org_user_role (id, org_id, user_id, role_id, creater_id, create_ms, updater_id, update_ms)
select (select coalesce(max(id), 0) from adm_org_user_role) + row_number() over (order by n.org_id),
       n.org_id, n.user_id, n.role_id, 0, (extract(epoch from now()) * 1000)::bigint,
       0, (extract(epoch from now()) * 1000)::bigint
from _resolved n
where not exists (
  select 1 from adm_org_user_role t
   where t.org_id = n.org_id and t.user_id = n.user_id and t.role_id = n.role_id
);
select count(*) as leaders_total_after from adm_org_user_role;
SQL
  if [ "$MODE" = "verify" ]; then echo "rollback;"; else echo "commit;"; fi
} > "$WORK"

if [ "$MODE" = "verify" ]; then
  echo "== 试算（事务内执行后回滚，不写库）"
else
  echo "== 正式写入"
fi
psql -X -q -v ON_ERROR_STOP=1 -d "$DSN" -f "$WORK"
echo "完成（模式：$MODE）。"
