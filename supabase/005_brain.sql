-- กระปุกจด: สมองหมู — เก็บสรุปนิสัยการใช้เงินรายสัปดาห์ (ตัวเลขจากแอป + คำแนะนำจาก AI)
-- รันใน Supabase → SQL Editor ได้หลายครั้ง

create table if not exists public.brain_weeks (
  user_id    uuid not null default auth.uid() references auth.users on delete cascade,
  week_start date not null,                 -- วันจันทร์ของสัปดาห์ที่สรุป
  through    date not null,                 -- ข้อมูลถึงวันไหน (ครบสัปดาห์ = วันอาทิตย์)
  report     jsonb not null check (pg_column_size(report) < 20000),
  ai_text    text check (length(ai_text) < 3000),
  updated_at timestamptz not null default now(),
  primary key (user_id, week_start)
);
alter table public.brain_weeks enable row level security;
do $$ begin
  create policy "own brain weeks" on public.brain_weeks
    for all using (auth.uid() = user_id) with check (auth.uid() = user_id);
exception when duplicate_object then null; end $$;
