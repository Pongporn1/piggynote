-- =====================================================================
-- กระปุกจด — อัปเดตรอบ 9: ร้านค้าธีม & ระบบโค้ดปลดล็อกฝั่งเซิร์ฟเวอร์ (Theme Shop)
-- รันใน Supabase → SQL Editor ได้หลายครั้งอย่างปลอดภัย (idempotent)
-- =====================================================================

-- 1) ตารางโค้ดปลดล็อกธีม (เก็บเฉพาะ SHA-256 hash ของโค้ด ไม่เก็บโค้ดดิบ)
--    เปิด RLS และไม่สร้าง policy สำหรับผู้ใช้ทั่วไป → อ่าน/เขียนได้เฉพาะ service_role เท่านั้น
create table if not exists public.redeem_codes (
  id         uuid primary key default gen_random_uuid(),
  code_hash  text not null unique check (length(code_hash) = 64),
  theme_id   text not null check (theme_id in ('pokemon')),
  label      text check (label is null or char_length(label) <= 80),
  max_uses   integer not null default 1 check (max_uses >= 1),
  used_count integer not null default 0 check (used_count >= 0),
  active     boolean not null default true,
  expires_at timestamptz,
  created_at timestamptz not null default now()
);
alter table public.redeem_codes enable row level security;

-- 2) ตารางสิทธิ์ธีมที่ผู้ใช้แต่ละคนปลดล็อกแล้ว (หลักฐานฝั่งเซิร์ฟเวอร์ กันปลอม PUT /api/profile)
--    ผู้ใช้ดูรายการของตัวเองได้ (SELECT) แต่เพิ่ม/ลบผ่าน RPC ฝั่ง service_role เท่านั้น
create table if not exists public.theme_redemptions (
  id          uuid primary key default gen_random_uuid(),
  user_id     uuid not null references auth.users (id) on delete cascade,
  code_id     uuid references public.redeem_codes (id) on delete set null,
  theme_id    text not null check (theme_id in ('pokemon')),
  redeemed_at timestamptz not null default now(),
  unique (user_id, theme_id)
);
create index if not exists theme_redemptions_user_idx on public.theme_redemptions (user_id);
alter table public.theme_redemptions enable row level security;

drop policy if exists "own theme redemptions" on public.theme_redemptions;
create policy "own theme redemptions" on public.theme_redemptions
  for select to authenticated
  using (user_id = (select auth.uid()));

-- 3) ฟังก์ชันช่วยสร้างโค้ดปลดล็อก (รันใน Supabase SQL Editor ด้วยสิทธิ์ admin/service_role)
--    รองรับทั้งโค้ดใช้ครั้งเดียว (p_max_uses = 1) และโค้ดโปรโมใช้ซ้ำได้ (p_max_uses > 1)
--    ตัวอย่างการใช้งานใน SQL Editor:
--      select public.create_theme_code('POKE-VIP-001', 'pokemon', 1, 'แจกเพื่อนคนที่ 1');
--      select public.create_theme_code('PIKACHU-LAUNCH', 'pokemon', 100, 'โปรโมเปิดตัว');
create or replace function public.create_theme_code(
  p_code text,
  p_theme_id text default 'pokemon',
  p_max_uses integer default 1,
  p_label text default null,
  p_expires_at timestamptz default null
)
returns uuid
language plpgsql
set search_path = ''
as $$
declare
  v_norm text;
  v_hash text;
  v_id   uuid;
begin
  v_norm := pg_catalog.upper(pg_catalog.regexp_replace(pg_catalog.btrim(coalesce(p_code, '')), '[\s-]+', '', 'g'));
  if v_norm !~ '^[A-Z0-9]{4,40}$' then
    raise exception 'code must be 4-40 ASCII alphanumeric characters (hyphens/spaces allowed)';
  end if;
  v_hash := pg_catalog.encode(pg_catalog.sha256(pg_catalog.convert_to(v_norm, 'UTF8')), 'hex');
  insert into public.redeem_codes (code_hash, theme_id, label, max_uses, expires_at)
  values (v_hash, p_theme_id, p_label, greatest(coalesce(p_max_uses, 1), 1), p_expires_at)
  on conflict (code_hash) do update
    set theme_id   = excluded.theme_id,
        label      = coalesce(excluded.label, public.redeem_codes.label),
        max_uses   = excluded.max_uses,
        active     = true,
        expires_at = excluded.expires_at
  returning id into v_id;
  return v_id;
end $$;

revoke all on function public.create_theme_code(text, text, integer, text, timestamptz) from public, anon, authenticated;
grant execute on function public.create_theme_code(text, text, integer, text, timestamptz) to service_role;

-- 4) ฟังก์ชันปลดล็อกธีมด้วยโค้ดแบบ atomic (ล็อกแถวด้วย FOR UPDATE กัน race condition โค้ดใช้ครั้งเดียว)
--    คืน status: 'ok' | 'already_owned' | 'invalid' | 'expired' | 'exhausted'
create or replace function public.redeem_theme_code(
  p_user_id uuid,
  p_code_hash text
)
returns table (status text, theme_id text)
language plpgsql
set search_path = ''
as $$
declare
  v_code public.redeem_codes%rowtype;
  v_exists boolean;
begin
  if p_user_id is null or p_code_hash is null or pg_catalog.length(p_code_hash) <> 64 then
    return query select 'invalid'::text, null::text;
    return;
  end if;

  select * into v_code
  from public.redeem_codes
  where code_hash = p_code_hash
  for update;

  if not found or not v_code.active then
    return query select 'invalid'::text, null::text;
    return;
  end if;

  if v_code.expires_at is not null and v_code.expires_at <= pg_catalog.now() then
    return query select 'expired'::text, null::text;
    return;
  end if;

  select exists(
    select 1 from public.theme_redemptions r
    where r.user_id = p_user_id and r.theme_id = v_code.theme_id
  ) into v_exists;

  if v_exists then
    return query select 'already_owned'::text, v_code.theme_id;
    return;
  end if;

  if v_code.used_count >= v_code.max_uses then
    return query select 'exhausted'::text, null::text;
    return;
  end if;

  update public.redeem_codes
    set used_count = used_count + 1
    where id = v_code.id;

  insert into public.theme_redemptions (user_id, code_id, theme_id)
  values (p_user_id, v_code.id, v_code.theme_id)
  on conflict (user_id, theme_id) do nothing;

  return query select 'ok'::text, v_code.theme_id;
end $$;

revoke all on function public.redeem_theme_code(uuid, text) from public, anon, authenticated;
grant execute on function public.redeem_theme_code(uuid, text) to service_role;

-- 5) บันทึกสิทธิ์ธีมโดยตรง (ใช้เมื่อปลดล็อกผ่าน secret promo code บน Worker)
create or replace function public.grant_theme_unlock(
  p_user_id uuid,
  p_theme_id text
)
returns boolean
language plpgsql
set search_path = ''
as $$
declare
  v_inserted integer;
begin
  if p_user_id is null or p_theme_id not in ('pokemon') then
    return false;
  end if;
  insert into public.theme_redemptions (user_id, code_id, theme_id)
  values (p_user_id, null, p_theme_id)
  on conflict (user_id, theme_id) do nothing;
  get diagnostics v_inserted = row_count;
  return v_inserted > 0;
end $$;

revoke all on function public.grant_theme_unlock(uuid, text) from public, anon, authenticated;
grant execute on function public.grant_theme_unlock(uuid, text) to service_role;
