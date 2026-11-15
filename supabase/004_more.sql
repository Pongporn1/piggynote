-- กระปุกจด: รายจ่ายประจำ + แจ้งเตือนบนมือถือ
-- รันใน Supabase → SQL Editor ได้หลายครั้ง (ใช้ if not exists ทั้งหมด)

-- 1) รายการประจำเป็นได้ทั้ง "รายรับ" และ "รายจ่าย" (ของเดิมทั้งหมดเป็นรายรับ)
alter table public.recurring_incomes
  add column if not exists kind text not null default 'income';
do $$ begin
  alter table public.recurring_incomes
    add constraint recurring_kind_check check (kind in ('income', 'expense'));
exception when duplicate_object then null; end $$;

-- 2) การลงทะเบียนรับแจ้งเตือน (หนึ่งเครื่อง = หนึ่งแถว)
create table if not exists public.push_subscriptions (
  endpoint   text primary key check (endpoint like 'https://%' and length(endpoint) < 1000),
  user_id    uuid not null default auth.uid() references auth.users on delete cascade,
  p256dh     text not null check (length(p256dh) < 200),
  auth       text not null check (length(auth) < 100),
  created_at timestamptz not null default now()
);
create index if not exists push_subscriptions_user on public.push_subscriptions (user_id);
alter table public.push_subscriptions enable row level security;
drop policy if exists "own push subs" on public.push_subscriptions;
create policy "own push subs" on public.push_subscriptions
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 3) กุญแจของแอปเอง (คีย์ VAPID สำหรับส่งแจ้งเตือน) — เปิด RLS แต่ไม่มี policy
--    = ผู้ใช้ทั่วไปอ่านไม่ได้เลย มีแค่ Worker (service role) ที่อ่าน/เขียนได้
create table if not exists public.app_keys (
  name  text primary key,
  value text not null
);
alter table public.app_keys enable row level security;
