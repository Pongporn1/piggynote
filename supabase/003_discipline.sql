-- กระปุกจด รอบ 3: ระบบวินัยการใช้เงิน (สตรีค งบรายหมวด ชาเลนจ์ เป้าออม รายการอยากได้)
-- เก็บเป็น JSON ก้อนเดียวในโปรไฟล์ (RLS เดิมของ profiles คุ้มครองอยู่แล้ว)
alter table public.profiles add column if not exists discipline jsonb not null default '{}'::jsonb;
alter table public.profiles drop constraint if exists discipline_size;
alter table public.profiles add constraint discipline_size check (pg_column_size(discipline) < 200000);
