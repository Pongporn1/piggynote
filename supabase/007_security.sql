-- =====================================================================
-- กระปุกจด — อัปเดตรอบ 7: เสริมความปลอดภัยฐานข้อมูลและดัชนี
-- รันใน Supabase → SQL Editor ได้หลายครั้งอย่างปลอดภัย (idempotent)
-- =====================================================================

-- 1) ล็อก search_path ของฟังก์ชัน SQL/PLpgSQL ทั้งหมดเป็น '' (กัน search_path hijacking)
create or replace function public.touch_updated_at()
returns trigger
language plpgsql
set search_path = ''
as $$
begin
  new.updated_at := pg_catalog.now();
  return new;
end $$;

create or replace function public.ai_usage_add(p_day date, p_neurons numeric, p_floor numeric default 0)
returns numeric
language sql
set search_path = ''
as $$
  insert into public.ai_usage as u (day, neurons, calls)
  values (p_day, greatest(coalesce(p_neurons, 0), coalesce(p_floor, 0)), 1)
  on conflict (day) do update
    set neurons = greatest(u.neurons + coalesce(p_neurons, 0), coalesce(p_floor, 0)),
        calls   = u.calls + 1
  returning neurons;
$$;

revoke all on function public.ai_usage_add(date, numeric, numeric) from public, anon, authenticated;
grant execute on function public.ai_usage_add(date, numeric, numeric) to service_role;

-- 2) จำกัด RLS policy ของ push_subscriptions และ brain_weeks ให้เฉพาะ role authenticated
--    และใช้ (select auth.uid()) เพื่อประเมินครั้งเดียวต่อ query (เร็วและสม่ำเสมอกับตารางอื่น)
drop policy if exists "own push subs" on public.push_subscriptions;
create policy "own push subs" on public.push_subscriptions
  for all to authenticated
  using (user_id = (select auth.uid()))
  with check (user_id = (select auth.uid()));

drop policy if exists "own brain weeks" on public.brain_weeks;
create policy "own brain weeks" on public.brain_weeks
  for all to authenticated
  using (user_id = (select auth.uid()))
  with check (user_id = (select auth.uid()));

-- 3) เพิ่มดัชนี user_id ที่ขาดอยู่สำหรับตาราง loans และ recurring_incomes
create index if not exists loans_user_id_idx on public.loans (user_id);
create index if not exists recurring_incomes_user_id_idx on public.recurring_incomes (user_id);
