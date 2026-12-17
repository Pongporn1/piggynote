-- =====================================================================
-- กระปุกจด — อัปเดตรอบ 8: เสริมความทนทานหลังบ้าน (Backend Hardening)
-- รันใน Supabase → SQL Editor ได้หลายครั้งอย่างปลอดภัย (idempotent)
-- =====================================================================

-- 1) ให้ profiles.updated_at เพิ่มขึ้นแบบ strictly monotonic ทุกครั้งที่แก้ไข
--    เพื่อรองรับ Optimistic Locking (If-Match / updated_at) กัน 2 เครื่องเขียนทับกัน
create or replace function public.touch_updated_at()
returns trigger
language plpgsql
set search_path = ''
as $$
declare
  v_now timestamptz := pg_catalog.clock_timestamp();
begin
  if tg_op = 'UPDATE' and old.updated_at is not null and v_now <= old.updated_at then
    new.updated_at := old.updated_at + interval '1 microsecond';
  else
    new.updated_at := v_now;
  end if;
  return new;
end $$;

-- 2) ดัชนีรองรับ delta sync รายการตามเวลาสร้าง (?since=...)
create index if not exists transactions_user_created_idx
  on public.transactions (user_id, created_at desc);

-- 3) สรุปยอดสุทธิก่อนวัน p_before ต่อผู้ใช้ (ใช้ใน cron::smart_push เพื่อคำนวณ Cash-Cliff
--    ให้ตรงกับเงินคงเหลือจริงแม้ผู้ใช้จดย้อนหลังเกิน 28 วัน โดยไม่ต้องดึงรายการเก่าทั้งหมด)
create or replace function public.user_net_before(p_user_ids uuid[], p_before date)
returns table (user_id uuid, net_before numeric)
language sql
stable
set search_path = ''
as $$
  select t.user_id,
         coalesce(sum(case when t.kind = 'income' then t.amount else -t.amount end), 0)::numeric as net_before
  from public.transactions t
  where t.user_id = any(p_user_ids)
    and t.date < p_before
  group by t.user_id;
$$;

revoke all on function public.user_net_before(uuid[], date) from public, anon, authenticated;
grant execute on function public.user_net_before(uuid[], date) to service_role;

-- 4) ลบข้อมูลทั้งหมดของผู้ใช้แบบ atomic ใน transaction เดียว (ไม่ค้างครึ่งๆ กลางๆ)
--    ใช้ security invoker เพื่อยังคงบังคับใช้ RLS ของทุกตารางตาม auth.uid()
create or replace function public.delete_my_data()
returns boolean
language plpgsql
security invoker
set search_path = ''
as $$
declare
  v_uid uuid := auth.uid();
begin
  if v_uid is null then
    raise exception 'not authenticated';
  end if;
  delete from public.transactions where user_id = v_uid;
  delete from public.recurring_incomes where user_id = v_uid;
  delete from public.loans where user_id = v_uid;
  delete from public.push_subscriptions where user_id = v_uid;
  delete from public.brain_weeks where user_id = v_uid;
  delete from public.profiles where user_id = v_uid;
  return true;
end $$;

revoke all on function public.delete_my_data() from public, anon;
grant execute on function public.delete_my_data() to authenticated;

-- 5) Shared Rate Limit ข้าม Worker Isolate (เปิด RLS โดยไม่สร้าง policy = service_role เท่านั้น)
create table if not exists public.rate_limits (
  key          text primary key check (length(key) between 1 and 160),
  window_start timestamptz not null default now(),
  count        integer not null default 1 check (count >= 0)
);
alter table public.rate_limits enable row level security;

create or replace function public.check_rate_limit(
  p_key text,
  p_window_secs integer,
  p_limit integer
)
returns boolean
language plpgsql
set search_path = ''
as $$
declare
  v_now   timestamptz := pg_catalog.now();
  v_win   interval    := pg_catalog.make_interval(secs => greatest(coalesce(p_window_secs, 60), 1));
  v_lim   integer     := greatest(coalesce(p_limit, 1), 1);
  v_count integer;
begin
  if p_key is null or length(p_key) = 0 or length(p_key) > 160 then
    return false;
  end if;
  insert into public.rate_limits as r (key, window_start, count)
  values (p_key, v_now, 1)
  on conflict (key) do update
    set window_start = case when r.window_start + v_win <= v_now then v_now else r.window_start end,
        count        = case
                         when r.window_start + v_win <= v_now then 1
                         else least(r.count + 1, v_lim + 1)
                       end
  returning count into v_count;
  return v_count <= v_lim;
end $$;

revoke all on function public.check_rate_limit(text, integer, integer) from public, anon, authenticated;
grant execute on function public.check_rate_limit(text, integer, integer) to service_role;

-- 6) Shared AI Provider Cooldowns ข้าม Worker Isolate (service_role เท่านั้น)
create table if not exists public.ai_cooldowns (
  provider text primary key check (length(provider) between 1 and 80),
  until_at timestamptz not null
);
alter table public.ai_cooldowns enable row level security;

create or replace function public.ai_cooldown_set(p_provider text, p_seconds integer)
returns void
language sql
set search_path = ''
as $$
  insert into public.ai_cooldowns as c (provider, until_at)
  values (p_provider, pg_catalog.now() + pg_catalog.make_interval(secs => greatest(coalesce(p_seconds, 60), 1)))
  on conflict (provider) do update
    set until_at = greatest(c.until_at, excluded.until_at);
$$;

revoke all on function public.ai_cooldown_set(text, integer) from public, anon, authenticated;
grant execute on function public.ai_cooldown_set(text, integer) to service_role;

-- 7) ล้างข้อมูลชั่วคราวที่หมดอายุแล้ว (เรียกวันละครั้งจาก cron)
create or replace function public.cleanup_ephemeral_state()
returns void
language sql
set search_path = ''
as $$
  delete from public.rate_limits where window_start < pg_catalog.now() - interval '2 days';
  delete from public.ai_cooldowns where until_at < pg_catalog.now();
$$;

revoke all on function public.cleanup_ephemeral_state() from public, anon, authenticated;
grant execute on function public.cleanup_ephemeral_state() to service_role;
