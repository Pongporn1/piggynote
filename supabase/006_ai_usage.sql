-- กระปุกจด: นับโควตา AI รายวัน (พลังลูกแก้วของแม่หมอเหมียว)
-- Cloudflare Workers AI ให้ฟรี 10,000 Neurons/วัน (ทั้งบัญชี) รีเซ็ต 00:00 UTC = 07:00 เวลาไทย
-- worker คำนวณ Neurons จากจำนวน token แล้วสะสมที่นี่ เพื่อโชว์ในแชตว่าวันนี้ใช้ไปเท่าไหร่
-- รันใน Supabase → SQL Editor ได้หลายครั้ง

create table if not exists public.ai_usage (
  day     date primary key,                        -- วันตาม UTC
  neurons numeric not null default 0 check (neurons >= 0),
  calls   integer not null default 0
);
-- เปิด RLS แต่ไม่สร้าง policy = ผู้ใช้ทั่วไปอ่าน/เขียนตรงๆ ไม่ได้ มีแต่ service role (worker) ที่เข้าถึง
alter table public.ai_usage enable row level security;

-- บวกยอดแบบ atomic (เรียกพร้อมกันหลายคำขอก็ไม่ทับกัน)
-- p_floor > 0 = โดนตัดโควตาจริงแล้ว → ดันยอดวันนี้ให้ไม่ต่ำกว่าค่านี้
create or replace function public.ai_usage_add(p_day date, p_neurons numeric, p_floor numeric default 0)
returns numeric
language sql
as $$
  insert into public.ai_usage as u (day, neurons, calls)
  values (p_day, greatest(coalesce(p_neurons, 0), coalesce(p_floor, 0)), 1)
  on conflict (day) do update
    set neurons = greatest(u.neurons + coalesce(p_neurons, 0), coalesce(p_floor, 0)),
        calls   = u.calls + 1
  returning neurons;
$$;

-- ให้เรียกได้เฉพาะ service role เท่านั้น
revoke all on function public.ai_usage_add(date, numeric, numeric) from public, anon, authenticated;
grant execute on function public.ai_usage_add(date, numeric, numeric) to service_role;
