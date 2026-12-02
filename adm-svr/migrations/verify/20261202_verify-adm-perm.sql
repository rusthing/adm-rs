-- 迁移后校验：只读；任一项不符合会 RAISE EXCEPTION
-- 期望：perm=124, perm_urn=649, role_perm=349, menu_perm=0
do $do$
declare
  v_perm int;
  v_urn int;
  v_role int;
  v_menu int;
begin
  select count(*) into v_perm from adm_perm;
  select count(*) into v_urn from adm_perm_urn;
  select count(*) into v_role from adm_role_perm;
  select count(*) into v_menu from adm_menu_perm;

  if v_perm <> 124 then raise exception 'adm_perm 期望 124，实际 %', v_perm; end if;
  if v_urn <> 649 then raise exception 'adm_perm_urn 期望 649，实际 %', v_urn; end if;
  if v_role <> 349 then raise exception 'adm_role_perm 期望 349，实际 %', v_role; end if;
  if v_menu <> 0 then raise exception 'adm_menu_perm 期望 0，实际 %', v_menu; end if;

  if exists (select 1 from adm_perm p where not exists (select 1 from adm_perm_urn u where u.perm_id = p.id)) then
    raise exception '存在没有任何 URN 的权限';
  end if;

  if exists (select 1 from adm_perm_urn u left join adm_perm p on p.id = u.perm_id where p.id is null) then
    raise exception '存在孤儿 URN';
  end if;

  -- subject 必须等于三级分组名（主体名）
  if exists (
    select 1
    from adm_perm p
    join adm_perm_group g on g.id = p.group_id
    join adm_perm_group s on s.tree_code = substring(g.tree_code from 1 for 9)
    where p.subject <> s.name
  ) then
    raise exception '存在 subject 与三级分组名不一致的权限';
  end if;

  -- 不允许 subject 同义并存：唯一约束已在迁移中建立，再确认约束存在
  if not exists (
    select 1 from pg_constraint
    where conrelid = 'public.adm_perm'::regclass
      and contype = 'u'
      and pg_get_constraintdef(oid) ilike '%(subject, op_type_code)%'
  ) then
    raise exception '缺少 (subject, op_type_code) 唯一约束';
  end if;

  -- urn 不能有唯一约束/唯一索引
  if exists (
    select 1 from pg_constraint
    where conrelid = 'public.adm_perm_urn'::regclass
      and contype = 'u'
      and pg_get_constraintdef(oid) ilike '%urn%'
  ) then
    raise exception 'adm_perm_urn.urn 不应有唯一约束';
  end if;
  if exists (
    select 1 from pg_indexes
    where schemaname = 'public' and tablename = 'adm_perm_urn'
      and indexdef ~* 'unique.*\(urn\)'
  ) then
    raise exception 'adm_perm_urn.urn 不应有唯一索引';
  end if;

  -- 角色绑定行数
  if (select count(*) from adm_role_perm where role_id = 1) <> 124 then raise exception '角色1绑定数不是124'; end if;
  if (select count(*) from adm_role_perm where role_id = 2) <> 51 then raise exception '角色2绑定数不是51'; end if;
  if (select count(*) from adm_role_perm where role_id = 3) <> 43 then raise exception '角色3绑定数不是43'; end if;
  if (select count(*) from adm_role_perm where role_id = 4) <> 7 then raise exception '角色4绑定数不是7'; end if;
  if (select count(*) from adm_role_perm where role_id = 5) <> 124 then raise exception '角色5绑定数不是124'; end if;

  -- adm_perm 不再有 urn 列
  if exists (
    select 1 from information_schema.columns
    where table_schema = 'public' and table_name = 'adm_perm' and column_name = 'urn'
  ) then
    raise exception 'adm_perm 仍存在 urn 列';
  end if;

  -- adm_perm_urn 的非唯一索引存在
  if not exists (select 1 from pg_indexes where schemaname='public' and tablename='adm_perm_urn' and indexname='idx_adm_perm_urn_urn') then
    raise exception '缺少 idx_adm_perm_urn_urn';
  end if;
  if not exists (select 1 from pg_indexes where schemaname='public' and tablename='adm_perm_urn' and indexname='idx_adm_perm_urn_perm') then
    raise exception '缺少 idx_adm_perm_urn_perm';
  end if;

  raise notice 'verify ok: perm=124, urn=649, role_perm=349';
end $do$;

-- 报告项（不参与断言）
select role_id, count(*) as perm_count
from adm_role_perm group by role_id order by role_id;

select count(*) as adm_role_menu_rows from adm_role_menu;

do $do$ begin
  if to_regclass('public.adm_route_registry') is not null then
    raise notice 'route_registry 存在，未匹配 perm_id 的行数见下一句';
  end if;
end $do$;

do $do$ begin
  if to_regclass('public.adm_route_registry') is not null then
    execute 'select count(*) from adm_route_registry where perm_id is null';
  end if;
end $do$;
