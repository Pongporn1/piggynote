-- =====================================================================
-- กระปุกจด — อัปเดตรอบ 10: Living AI Background Feed (agent_feed)
-- เก็บบันทึกจากทีม AI ที่คอยดูแลอยู่เบื้องหลัง (ทักเช้า/ค่ำ, ทักทันทีหลังจด, ความจำที่เรียนรู้เอง)
-- รันใน Supabase → SQL Editor ได้หลายครั้งอย่างปลอดภัย (idempotent)
-- =====================================================================

-- 1) ตารางฟีดชีวิตชีวาของทีม AI (เก็บ 14 วันล่าสุด, แยกตามผู้ใช้ด้วย RLS)
create table if not exists public.agent_feed (
  id          uuid primary key default gen_random_uuid(),
  user_id     uuid not null references auth.users (id) on delete cascade,
  kind        text not null check (kind in ('briefing', 'reaction', 'memory', 'alert')),
  who         text not null default 'cat'
              check (who in ('pig', 'cat', 'owl', 'shiba', 'rabbit', 'squirrel', 'sloth', 'fox', 'turtle', 'raccoon')),
  mood        text not null default 'warm'
              check (mood in ('happy', 'warm', 'alert', 'proud', 'sleepy')),
  title       text not null check (char_length(title) between 1 and 120),
  body        text not null check (char_length(body) between 1 and 400),
  ask_prompt  text check (ask_prompt is null or char_length(ask_prompt) <= 200),
  target_tab  text check (target_tab is null or target_tab in (
                'home', 'add', 'stats', 'history', 'recurring',
                'loans', 'discipline', 'savings', 'wishlist', 'settings'
              )),
  dedup_key   text check (dedup_key is null or char_length(dedup_key) <= 120),
  read        boolean not null default false,
  created_at  timestamptz not null default now(),
  -- ใน PostgreSQL ค่า NULL ไม่ชนกันใน UNIQUE constraint จึงรองรับ PostgREST on_conflict=user_id,dedup_key ได้ทันที
  unique (user_id, dedup_key)
);

create index if not exists agent_feed_user_created_idx
  on public.agent_feed (user_id, created_at desc);

alter table public.agent_feed enable row level security;

drop policy if exists "own agent_feed" on public.agent_feed;
create policy "own agent_feed" on public.agent_feed
  for all to authenticated
  using (user_id = (select auth.uid()))
  with check (user_id = (select auth.uid()));

-- 2) อัปเดต delete_my_data() ให้ลบ agent_feed ด้วยเมื่อผู้ใช้กดล้างข้อมูลทั้งหมด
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
  delete from public.agent_feed where user_id = v_uid;
  delete from public.profiles where user_id = v_uid;
  return true;
end $$;

revoke all on function public.delete_my_data() from public, anon;
grant execute on function public.delete_my_data() to authenticated;

-- 3) อัปเดต cleanup_ephemeral_state() ให้ลบ agent_feed ที่เก่าเกิน 14 วันอัตโนมัติ (รันวันละครั้งจาก cron)
create or replace function public.cleanup_ephemeral_state()
returns void
language sql
set search_path = ''
as $$
  delete from public.rate_limits where window_start < pg_catalog.now() - interval '2 days';
  delete from public.ai_cooldowns where until_at < pg_catalog.now();
  delete from public.agent_feed where created_at < pg_catalog.now() - interval '14 days';
$$;

revoke all on function public.cleanup_ephemeral_state() from public, anon, authenticated;
grant execute on function public.cleanup_ephemeral_state() to service_role;
