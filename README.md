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
│  └─ src/budget.rs      เงินคงเหลือ, พยากรณ์วันเงินหมด, งบต่อวัน, สถิติ
│  └─ src/category.rs    14 หมวดรายจ่าย + 4 หมวดรายรับ (ชื่อ 2 ภาษา, สี, ไอคอน)
├─ frontend/             หน้าเว็บ Leptos
│  ├─ index.html, style.css
│  ├─ public/            manifest + ไอคอนแอป
│  └─ src/
│     ├─ app.rs          โครงแอป, หน้าล็อกอิน, เมนูล่าง, ป๊อปอัป
│     ├─ api.rs          ล็อกอิน Google + เรียก /api/*
│     ├─ icons.rs        ไอคอนวาดมือทั้งหมด (SVG)
│     ├─ sketch.rs       กราฟ/แถบลายเส้นมือ
│     ├─ i18n.rs         ไทย/อังกฤษ, รูปแบบเงินและวันที่
│     └─ pages/          home, add, stats, history, settings
├─ worker/               Cloudflare Worker (API)
│  ├─ wrangler.toml      ⚠️ ใส่ค่า Supabase ตรงนี้
│  └─ src/lib.rs
└─ supabase/schema.sql   สร้างตาราง + Row Level Security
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
2. **SQL Editor** → New query → รัน `supabase/schema.sql` ก่อน แล้วรัน `supabase/002_features.sql` ถึง `supabase/006_ai_usage.sql` ตามลำดับเลขไฟล์
3. **Project Settings → API** จดค่า `Project URL` และ `anon public key`
4. เปิดล็อกอิน Google:
   1. ไปที่ <https://console.cloud.google.com> → APIs & Services → Credentials → **Create OAuth client ID** → Web application
   2. ช่อง *Authorized redirect URIs* ใส่ `https://<PROJECT-REF>.supabase.co/auth/v1/callback`
   3. คัดลอก Client ID / Client Secret ไปใส่ที่ Supabase **Authentication → Sign In / Providers → Google** แล้วเปิดใช้
5. **Authentication → URL Configuration**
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
# เทสต์ตรรกะคำนวณ
cargo test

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
อย่าลืมเอาลิงก์นี้ไปใส่ใน Supabase ข้อ 2.5

## 6) ติดตั้งลง iPhone

1. เปิดลิงก์ด้วย **Safari**
2. กดปุ่มแชร์ → **เพิ่มไปยังหน้าจอโฮม** (Add to Home Screen)
3. เปิดจากไอคอนหมูชมพู แล้วล็อกอิน Google **ในแอปที่เปิดจากหน้าจอโฮม**
   (Safari กับแอปหน้าจอโฮมเก็บการล็อกอินแยกกัน)

---

## ฟีเจอร์

- **พอใช้ถึงวันไหน** — คิดจากค่าเฉลี่ยรายจ่าย 14 วันล่าสุด (ถ้าเพิ่งเริ่มใช้ 3 วัน ก็เฉลี่ยจาก 3 วัน)
- **วันเป้าหมาย** (เช่นวันเงินเดือนออก) → บอกว่าใช้ได้วันละเท่าไหร่ และเตือนถ้าเงินจะหมดก่อน
- **งบต่อวัน** ตั้งเองได้ แสดงเป็นแถบความคืบหน้า + เส้นประบนกราฟ
- **งบรวมรายเดือน** เปิดหน้าวินัยการเงิน เลือกเดือน แล้วบันทึกงบเพื่อดูยอดใช้จริงและยอดที่เหลือ งบรายหมวดยังตั้งแยกได้ในหน้าเดียวกัน
- **จัดมื้อประหยัด** ในแชต ลองถาม “มี 100 บาท กินอะไรให้พอ 1 วัน” เพื่อดูมื้อเช้า กลางวัน เย็น พร้อมราคาที่พบจาก ALL Online และลิงก์สินค้า
- **ตั้งชื่อเพื่อน** จากเมนูในแชต แล้วใช้ `@` เรียกเพื่อนด้วยชื่อที่ตั้งไว้
- **สถิติ** 7 วัน / 30 วัน / ทั้งหมด: เฉลี่ยต่อวัน, กราฟรายวัน, ใช้กับหมวดไหน, ซื้ออะไรบ่อย, วันไหนในสัปดาห์ใช้เยอะ
- **จดเร็ว**: ปุ่ม +20/+50/+100/+500 และปุ่มลัดจากโน้ตที่เคยพิมพ์บ่อย
- **แก้ยอดเงิน** ได้ตลอดถ้าไม่ตรงกับเงินจริง (ประวัติเดิมไม่หาย)
- **ส่งออก CSV** เปิดใน Excel/Numbers ได้ รองรับภาษาไทย
- เปิดแอปแล้วเห็นข้อมูลทันทีจากแคชในเครื่อง แล้วค่อยซิงก์ของใหม่

## API (Worker)

ทุกเส้นยกเว้น `/api/config` ต้องส่ง `Authorization: Bearer <access_token จาก Supabase>`

| Method | Path | ทำอะไร |
|---|---|---|
| GET | `/api/config` | ค่า Supabase สาธารณะสำหรับหน้าเว็บ |
| GET / PUT | `/api/profile` | อ่าน / บันทึกการตั้งค่า |
| GET | `/api/transactions` | รายการทั้งหมด (ใหม่ → เก่า) |
| POST | `/api/transactions` | เพิ่มรายการ (ตรวจจำนวนเงิน หมวด โน้ต ก่อนบันทึก) |
| DELETE | `/api/transactions/:id` | ลบหนึ่งรายการ |
| DELETE | `/api/all` | ลบข้อมูลทั้งหมดของตัวเอง |
