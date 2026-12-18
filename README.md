# กระปุกจด · PiggyNote

แอปจดรายรับรายจ่ายสไตล์วาดมือ บอกได้ว่า **เงินที่มีจะพอใช้ถึงวันไหน** และเก็บสถิติว่าปกติใช้วันละเท่าไหร่ ซื้ออะไรบ่อย ใช้ได้ทั้งภาษาไทยและอังกฤษ ติดตั้งลงหน้าจอโฮม iPhone ได้เหมือนแอปจริง

| ส่วน | เทคโนโลยี |
|---|---|
| หน้าเว็บ | Rust + **Leptos** → คอมไพล์เป็น WebAssembly ด้วย **Trunk** |
| API | Rust บน **Cloudflare Workers** (`workers-rs`) |
| ฐานข้อมูล + ล็อกอิน | **Supabase** (Postgres + Google Sign-In) |
| โฮสต์ | Cloudflare (Worker ตัวเดียวเสิร์ฟทั้งหน้าเว็บและ API) |

```
iPhone (Safari/หน้าจอโฮม)
   │  ล็อกอิน Google ──────────────▶ Supabase Auth
   ▼
Cloudflare Worker ── /            → ไฟล์หน้าเว็บ (frontend/dist)
                  └─ /api/*       → ตรวจข้อมูล แล้วส่งต่อ ─▶ Supabase Postgres (RLS)
```

> ทำไมไม่ใช้ Cloudflare Pages แยก? ตอนนี้ Cloudflare แนะนำให้ใช้ Worker ที่มี static assets แทน Pages
> ได้ CDN ความเร็วเท่ากัน แต่หน้าเว็บกับ API อยู่โดเมนเดียวกัน ไม่ต้องตั้ง CORS

## โครงสร้างไฟล์

```
piggynote/
├─ core/                 ตรรกะคำนวณ ใช้ร่วมกันทั้งหน้าเว็บและ Worker (มีเทสต์)
│  └─ src/
│     ├─ budget.rs       เงินคงเหลือ, พยากรณ์วันเงินหมด, งบต่อวัน, สถิติ, ส่งออก CSV
│     ├─ brain.rs        AI/สถิติพฤติกรรม, สอบย้อนหลัง, Monte Carlo, พยากรณ์รายสัปดาห์
│     ├─ cash.rs, plan.rs กระแสเงินสดรายวันถึงวันเป้าหมาย, หนี้สิน, บิล/รายรับประจำ
│     ├─ payday.rs, coach.rs แผนแบ่งเงินวันเงินเดือนออกและคำแนะนำลดรายจ่าย
│     ├─ discipline.rs   งบรายเดือน/รายหมวด, สตรีค, เป้าออม, พักก่อนซื้อ, ชาเลนจ์
│     ├─ category.rs     หมวดรายรับ/รายจ่าย (ชื่อ 2 ภาษา, สี, ไอคอน)
│     └─ agent.rs, ask.rs, lookup.rs, meals.rs, payee.rs, quick.rs, routine.rs
├─ frontend/             หน้าเว็บ Leptos (WASM)
│  ├─ index.html, style.css
│  ├─ public/            sw.js, _headers, manifest, ไอคอนแอป, themes/pokemon/*
│  └─ src/
│     ├─ app.rs, state.rs โครงแอป, ล็อกอิน/ล็อกเอาต์, สถานะ/แคช, คิววินัย
│     ├─ api.rs          PKCE Auth, คิวออฟไลน์, เรียก /api/* พร้อม timeout
│     ├─ cast.rs, mascot.rs, skin.rs, sky.rs, pack.rs, orb.rs, scroll.rs ตัวละคร สกิน ธีม และท้องฟ้า
│     ├─ i18n.rs, fonts.rs, img.rs, icons.rs, lines.rs, smart.rs, vital.rs
│     └─ pages/          home, add, stats, history, settings, shop, scan, recurring,
│                        loans, discipline, savings, wishlist, owl, ask
├─ worker/               Cloudflare Worker (API)
│  ├─ wrangler.toml      ⚠️ ใส่ค่า Supabase ตรงนี้
│  └─ src/               lib.rs, supa.rs, context.rs, ask.rs, tools.rs, shop.rs, brain.rs, cron.rs,
│                        push.rs, receipt.rs, meals.rs, avatar.rs, usage.rs, verify.rs, write.rs
└─ supabase/             schema.sql + 002_features.sql ถึง 009_theme_shop.sql (RLS + RPC)
```

---

## 1) ติดตั้งเครื่องมือ (ครั้งเดียว)

```bash
# Rust: https://rustup.rs
rustup target add wasm32-unknown-unknown
cargo install trunk
# Node.js 20+ สำหรับ wrangler (CLI ของ Cloudflare)
npm install -g wrangler
```

## 2) ตั้งค่า Supabase

1. สร้างโปรเจกต์ที่ <https://supabase.com/dashboard>
2. **SQL Editor** → New query → รัน `supabase/schema.sql` ก่อน แล้วรัน `supabase/002_features.sql` ถึง `supabase/009_theme_shop.sql` ตามลำดับเลขไฟล์
3. *(ทางเลือก: ร้านค้าธีม Pokémon)* สร้างโค้ดปลดล็อกใน **SQL Editor** (เก็บเฉพาะ SHA-256 hash ไม่มีโค้ดดิบใน repo):
   ```sql
   -- โค้ดใช้ได้ 1 คน (Single-use)
   select public.create_theme_code('POKE-VIP-001', 'pokemon', 1, 'แจกเพื่อนคนที่ 1');

   -- โค้ดโปรโมใช้ซ้ำได้ 100 คน (Multi-use) + วันหมดอายุ
   select public.create_theme_code('PIKACHU-LAUNCH', 'pokemon', 100, 'โปรโมเปิดตัว', now() + interval '30 days');
   ```
   หรือตั้ง secret สำรองบน Cloudflare Worker: `npx wrangler secret put POKEMON_REDEEM_CODE` (รองรับหลายโค้ดคั่นด้วย `,`)
4. **Project Settings → API** จดค่า `Project URL` และ `anon public key`
5. เปิดล็อกอิน Google:
   1. ไปที่ <https://console.cloud.google.com> → APIs & Services → Credentials → **Create OAuth client ID** → Web application
   2. ช่อง *Authorized redirect URIs* ใส่ `https://<PROJECT-REF>.supabase.co/auth/v1/callback`
   3. คัดลอก Client ID / Client Secret ไปใส่ที่ Supabase **Authentication → Sign In / Providers → Google** แล้วเปิดใช้
6. **Authentication → URL Configuration**
   - *Site URL*: ลิงก์ Worker ของคุณ เช่น `https://piggynote.<ชื่อคุณ>.workers.dev`
   - *Redirect URLs*: เพิ่มลิงก์ข้างบน และ `http://localhost:8787/` (ไว้ทดสอบในเครื่อง)

## 3) ใส่ค่าใน `worker/wrangler.toml`

```toml
[vars]
SUPABASE_URL = "https://<PROJECT-REF>.supabase.co"
SUPABASE_ANON_KEY = "eyJhbGciOi..."
```

anon key เป็นคีย์สาธารณะ ใส่ในไฟล์ได้ (ข้อมูลถูกป้องกันด้วย RLS) — **ห้ามใส่ service_role key เด็ดขาด**

## 4) รันในเครื่อง

```bash
# เทสต์และตรวจ clippy ทั้ง workspace
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# build หน้าเว็บ (ได้ไฟล์ที่ frontend/dist)
cd frontend && trunk build && cd ..

# รัน Worker + หน้าเว็บที่ http://localhost:8787
cd worker && npx wrangler dev
```

ระหว่างแก้หน้าเว็บ เปิดอีกหน้าต่างแล้วรัน `trunk watch` ใน `frontend/` ไฟล์จะ build ใหม่อัตโนมัติ

## 5) ขึ้นเว็บจริง

```bash
cd frontend && trunk build --release && cd ..
cd worker && npx wrangler login && npx wrangler deploy
```

ได้ลิงก์ `https://piggynote.<ชื่อคุณ>.workers.dev` (ผูกโดเมนตัวเองได้ใน Cloudflare Dashboard)
อย่าลืมเอาลิงก์นี้ไปใส่ใน Supabase ข้อ 2.6

## 6) ติดตั้งลง iPhone

1. เปิดลิงก์ด้วย **Safari**
2. กดปุ่มแชร์ → **เพิ่มไปยังหน้าจอโฮม** (Add to Home Screen)
3. เปิดจากไอคอนหมูชมพู แล้วล็อกอิน Google **ในแอปที่เปิดจากหน้าจอโฮม**
   (Safari กับแอปหน้าจอโฮมเก็บการล็อกอินแยกกัน)

---

## ฟีเจอร์

- **พอใช้ถึงวันไหน & สมองหมู** — พยากรณ์กระแสเงินสดจากประวัติจริง, backtest, Monte Carlo, และแยกเงินเก็บในกระปุก/หนี้สิน/บิลล่วงหน้า
- **วันเป้าหมาย & แบ่งเงินวันเงินเดือนออก** — คำนวณงบต่อวันถึงวันเงินเข้า และแนะนำหยอดกระปุกอัตโนมัติโดยไม่ชนบิลใกล้ตัว
- **งบรายเดือน & รายหมวด** — ตั้งงบต่อวัน, งบต่อเดือน และงบเฉพาะหมวด พร้อมสตรีค "ไม่ได้ใช้เงิน" และชาเลนจ์รายสัปดาห์
- **สแกนสลิป/ใบเสร็จ & AI ผู้ช่วย (แม่หมอเหมียว)** — อ่านสลิปโอนเงิน/ใบเสร็จ, ตรวจรายการซ้ำ, จัดมื้อประหยัดจากแคตตาล็อก, สรุปเดือน, และม้วนคัมภีร์รายสัปดาห์
- **รายการประจำ / ยืม-ให้ยืม / เป้าออม / พักก่อนซื้อ** — จัดการบิลประจำ, หนี้สิน, หยอด-ถอนกระปุก, และจำลองผลกระทบก่อนซื้อของอยากได้
- **แจ้งเตือน Web Push & ทำงานออฟไลน์** — เตือนจดรายจ่ายอัตโนมัติ และจดรายการแบบออฟไลน์แล้วซิงก์คิวเมื่อเน็ตกลับมา
- **สำรองและกู้คืนข้อมูล (JSON) & ส่งออก CSV** — สำรอง/นำเข้าไฟล์ JSON (ป้องกันซ้ำ) และส่งออก CSV รองรับภาษาไทยใน Excel/Numbers
- **ตั้งชื่อเพื่อน & ร้านค้า/คลังธีม** — ใช้ `@` เรียกเพื่อนในแชต, รองรับธีมสว่าง/มืดอัตโนมัติ, เลือกฟอนต์ไทย/อังกฤษแยกกัน และปลดล็อกธีม **Pokémon Storybook Edition** ด้วยโค้ด

## API (Worker)

ทุกเส้นยกเว้น `/api/config` และ `/api/rum` ต้องส่ง `Authorization: Bearer <access_token จาก Supabase>`

| Method | Path | ทำอะไร |
|---|---|---|
| GET | `/api/config` | ค่า Supabase สาธารณะสำหรับหน้าเว็บ |
| GET / PUT | `/api/profile` | อ่าน / บันทึกโปรไฟล์และการตั้งค่า |
| GET / POST | `/api/shop/inventory`, `/api/shop/redeem` | ดูคลังธีมที่ปลดล็อก และกรอกโค้ดปลดล็อกธีมฝั่งเซิร์ฟเวอร์ |
| GET / POST | `/api/transactions` | อ่านรายการทั้งหมด / เพิ่มรายการ |
| PUT / DELETE | `/api/transactions/:id` | แก้ไข / ลบรายการ |
| GET / POST / PATCH / DELETE | `/api/recurring`, `/api/recurring/:id` | จัดการรายรับ-รายจ่ายประจำ |
| GET / POST / PUT / PATCH / DELETE | `/api/loans`, `/api/loans/:id` | บันทึก แก้ไข และคืนเงินยืม-ให้ยืม |
| POST | `/api/receipts/parse` | อ่านสลิป/ใบเสร็จและตรวจรายการซ้ำ |
| POST | `/api/ask/*` | ถามแม่หมอเหมียว, จัดการคำพูดรายวัน, สรุปเดือน |
| GET / POST | `/api/brain/*` | ดึง / สร้างสรุปพยากรณ์รายสัปดาห์ |
| GET / POST | `/api/push/*` | ดึง VAPID key, สมัคร/ยกเลิก และทดสอบแจ้งเตือน Push |
| GET / PUT / DELETE | `/api/avatar`, `/api/payees`, `/api/all` | รูปโปรไฟล์, คู่โอนจากสลิป, และลบข้อมูลทั้งหมด |
