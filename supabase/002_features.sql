-- =====================================================================
-- กระปุกจด — อัปเดตรอบ 2: รายรับประจำ, ยืม/ให้ยืม, กันลงรายการซ้ำ
-- รันหลังจาก schema.sql (รันซ้ำได้ ไม่พัง)
-- =====================================================================

-- รายรับประจำเดือน (ตั้งได้หลายรายการ)
create table if not exists public.recurring_incomes (
  id          uuid primary key default gen_random_uuid(),
  user_id     uuid not null default auth.uid() references auth.users (id) on delete cascade,
  name        text not null check (char_length(name) between 1 and 40),
  amount      numeric(12, 2) not null check (amount > 0),
  day         int not null check (day between 1 and 31),
  category    text not null,
  start_date  date not null,
  active      boolean not null default true,
  last_posted date,
  created_at  timestamptz not null default now()
);

-- ยืม / ให้ยืม
create table if not exists public.loans (
  id          uuid primary key default gen_random_uuid(),
  user_id     uuid not null default auth.uid() references auth.users (id) on delete cascade,
  direction   text not null check (direction in ('borrow', 'lend')),
  person      text not null check (char_length(person) between 1 and 40),
  amount      numeric(12, 2) not null check (amount > 0),
  paid        numeric(12, 2) not null default 0 check (paid >= 0 and paid <= amount),
  date        date not null,
  due_date    date,
  note        text check (char_length(note) <= 80),
  settled     boolean not null default false,
  reminded_on date,
  created_at  timestamptz not null default now()
);

create index if not exists loans_due_idx on public.loans (settled, due_date);

-- รายการที่ลงอัตโนมัติจากรายรับประจำ มีรหัสกันลงซ้ำ เช่น rec:<id>:2026-11
alter table public.transactions add column if not exists source_key text;
create unique index if not exists transactions_source_key_uq on public.transactions (user_id, source_key);

-- เปิด/ปิดอีเมลเตือนนัดคืนเงิน
alter table public.profiles add column if not exists email_reminders boolean not null default true;

-- Row Level Security: แต่ละคนเห็น/แก้ได้เฉพาะของตัวเอง
alter table public.recurring_incomes enable row level security;
alter table public.loans enable row level security;

drop policy if exists "own recurring" on public.recurring_incomes;
create policy "own recurring" on public.recurring_incomes for all to authenticated
  using (user_id = (select auth.uid())) with check (user_id = (select auth.uid()));

drop policy if exists "own loans" on public.loans;
create policy "own loans" on public.loans for all to authenticated
  using (user_id = (select auth.uid())) with check (user_id = (select auth.uid()));
