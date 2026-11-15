-- =====================================================================
-- กระปุกจด (PiggyNote) — ตารางฐานข้อมูล
-- วิธีใช้: Supabase Dashboard → SQL Editor → New query → วางทั้งไฟล์ → Run
-- =====================================================================

-- การตั้งค่าของผู้ใช้ (1 แถวต่อ 1 คน)
create table if not exists public.profiles (
  user_id       uuid primary key references auth.users (id) on delete cascade,
  start_balance numeric(14, 2) not null default 0,
  goal_date     date,
  daily_budget  numeric(12, 2) check (daily_budget is null or daily_budget > 0),
  nickname      text check (char_length(nickname) <= 30),
  lang          text not null default 'th' check (lang in ('th', 'en')),
  updated_at    timestamptz not null default now()
);

-- รายการรายรับ/รายจ่าย
create table if not exists public.transactions (
  id          uuid primary key default gen_random_uuid(),
  user_id     uuid not null default auth.uid() references auth.users (id) on delete cascade,
  kind        text not null check (kind in ('expense', 'income')),
  amount      numeric(12, 2) not null check (amount > 0),
  category    text not null,
  note        text check (char_length(note) <= 80),
  date        date not null,
  created_at  timestamptz not null default now()
);

-- ดัชนีให้ดึงรายการของคนหนึ่งเรียงตามวันได้เร็ว
create index if not exists transactions_user_date_idx
  on public.transactions (user_id, date desc, created_at desc);

-- อัปเดตเวลาแก้ไขล่าสุดอัตโนมัติ
create or replace function public.touch_updated_at() returns trigger
language plpgsql as $$
begin
  new.updated_at := now();
  return new;
end $$;

drop trigger if exists profiles_touch on public.profiles;
create trigger profiles_touch before update on public.profiles
  for each row execute function public.touch_updated_at();

-- ---------------------------------------------------------------------
-- Row Level Security: หัวใจของความปลอดภัย
-- เปิดแล้ว ทุกคนจะเห็น/แก้ได้ "เฉพาะแถวของตัวเอง" (user_id = คนที่ล็อกอินอยู่)
-- ต่อให้ใครได้ anon key ไปก็อ่านข้อมูลคนอื่นไม่ได้
-- ---------------------------------------------------------------------
alter table public.profiles enable row level security;
alter table public.transactions enable row level security;

drop policy if exists "own profile" on public.profiles;
create policy "own profile" on public.profiles
  for all to authenticated
  using (user_id = (select auth.uid()))
  with check (user_id = (select auth.uid()));

drop policy if exists "own transactions" on public.transactions;
create policy "own transactions" on public.transactions
  for all to authenticated
  using (user_id = (select auth.uid()))
  with check (user_id = (select auth.uid()));
