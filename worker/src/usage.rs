//! นับ "พลังลูกแก้ว" = Neurons ของ Workers AI ที่ใช้ไปวันนี้
//!
//! Cloudflare ให้ฟรี 10,000 Neurons ต่อวัน (ทั้งบัญชี ไม่ใช่ต่อคน) รีเซ็ตตอน 00:00 UTC = 07:00 เวลาไทย
//! แต่ binding ของ Workers AI ไม่บอกยอดที่ใช้ไป → คำนวณเองจากจำนวน token ที่คำตอบรายงานมา
//! แล้วสะสมลงตาราง ai_usage (supabase/006_ai_usage.sql) ด้วย service role key
//! ถ้าโดนตัดจริง (รหัส 4006) จะตั้งยอดเป็นเต็มโควตาทันที กันตัวเลขประมาณคลาดเคลื่อน
//!
//! ลูกแก้วสำรอง: ถ้า Workers AI ใช้ไม่ได้ (โควตาหมด/ล่ม) `run` จะส่งคำขอเดิมไปเจ้าอื่นตามลำดับ
//! โมเดล Nemotron บน NVIDIA 4 ตัว (secret NVIDIA_API_KEY) → Google Gemini (secret GEMINI_API_KEY) — เจ้าไหนไม่ได้ตั้ง key ก็ข้าม
//! ทุกเจ้าใช้ทางเข้าแบบ OpenAI-compatible ข้อความ/รูปส่งได้ทั้งชุด
//! แล้วแปลงคำตอบกลับเป็นรูปแบบเดียวกับ Workers AI ({"response": ...}) → โค้ดที่เรียกไม่ต้องรู้ว่าใช้เจ้าไหน

use std::cell::{Cell, RefCell};

use serde_json::Value;
use worker::*;

use crate::supa::{bearer, error, json_response, Supa};

/// โควตาฟรีต่อวันของ Workers AI
pub const FREE_NEURONS: f64 = 10_000.0;
/// เพดานที่เราตั้งเอง: ใช้ถึงเท่านี้แล้วหยุดเรียก Workers AI ไปใช้ลูกแก้วสำรองแทน (ถ้ามี)
/// เผื่อไว้ 10% เพราะยอดเป็นค่าประมาณ — ถ้าปล่อยให้เกิน 10,000 Cloudflare เคยบล็อกต่อเกือบทั้งวันถัดไป
pub const SOFT_CAP: f64 = 9_000.0;

/// โควตาเรียก AI ต่อคน (กันบัญชีเดียวเผาโควตาทั้งระบบหรือถล่ม backup API)
const USER_AI_PER_MIN: u32 = 15;
const USER_AI_PER_DAY: u32 = 150;
const USER_PUSH_TEST_PER_MIN: u32 = 5;
const MAX_TRACKED_USERS: usize = 4096;

#[derive(Default, Clone, Copy)]
struct UserQuota {
    minute: u64,
    min_calls: u32,
    day: u64,
    day_calls: u32,
}

thread_local! {
    /// Neurons ที่ใช้แล้วแต่ยังไม่ได้บันทึกลงฐานข้อมูล: (วัน UTC, neurons) — กันยอดเมื่อวานปนวันใหม่ตอนข้ามเที่ยงคืน UTC
    static PENDING: RefCell<Option<(String, f64)>> = const { RefCell::new(None) };
    /// เจอ 3036 (โควตาหมดจริง) ระหว่างคำขอนี้: เก็บวัน UTC ที่เต็ม
    static FULL: RefCell<Option<String>> = const { RefCell::new(None) };
    /// จำกัดความถี่การเรียก AI ต่อผู้ใช้ (นับรวมทั้ง Workers AI และตัวสำรอง)
    static USER_AI_LIMIT: RefCell<std::collections::HashMap<String, UserQuota>> = RefCell::new(std::collections::HashMap::new());
    /// จำกัดความถี่ /api/push/test ต่อผู้ใช้
    static USER_PUSH_LIMIT: RefCell<std::collections::HashMap<String, (u64, u32)>> = RefCell::new(std::collections::HashMap::new());
    /// ลูกแก้วสำรองที่ตั้ง key ไว้ (เรียงตามลำดับที่จะลอง) — ตั้งจาก `init` ทุกคำขอ
    static BACKUPS: RefCell<Vec<(&'static Backup, String)>> = const { RefCell::new(Vec::new()) };
    /// Workers AI แจ้งว่าโควตาหมดเมื่อไหร่ (ms) → ข้ามไปใช้ตัวสำรองตรงๆ 30 นาที ไม่ต้องเสียเวลาโดนปฏิเสธซ้ำ
    /// (ไม่ข้ามทั้งวัน เพราะเคยเจอ Cloudflare กลับมาใช้ได้เองกลางวัน)
    static CF_EMPTY_AT: Cell<Option<f64>> = const { Cell::new(None) };
    /// ที่อ่านยอดใช้วันนี้ (Supabase url, service key) — ตั้งจาก `init`
    static STORE: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    /// ยอดวันนี้ที่อ่านจากฐานข้อมูลล่าสุด: (วัน UTC, เวลาที่อ่าน ms, neurons) — อ่านใหม่ทุก 1 นาที
    static USED_CACHE: RefCell<Option<(String, f64, f64)>> = const { RefCell::new(None) };
    /// ผลลองเรียก Workers AI จริงล่าสุดของหน้าลูกแก้ว: (เวลา ms, ใช้ได้ไหม) — จำไว้ 5 นาที
    static PROBE: Cell<Option<(f64, bool)>> = const { Cell::new(None) };
    /// ตัวสำรองที่เพิ่งโดนจำกัด (429) → พักไว้ถึงเวลานี้ (ms) แล้วค่อยลองใหม่
    static COOL_UNTIL: RefCell<Vec<(&'static str, f64)>> = const { RefCell::new(Vec::new()) };
    /// คิว cooldown ใหม่ที่รอบันทึกขึ้น Supabase ใน ctx.wait_until (แชร์ข้าม isolate)
    static PENDING_COOLDOWNS: RefCell<Vec<(&'static str, u32)>> = const { RefCell::new(Vec::new()) };
    /// เวลาล่าสุดที่ดึง shared cooldowns จาก Supabase (ms)
    static COOLDOWN_SYNC_AT: Cell<f64> = const { Cell::new(0.0) };
    /// ถ้า RPC/ตารางรอบ 8 ยังไม่ได้รัน (404) → ข้าม 10 นาที ไม่ยิงซ้ำทุกคำขอ
    static SHARED_LIMIT_MISSING_AT: Cell<Option<f64>> = const { Cell::new(None) };
    static COOLDOWN_MISSING_AT: Cell<Option<f64>> = const { Cell::new(None) };
}

fn check_user_limit_at(uid: &str, now_ms: u64) -> bool {
    let minute = now_ms / 60_000;
    let day = now_ms / 86_400_000;
    USER_AI_LIMIT.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() >= MAX_TRACKED_USERS && !map.contains_key(uid) {
            map.retain(|_, q| q.day == day);
            if map.len() >= MAX_TRACKED_USERS {
                map.clear();
            }
        }
        let q = map.entry(uid.to_string()).or_default();
        if q.minute != minute {
            q.minute = minute;
            q.min_calls = 0;
        }
        if q.day != day {
            q.day = day;
            q.day_calls = 0;
        }
        if q.min_calls >= USER_AI_PER_MIN || q.day_calls >= USER_AI_PER_DAY {
            return false;
        }
        q.min_calls += 1;
        q.day_calls += 1;
        true
    })
}

/// ตรวจโควต้าเรียก AI รายผู้ใช้ใน isolate (15 ครั้ง/นาที และ 150 ครั้ง/วัน UTC)
pub fn check_user_limit(uid: &str) -> bool {
    check_user_limit_at(uid, Date::now().as_millis())
}

/// ตรวจโควต้าเรียก AI รายผู้ใช้แบบข้าม isolate (L1 ใน isolate ก่อน แล้วเช็กยอดรายวันกลางใน Supabase)
/// ถ้าฐานข้อมูลยังไม่ได้รัน 008_backend_hardening.sql หรือช้ากว่า 3 วิ → fallback ไปใช้ L1 โดยไม่ทำให้แชตล่ม
pub async fn check_user_limit_shared(uid: &str) -> bool {
    if !check_user_limit(uid) {
        return false;
    }
    let now = Date::now().as_millis() as f64;
    if SHARED_LIMIT_MISSING_AT.with(Cell::get).is_some_and(|at| now - at < 10.0 * 60_000.0) {
        return true;
    }
    let Some((url, key)) = STORE.with(|s| s.borrow().clone()) else {
        return true;
    };
    let s = Supa { url: url.clone(), anon: key.clone() };
    let rpc = format!("{url}/rest/v1/rpc/check_rate_limit");
    let body = serde_json::json!({
        "p_key": format!("ai_day:{uid}:{}", today_utc()),
        "p_window_secs": 86_400,
        "p_limit": USER_AI_PER_DAY,
    });
    match s.raw_timeout(Method::Post, &rpc, &key, &key, Some(body.to_string()), None, 3).await {
        Ok((200..=299, text)) => serde_json::from_str::<bool>(text.trim()).unwrap_or(true),
        Ok((404, _)) => {
            SHARED_LIMIT_MISSING_AT.with(|c| c.set(Some(now)));
            true
        }
        _ => true,
    }
}

fn check_push_test_limit_at(uid: &str, now_ms: u64) -> bool {
    let minute = now_ms / 60_000;
    USER_PUSH_LIMIT.with(|cell| {
        let mut map = cell.borrow_mut();
        if map.len() >= MAX_TRACKED_USERS && !map.contains_key(uid) {
            map.retain(|_, (m, _)| *m == minute);
            if map.len() >= MAX_TRACKED_USERS {
                map.clear();
            }
        }
        let entry = map.entry(uid.to_string()).or_insert((minute, 0));
        if entry.0 != minute {
            *entry = (minute, 0);
        }
        if entry.1 >= USER_PUSH_TEST_PER_MIN {
            return false;
        }
        entry.1 += 1;
        true
    })
}

/// ตรวจความถี่การกดทดสอบแจ้งเตือนรายผู้ใช้ (สูงสุด 5 ครั้ง/นาที)
pub fn check_push_test_limit(uid: &str) -> bool {
    check_push_test_limit_at(uid, Date::now().as_millis())
}

fn add_pending(day: &str, delta: f64) {
    if !(delta.is_finite() && delta > 0.0) {
        return;
    }
    PENDING.with(|p| {
        let mut cur = p.borrow_mut();
        match cur.as_mut() {
            Some((d, n)) if d == day => *n += delta,
            Some((d, _)) if d.as_str() > day => {}
            _ => *cur = Some((day.to_string(), delta)),
        }
    });
}

fn pending_for(day: &str) -> f64 {
    PENDING.with(|p| match p.borrow().as_ref() {
        Some((d, n)) if d == day => *n,
        _ => 0.0,
    })
}

/// ลูกแก้วสำรองหนึ่งเจ้า: ทุกเจ้าใช้ทางเข้าแบบ OpenAI-compatible (/chat/completions) เหมือนกัน
pub struct Backup {
    /// ชื่อสั้นที่ส่งกลับไปให้แอป/log
    pub name: &'static str,
    /// ชื่อ secret ที่เก็บ key (ตั้งด้วย `npx wrangler secret put <ชื่อ>`)
    pub secret: &'static str,
    url: &'static str,
    model: &'static str,
    /// ช่วยให้โมเดล "คิดก่อนตอบ" แบบไหน
    think: Think,
    /// อ่านรูปได้ไหม (คำขอที่แนบรูป เช่น อ่านสลิป จะข้ามโมเดลที่อ่านรูปไม่ได้)
    vision: bool,
}

#[derive(Clone, Copy)]
enum Think {
    /// Gemini: นับ token ที่คิดรวมใน max_tokens → เผื่อเพิ่ม และตั้ง reasoning_effort
    Gemini,
    /// NVIDIA Nemotron: ปิดการคิด (เร็วกว่า และคำตอบไม่ปน reasoning)
    NoThinking,
    /// ไม่ส่งพารามิเตอร์การคิด (ใช้ค่าเริ่มต้นของโมเดล) แต่เผื่อ token ไว้ 1,024 เผื่อโมเดลคิดเอง
    Default,
    /// Groq gpt-oss: คิดน้อย (reasoning_effort) และเผื่อ token ให้ส่วนที่คิดแค่ 1,024
    /// (Groq นับ max_tokens รวมในเพดาน 8K token/นาที — เผื่อมากไปจะโดนปฏิเสธง่าย)
    Groq,
}

/// ลำดับการลองเมื่อ Workers AI ใช้ไม่ได้ (วนจากบนลงล่างทุกคำขอ ตัวที่ใช้ไม่ได้จะถูกพักแล้วข้าม)
/// ลำดับตามที่เจ้าของแอปเลือก (18 พ.ย. 2026): Cloudflare → Gemini → NVIDIA
/// เอาออกแล้ว: Mistral Large และ GLM Flash บน NVIDIA (ค้างเกิน 25 วิแทบทุกครั้ง), Gemini Flash (gemini-flash-latest ตอบ 503 บ่อย 18 พ.ย.), GLM Flash ของ Z.ai (key ได้ 401 ทุกตัว 18 พ.ย.), Gemma 4 31B (ค้างเกิน 25 วิ ทั้งข้อความและรูป 18 พ.ย.)
/// พอ Workers AI รีเซ็ต (07:00 ไทย) ก็กลับไปใช้ Workers AI เป็นหลักเอง
pub const BACKUPS_ORDER: [Backup; 9] = [
    // ① Gemini 4 Hydrogen (ออก 12 พ.ย. 2026 แทน 3.8 Flash) · อ่านรูปได้ · บังคับคิดน้อย (low)
    //   key ฟรีตอบช้า (ข้อความ ~23 วิ รูป ~10 วิ เมื่อ 18 พ.ย.) — เกิน 25 วิ/ล่ม → พัก 10 นาที แล้วไป NVIDIA เอง
    Backup { name: "gemini-hydrogen", secret: "GEMINI_API_KEY", url: GEMINI_URL, model: "gemini-4-hydrogen", think: Think::Gemini, vision: true },
    // ② NVIDIA (เร็ว ~0.5-1 วิ)
    // อ่านรูปได้ · ข้อความ ~0.5 วิ รูป ~0.9 วิ
    Backup { name: "nemotron-vl", secret: "NVIDIA_API_KEY", url: NVIDIA_URL, model: "nvidia/nemotron-3.5-super-vl-120b-a12b", think: Think::NoThinking, vision: true },
    // ตัวใหญ่สุด (ภาษาดีสุด) · ~1-3 วิ
    Backup { name: "nemotron-ultra", secret: "NVIDIA_API_KEY", url: NVIDIA_URL, model: "nvidia/nemotron-3-ultra-550b-a55b", think: Think::NoThinking, vision: false },
    // ตัวกลาง · ~0.4-0.6 วิ
    Backup { name: "nemotron-lightning", secret: "NVIDIA_API_KEY", url: NVIDIA_URL, model: "nvidia/nemotron-3.5-lightning-30b-a3b", think: Think::NoThinking, vision: false },
    // ตัวเล็กสุด · ~0.3-0.5 วิ
    Backup { name: "nemotron-bolt", secret: "NVIDIA_API_KEY", url: NVIDIA_URL, model: "nvidia/nemotron-3.5-bolt-e4b", think: Think::NoThinking, vision: false },
    // ③ Groq (ฟรีถาวร ไม่เอาข้อมูลไปเทรน เร็วมาก) · จำกัดรุ่นละ 30 ครั้ง/นาที 1,000 ครั้ง/วัน และ 8K token/นาที
    //   ผู้ใช้ที่จดไว้เยอะ คำขอเดียวอาจเกิน 8K → Groq ปฏิเสธ (413/429) → พักแล้วไปตัวถัดไปเอง
    Backup { name: "groq-gpt-oss", secret: "GROQ_API_KEY", url: GROQ_URL, model: "openai/gpt-oss-120b", think: Think::Groq, vision: false },
    Backup { name: "groq-qwen", secret: "GROQ_API_KEY", url: GROQ_URL, model: "qwen/qwen3.8-27b", think: Think::Default, vision: false },
    // ④ OpenRouter — ใช้เฉพาะตัวฟรี: "openrouter/free" สุ่มเลือกโมเดลราคา $0 ที่เปิดอยู่ตอนนั้นให้เอง (รับรูปได้)
    //   ไม่ระบุชื่อรุ่นตายตัว เพราะรายชื่อรุ่นฟรีเปลี่ยนทุกสัปดาห์ · จำกัด 20 ครั้ง/นาที และ 50 ครั้ง/วัน (ทั้งบัญชี)
    Backup { name: "openrouter-free", secret: "OPENROUTER_API_KEY", url: OPENROUTER_URL, model: "openrouter/free", think: Think::Default, vision: true },
    // ⑤ Gemma 4 (โมเดลเปิดของ Google) — ใช้ key Gemini เดิม ไม่ต้องสมัครเพิ่ม · อ่านรูปได้
    Backup { name: "gemma-26b", secret: "GEMINI_API_KEY", url: GEMINI_URL, model: "gemma-4-26b-a4b-it", think: Think::Default, vision: true },
];
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";
const NVIDIA_URL: &str = "https://integrate.api.nvidia.com/v1/chat/completions";
const GROQ_URL: &str = "https://api.groq.com/openai/v1/chat/completions";
const OPENROUTER_URL: &str = "https://openrouter.ai/api/v1/chat/completions";

/// คำขอนี้แนบรูปไหม (มี image_url อยู่ใน messages)
fn has_image(input: &Value) -> bool {
    input.get("messages").and_then(Value::as_array).is_some_and(|ms| {
        ms.iter().any(|m| m.get("content").and_then(Value::as_array).is_some_and(|c| c.iter().any(|p| p.get("type").and_then(Value::as_str) == Some("image_url"))))
    })
}

/// เรียกตอนเริ่มทุกคำขอ/ทุกงานตั้งเวลา: อ่าน key ของตัวสำรองจาก secret (เจ้าไหนไม่มี key ก็ข้ามไป)
pub fn init(env: &Env) {
    let list: Vec<(&'static Backup, String)> =
        BACKUPS_ORDER.iter().filter_map(|b| crate::cron::secret(env, b.secret).map(|k| (b, k))).collect();
    BACKUPS.with(|v| *v.borrow_mut() = list);
    let store = crate::cron::secret(env, "SUPABASE_SERVICE_ROLE_KEY").and_then(|k| Supa::from_env(env).ok().map(|s| (s.url, k)));
    STORE.with(|s| *s.borrow_mut() = store);
}

/// ยอด Neurons ที่ใช้ไปวันนี้ (ทั้งบัญชี) = ที่บันทึกในฐานข้อมูล + ที่ยังค้างในคำขอนี้
/// อ่านฐานข้อมูลไม่เกินนาทีละครั้ง · อ่านไม่ได้ (ยังไม่ตั้งค่า/ฐานข้อมูลล่ม) = None → ไม่ใช้เพดาน
async fn used_today() -> Option<f64> {
    let today = today_utc();
    let now = Date::now().as_millis() as f64;
    let cached = USED_CACHE.with(|c| c.borrow().clone()).filter(|(d, at, _)| *d == today && now - at < 120_000.0);
    let stored = match cached {
        Some((_, _, n)) => n,
        None => {
            let (url, key) = STORE.with(|s| s.borrow().clone())?;
            let s = Supa { url: url.clone(), anon: key.clone() };
            let q = format!("{url}/rest/v1/ai_usage?select=neurons&day=eq.{today}");
            let (st, body) = s.raw(Method::Get, &q, &key, &key, None, None).await.ok()?;
            if !(200..300).contains(&st) {
                return None;
            }
            let rows: Vec<Value> = serde_json::from_str(&body).ok()?;
            let n = rows.first().and_then(|r| r.get("neurons")).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
            USED_CACHE.with(|c| *c.borrow_mut() = Some((today.clone(), now, n)));
            n
        }
    };
    Some(stored + pending_for(&today))
}

/// ชื่อ provider ที่รู้จักสำหรับแชร์ cooldown ข้าม isolate
fn known_provider_name(name: &str) -> Option<&'static str> {
    if name == "cloudflare" {
        return Some("cloudflare");
    }
    BACKUPS_ORDER.iter().find(|b| b.name == name).map(|b| b.name)
}

fn parse_cooldown_rows(body: &str, now_ms: f64) -> Vec<(&'static str, f64)> {
    let Ok(rows) = serde_json::from_str::<Vec<Value>>(body) else { return Vec::new() };
    let mut out = Vec::new();
    for r in rows {
        let Some(name) = r.get("provider").and_then(Value::as_str).and_then(known_provider_name) else {
            continue;
        };
        let Some(ts) = r.get("until_at").and_then(Value::as_str) else { continue };
        let Ok(dt) = chrono::DateTime::parse_from_rfc3339(ts) else { continue };
        let until_ms = dt.timestamp_millis() as f64;
        if until_ms > now_ms {
            out.push((name, until_ms));
        }
    }
    out
}

fn queue_cooldown(provider: &'static str, secs: u32) {
    PENDING_COOLDOWNS.with(|cell| {
        let mut q = cell.borrow_mut();
        if let Some((_, existing)) = q.iter_mut().find(|(p, _)| *p == provider) {
            if secs > *existing {
                *existing = secs;
            }
        } else {
            q.push((provider, secs));
        }
    });
}

/// ดึง cooldown ของผู้ให้บริการ AI ที่ isolate อื่นเพิ่งพักไว้ (เช็กไม่เกินนาทีละครั้ง, timeout 2 วิ)
async fn sync_shared_cooldowns() {
    let now = Date::now().as_millis() as f64;
    if COOLDOWN_MISSING_AT.with(Cell::get).is_some_and(|at| now - at < 10.0 * 60_000.0) {
        return;
    }
    if now - COOLDOWN_SYNC_AT.with(Cell::get) < 60_000.0 {
        return;
    }
    let Some((url, key)) = STORE.with(|s| s.borrow().clone()) else { return };
    COOLDOWN_SYNC_AT.with(|c| c.set(now));
    let s = Supa { url: url.clone(), anon: key.clone() };
    let q = format!("{url}/rest/v1/ai_cooldowns?select=provider,until_at");
    match s.raw_timeout(Method::Get, &q, &key, &key, None, None, 2).await {
        Ok((200..=299, body)) => {
            let entries = parse_cooldown_rows(&body, now);
            for (name, until_ms) in entries {
                if name == "cloudflare" {
                    let synthetic_at = until_ms - 30.0 * 60_000.0;
                    CF_EMPTY_AT.with(|c| {
                        if c.get().is_none_or(|cur| synthetic_at > cur) {
                            c.set(Some(synthetic_at));
                        }
                    });
                } else {
                    COOL_UNTIL.with(|c| {
                        let mut v = c.borrow_mut();
                        if let Some((_, cur)) = v.iter_mut().find(|(n, _)| *n == name) {
                            if until_ms > *cur {
                                *cur = until_ms;
                            }
                        } else {
                            v.push((name, until_ms));
                        }
                    });
                }
            }
        }
        Ok((404, _)) => {
            COOLDOWN_MISSING_AT.with(|c| c.set(Some(now)));
        }
        _ => {}
    }
}

/// มีลูกแก้วสำรองพร้อมใช้อย่างน้อยหนึ่งเจ้าไหม
pub fn has_backup() -> bool {
    BACKUPS.with(|v| !v.borrow().is_empty())
}

/// อุ่นแคชยอดใช้วันนี้ + shared cooldowns ล่วงหน้า (เรียกขนานกับ auth/gather ก่อนส่งเข้า AI)
pub async fn warm_used_today() {
    if has_backup() {
        let (_, _) = futures_util::future::join(
            async {
                if !cf_known_empty() {
                    let _ = used_today().await;
                }
            },
            sync_shared_cooldowns(),
        )
        .await;
    }
}

/// เหลือโควตา Neurons พอสำหรับงานพื้นหลัง (เช่น Living AI) ไหม — กันไม่ให้แย่งโควตาแชต/สแกนสลิป
pub async fn has_headroom(ratio: f64) -> bool {
    let cap = SOFT_CAP * ratio.clamp(0.1, 1.0);
    if used_today().await.is_some_and(|n| n >= cap) {
        return false;
    }
    !cf_known_empty() || has_backup()
}

/// มียอดค้าง ธงเต็มโควตา หรือ cooldown ที่รอ flush ลงฐานข้อมูลไหม
pub fn has_pending() -> bool {
    pending_for(&today_utc()) > 0.0
        || FULL.with(|f| f.borrow().is_some())
        || PENDING_COOLDOWNS.with(|c| !c.borrow().is_empty())
}

/// (neurons ต่อ 1 ล้าน token ขาเข้า, ขาออก) — ตามตารางราคา Workers AI
fn rates(model: &str) -> (f64, f64) {
    if model.contains("gpt-oss-120b") {
        (31_818.0, 68_182.0)
    } else if model.contains("gpt-oss-20b") {
        (18_182.0, 27_273.0)
    } else {
        // llama-4-scout (โมเดลอื่นในแอปนี้ไม่มี) — ใช้ราคานี้เป็นค่าเริ่มต้น
        (24_545.0, 77_273.0)
    }
}

/// คำนวณ Neurons จากฟิลด์ usage ในคำตอบของ AI (ไม่มี usage = 0)
pub fn neurons(model: &str, out: &Value) -> f64 {
    let u = out.get("usage");
    let tok = |a: &str, b: &str| {
        u.and_then(|u| u.get(a).or_else(|| u.get(b))).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0)
    };
    let (rin, rout) = rates(model);
    (tok("prompt_tokens", "input_tokens") * rin + tok("completion_tokens", "output_tokens") * rout) / 1_000_000.0
}

/// ประมาณ Neurons ของคำขอที่แนบรูป "ก่อน" ได้คำตอบจริง — ใช้ตอนคำขอ Workers AI ถูกทิ้งกลางทาง
/// จาก hedged race (ตัวสำรองตอบไวกว่า) เพราะคำขอที่ยิงออกไปแล้ว Cloudflare คิดบิลเสมอ
/// นับหยาบๆ: รูปละ ~2,000 token (ตั้งสูงไว้เพราะนับเกินปลอดภัยกว่านับขาด) + ข้อความ ~4 ตัวอักษร/token + max_tokens ขาออก
fn vision_neurons_estimate(model: &str, input: &Value) -> f64 {
    let mut images = 0usize;
    let mut text_len = 0usize;
    if let Some(ms) = input.get("messages").and_then(Value::as_array) {
        for m in ms {
            match m.get("content").and_then(Value::as_array) {
                Some(parts) => {
                    for p in parts {
                        match p.get("type").and_then(Value::as_str) {
                            Some("image_url") => images += 1,
                            Some("text") => text_len += p.get("text").and_then(Value::as_str).map(|s| s.len()).unwrap_or(0),
                            _ => text_len += p.to_string().len(),
                        }
                    }
                }
                None => text_len += m.get("content").and_then(Value::as_str).map(|s| s.len()).unwrap_or(0),
            }
        }
    }
    let (rin, rout) = rates(model);
    let out = input.get("max_tokens").and_then(Value::as_f64).filter(|n| *n > 0.0).unwrap_or(256.0);
    let in_tokens = 2_000.0 * images as f64 + text_len as f64 / 4.0;
    (in_tokens * rin + out * rout) / 1_000_000.0
}

/// เรียก AI พร้อมนับ Neurons — ใช้แทน ai.run ทุกจุด
/// ลำดับ: Workers AI ก่อน → ถ้าโควตาหมด/error และมี key สำรอง → ลูกแก้วสำรองตาม BACKUPS_ORDER
pub async fn run(ai: &Ai, model: &str, input: Value) -> Result<Value> {
    // งานที่เลือกตัวคิดลึก (gpt-oss) ของ Workers AI = งานคิดมาก → ตัวสำรองก็ใช้สายคิดลึก
    let deep = model.contains("gpt-oss");
    run_tier(ai, model, input, deep).await
}

fn record_cf_err(es: &str) {
    // 4006 / 3036 = ใช้โควตาฟรีรายวันของ Workers AI หมดแล้ว (Cloudflare ใช้ทั้งสองรหัส)
    if is_quota(es) {
        // ตั้งยอดเป็น "เต็ม" เฉพาะรหัส 3036 (โควตาหมดจริงตามเอกสาร Cloudflare)
        // 4006 ไม่มีในเอกสาร → พักไว้ 30 นาที ไม่ตั้งยอดเต็ม
        if is_hard_quota(es) {
            let day = today_utc();
            FULL.with(|f| *f.borrow_mut() = Some(day));
        }
        CF_EMPTY_AT.with(|c| c.set(Some(Date::now().as_millis() as f64)));
        queue_cooldown("cloudflare", 1800);
    }
}

fn cf_text_timeout_for(deep: bool) -> u64 {
    if deep { CF_TEXT_DEEP_TIMEOUT_SECS } else { CF_TEXT_FAST_TIMEOUT_SECS }
}

async fn cf_run_timeout(ai: &Ai, model: &str, input: Value, timeout_secs: u64) -> Result<Value> {
    let send = Box::pin(ai.run(model, input));
    let limit = Box::pin(Delay::from(std::time::Duration::from_secs(timeout_secs)));
    match futures_util::future::select(send, limit).await {
        futures_util::future::Either::Left((r, _)) => r,
        futures_util::future::Either::Right(_) => {
            console_error!("workers ai {model} timeout ({timeout_secs}s)");
            Err(Error::RustError(format!("workers ai {model}: timeout")))
        }
    }
}

fn log_ai_call(provider: &str, deep: bool, vision: bool, fallback: bool, ok: bool, start_ms: u64) {
    let ms = Date::now().as_millis().saturating_sub(start_ms);
    crate::supa::log_event(
        "ai_call",
        serde_json::json!({
            "provider": provider,
            "tier": if deep { "deep" } else { "fast" },
            "vision": vision,
            "fallback": fallback,
            "ok": ok,
            "ms": ms,
        }),
    );
}

/// เหมือน run แต่บอกเองว่าเป็นคำถามซับซ้อนไหม (แชตใช้ตัวนี้ — ตัดสินจากคำถามของผู้ใช้)
/// deep = true → ตัวสำรองเรียงตาม DEEP_ORDER (Gemini คิดนานก่อน) · false → FAST_ORDER (ตัวตอบไวก่อน)
pub async fn run_tier(ai: &Ai, model: &str, input: Value, deep: bool) -> Result<Value> {
    let start_ms = Date::now().as_millis();
    let image = has_image(&input);
    if has_backup() {
        sync_shared_cooldowns().await;
        // เพิ่งรู้ว่าโควตาหมด → ไปตัวสำรองเลย (ประหยัดเวลารอคำปฏิเสธ)
        if cf_known_empty() {
            let res = backup(&input, deep).await;
            log_ai_call("backup", deep, image, true, res.is_ok(), start_ms);
            return res;
        }
        // ใช้ใกล้ครบโควตาฟรีแล้ว → หยุดก่อนเกิน (ไม่มีตัวสำรองก็ใช้ Workers AI ต่อจนหมดจริง)
        if used_today().await.is_some_and(|n| n >= SOFT_CAP) {
            let res = backup(&input, deep).await;
            log_ai_call("backup", deep, image, true, res.is_ok(), start_ms);
            return res;
        }
    }
    if image {
        if has_backup() {
            let cf_input = input.clone();
            let bk_input = input.clone();
            let cf = Box::pin(cf_run_timeout(ai, model, cf_input, CF_VISION_TIMEOUT_SECS));
            let hedged = Box::pin(async move {
                Delay::from(std::time::Duration::from_secs(VISION_HEDGE_SECS)).await;
                backup(&bk_input, false).await
            });
            return match futures_util::future::select(cf, hedged).await {
                futures_util::future::Either::Left((Ok(v), _)) => {
                    add_pending(&today_utc(), neurons(model, &v));
                    log_ai_call("cloudflare", deep, true, false, true, start_ms);
                    Ok(v)
                }
                futures_util::future::Either::Left((Err(e), hedged_fut)) => {
                    let es = e.to_string();
                    record_cf_err(&es);
                    let elapsed = Date::now().as_millis().saturating_sub(start_ms);
                    console_log!("workers ai vision failed ({es}) at {elapsed}ms, using backup");
                    // ถ้าเกินเวลา hedge แล้ว hedged_fut กำลังคุยกับตัวสำรองอยู่แล้ว → รอตัวเดิมต่อเลย ไม่ทิ้งแล้วเริ่มใหม่!
                    let bk_res = if elapsed >= VISION_HEDGE_SECS * 1000 {
                        hedged_fut.await
                    } else {
                        drop(hedged_fut);
                        backup(&input, false).await
                    };
                    if let Ok(v) = bk_res {
                        log_ai_call("backup", deep, true, true, true, start_ms);
                        return Ok(v);
                    }
                    log_ai_call("backup", deep, true, true, false, start_ms);
                    Err(e)
                }
                futures_util::future::Either::Right((Ok(v), _)) => {
                    console_log!("vision: workers ai slower than {VISION_HEDGE_SECS}s, used fast vision backup");
                    // คำขอ Workers AI ที่ยังค้างถูกทิ้ง → Cloudflare ยังคิดบิลอยู่ จึงต้องจองค่าประมาณไว้ด้วย
                    // ไม่งั้นยอดใช้วันนี้นับต่ำกว่าจริงและเพดาน SOFT_CAP รั่ว (ถ้าคำขอค้างพังเองภายหลัง = นับเกินเล็กน้อย ปลอดภัยกว่า)
                    add_pending(&today_utc(), vision_neurons_estimate(model, &input));
                    log_ai_call("backup_hedge", deep, true, true, true, start_ms);
                    Ok(v)
                }
                futures_util::future::Either::Right((Err(_), cf)) => {
                    let r = cf.await;
                    match &r {
                        Ok(v) => add_pending(&today_utc(), neurons(model, v)),
                        Err(e) => record_cf_err(&e.to_string()),
                    }
                    log_ai_call("cloudflare", deep, true, false, r.is_ok(), start_ms);
                    r
                }
            };
        }
        let r = cf_run_timeout(ai, model, input.clone(), CF_VISION_TIMEOUT_SECS).await;
        match &r {
            Ok(v) => add_pending(&today_utc(), neurons(model, v)),
            Err(e) => record_cf_err(&e.to_string()),
        }
        log_ai_call("cloudflare", deep, true, false, r.is_ok(), start_ms);
        return r;
    }
    let r: Result<Value> = cf_run_timeout(ai, model, input.clone(), cf_text_timeout_for(deep)).await;
    match &r {
        Ok(v) => {
            add_pending(&today_utc(), neurons(model, v));
            log_ai_call("cloudflare", deep, false, false, true, start_ms);
            return r;
        }
        // 4006 / 3036 = ใช้โควตาฟรีรายวันของ Workers AI หมดแล้ว (Cloudflare ใช้ทั้งสองรหัส)
        Err(e) if is_quota(&e.to_string()) => {
            record_cf_err(&e.to_string());
        }
        Err(_) => {}
    }
    // Workers AI ใช้ไม่ได้ (โควตาหมด, หมดเวลา หรือ error ชั่วคราว) → ลองตัวสำรองครั้งเดียว
    if has_backup() {
        let e = r.as_ref().err().map(|e| e.to_string()).unwrap_or_default();
        console_log!("workers ai failed ({e}), using backup");
        if let Ok(v) = backup(&input, deep).await {
            log_ai_call("backup", deep, false, true, true, start_ms);
            return Ok(v);
        }
        log_ai_call("backup", deep, false, true, false, start_ms);
    } else {
        log_ai_call("cloudflare", deep, false, false, false, start_ms);
    }
    r
}

/// เรียกตัวสำรองอ่านรูปโดยตรง (ใช้ขอความเห็นที่ 2 กรณี Workers AI ตอบกลับมาแต่อ่านยอดไม่ได้/JSON ขาด)
pub async fn run_vision_backup(input: Value) -> Result<Value> {
    let start_ms = Date::now().as_millis();
    sync_shared_cooldowns().await;
    let res = backup(&input, false).await;
    log_ai_call("backup_retry", false, true, true, res.is_ok(), start_ms);
    res
}

/// ดึงข้อความคำตอบออกจากโครงสร้างผลลัพธ์ของทั้ง Workers AI และ OpenAI-compatible backup พร้อมตัดแท็ก <think>/<thought>
pub fn extract_response_text(out: &Value) -> String {
    let raw = match out.get("response") {
        Some(Value::String(s)) => s.clone(),
        Some(v @ Value::Object(_)) | Some(v @ Value::Array(_)) => v.to_string(),
        _ => match out.pointer("/choices/0/message/content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => out.to_string(),
        },
    };
    let mut text = raw.as_str();
    for close in ["</think>", "</thought>"] {
        if let Some(i) = text.rfind(close) {
            text = &text[i + close.len()..];
        }
    }
    text.trim().to_string()
}

/// เพิ่งโดนแจ้งว่าโควตาหมดภายใน 30 นาทีนี้ไหม
fn cf_known_empty() -> bool {
    let now = Date::now().as_millis() as f64;
    CF_EMPTY_AT.with(Cell::get).is_some_and(|at| now - at < 30.0 * 60_000.0)
}

/// โควตาฟรีรายวันหมดจริง (รหัสที่ Cloudflare เขียนไว้ในเอกสาร)
fn is_hard_quota(e: &str) -> bool {
    e.contains("3036")
}

fn is_quota(e: &str) -> bool {
    e.contains("4006") || e.contains("3036") || e.contains("daily free allocation")
}

/// แปลงคำขอรูปแบบ Workers AI → รูปแบบ OpenAI-compatible ของตัวสำรอง
/// - messages ใช้ได้ตรงๆ (ข้อความ หรือ [text, image_url ที่เป็น data:image/...;base64])
/// - Gemini รุ่นใหม่ "คิดก่อนตอบ" และนับ token ที่คิดรวมใน max_tokens → เผื่อให้อีก 2,048 ไม่งั้นคำตอบจะว่าง
///   reasoning_effort ของ gpt-oss ("medium") ใช้ชื่อเดียวกัน ส่งต่อได้ ถ้าไม่ได้ตั้งไว้ใช้ "low" (เร็วและถูก)
/// - NVIDIA Nemotron: ปิดการคิดด้วย chat_template_kwargs.enable_thinking = false
fn backup_body(b: &Backup, input: &Value, effort: Option<&str>) -> Value {
    let max = input.get("max_tokens").and_then(Value::as_u64).unwrap_or(600);
    let mut body = serde_json::json!({
        "model": b.model,
        "messages": input.get("messages").cloned().unwrap_or(Value::Array(vec![])),
        "max_tokens": max,
    });
    if let Some(t) = input.get("temperature") {
        body["temperature"] = t.clone();
    }
    match b.think {
        Think::Gemini => {
            body["max_tokens"] = Value::from(max + 2048);
            // ไม่ได้ระบุ → "low" เสมอ (Gemini รุ่นใหม่คิดนานมากถ้าปล่อยค่าเริ่มต้น เกินเวลารอ 25 วิ)
            if let Some(e) = effort {
                body["reasoning_effort"] = Value::from(e);
            }
        }
        Think::NoThinking => body["chat_template_kwargs"] = serde_json::json!({ "enable_thinking": false }),
        Think::Default => body["max_tokens"] = Value::from(max + 1024),
        Think::Groq => {
            body["max_tokens"] = Value::from(max + 1024);
            if let Some(e) = effort {
                body["reasoning_effort"] = Value::from(e);
            }
        }
    }
    body
}

/// คำตอบ → {"response": ข้อความ, "usage": ..., "provider": ชื่อเจ้า}
/// (ตัด <think>…</think> ทิ้งเผื่อโมเดลยังคิดออกมาในเนื้อคำตอบ)
fn backup_reply(name: &str, out: &Value) -> Option<Value> {
    let raw = out.pointer("/choices/0/message/content").and_then(Value::as_str)?;
    // ตัดส่วน "คิดในใจ" ออก: <think>…</think> (Nemotron/GLM) และ <thought>…</thought> (Gemma)
    // มีแท็กเปิดแต่ไม่มีแท็กปิด = คิดยังไม่จบแล้ว token หมด → ไม่มีคำตอบจริง (ถือว่าใช้ไม่ได้)
    let mut text = raw;
    for (open, close) in [("<think>", "</think>"), ("<thought>", "</thought>")] {
        if let Some(i) = text.rfind(close) {
            text = &text[i + close.len()..];
        } else if text.trim_start().starts_with(open) {
            return None;
        }
    }
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(serde_json::json!({ "response": text, "usage": out.get("usage").cloned().unwrap_or(Value::Null), "provider": name }))
}

/// ลองตัวสำรองทีละตัวตามลำดับ ตัวไหนใช้ไม่ได้จะพักไว้ช่วงหนึ่ง แล้วไปตัวถัดไป
async fn backup(input: &Value, deep: bool) -> Result<Value> {
    let now = Date::now().as_millis() as f64;
    let image = has_image(input);
    // คำถามง่าย → บังคับคิดน้อย (ตอบไว) · คำถามซับซ้อน → ใช้ระดับที่ส่งมา (gpt-oss ของแอปตั้ง medium)
    let mut input = input.clone();
    if !deep {
        input["reasoning_effort"] = Value::from("low");
    }
    let input = &input;
    let order: &[&str] = if image {
        &VISION_ORDER
    } else if deep {
        &DEEP_ORDER
    } else {
        &FAST_ORDER
    };
    let rank = |name: &str| order.iter().position(|n| *n == name).unwrap_or(order.len());
    // ตัวที่ใช้ได้ตอนนี้ (อ่านรูปได้ถ้าคำขอมีรูป และไม่ได้ถูกพักอยู่) ตามลำดับ BACKUPS_ORDER
    let list: Vec<(&'static Backup, String)> = BACKUPS
        .with(|v| v.borrow().clone())
        .into_iter()
        .filter(|(b, _)| !(image && !b.vision))
        .filter(|(b, _)| !COOL_UNTIL.with(|c| c.borrow().iter().any(|(n, t)| *n == b.name && *t > now)))
        .collect();
    let mut list = list;
    list.sort_by_key(|(b, _)| rank(b.name));
    // ตัวแรกเป็น Gemini (ตอบดีแต่ key ฟรีต่อคิวนาน) → "เผื่อมือ": ถาม Gemini ก่อน ถ้าเกิน HEDGE_SECS ยังไม่ตอบ
    // ก็ถาม NVIDIA ไปพร้อมกัน ใครตอบสำเร็จก่อนใช้คนนั้น — Gemini เร็ววันไหนได้ Gemini, ช้าวันไหนไม่ต้องรอเกือบนาที
    if let Some(((g, gkey), rest)) = list.split_first().filter(|(f, r)| matches!(f.0.think, Think::Gemini) && !r.is_empty()) {
        let hedge = if deep { HEDGE_DEEP_SECS } else { HEDGE_SECS };
        let gem_start = Date::now().as_millis();
        let gem = Box::pin(async move { try_one(g, gkey, input).await });
        let others = Box::pin(async move {
            Delay::from(std::time::Duration::from_secs(hedge)).await;
            chain(rest, input).await
        });
        return match futures_util::future::select(gem, others).await {
            futures_util::future::Either::Left((Ok(v), _)) => Ok(v),
            futures_util::future::Either::Left((Err(_), others_fut)) => {
                if Date::now().as_millis().saturating_sub(gem_start) >= hedge * 1000 {
                    others_fut.await
                } else {
                    drop(others_fut);
                    chain(rest, input).await
                }
            }
            futures_util::future::Either::Right((Ok(v), _)) => {
                console_log!("backup: gemini slower than {hedge}s, used next backup");
                Ok(v)
            }
            futures_util::future::Either::Right((Err(_), gem)) => gem.await,
        };
    }
    chain(&list, input).await
}

/// รอ Gemini กี่วินาทีก่อนถามตัวถัดไปพร้อมกัน (คำถามซับซ้อนให้เวลาคิดนานกว่า)
const HEDGE_SECS: u64 = 4;
const HEDGE_DEEP_SECS: u64 = 5;

/// งานอ่านสลิป/รูปภาพภาษาไทย: Gemini (hedge 4 วิ) → Nemotron VL (เร็ว ~1 วิ, ไม่คิดยาว) → Gemma 4 26B → OpenRouter
const VISION_ORDER: [&str; 9] = [
    "gemini-hydrogen", "nemotron-vl", "gemma-26b", "openrouter-free", "groq-gpt-oss", "nemotron-ultra", "nemotron-lightning", "nemotron-bolt", "groq-qwen",
];
/// คำถามทั่วไป: ตัวที่ตอบไวและตามคำสั่ง/ref แม่นก่อน (รูปจะกรองเอา vision-only ออกอัตโนมัติ) · Gemini ไว้ท้าย
const FAST_ORDER: [&str; 9] = [
    "groq-gpt-oss", "nemotron-ultra", "nemotron-vl", "nemotron-lightning", "gemma-26b", "nemotron-bolt", "groq-qwen", "openrouter-free", "gemini-hydrogen",
];
/// คำถามซับซ้อน (วิเคราะห์ วางแผน เปรียบเทียบ ถ้า…จะเป็นยังไง): ตัวที่คิดเก่งก่อน
/// Gemini 4 Hydrogen → gpt-oss-120b (Groq) → Nemotron Ultra (ใหญ่สุด) → ที่เหลือ
const DEEP_ORDER: [&str; 9] = [
    "gemini-hydrogen", "groq-gpt-oss", "nemotron-ultra", "openrouter-free", "gemma-26b", "nemotron-vl", "groq-qwen", "nemotron-lightning", "nemotron-bolt",
];

/// ลองทีละตัวตามลำดับ จนกว่าจะมีตัวตอบได้
async fn chain(list: &[(&'static Backup, String)], input: &Value) -> Result<Value> {
    let mut last = Error::RustError("no backup ai".into());
    for (b, key) in list {
        match try_one(b, key, input).await {
            Ok(v) => return Ok(v),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// เรียกตัวสำรองหนึ่งตัว — ใช้ไม่ได้ก็พักตัวนั้นไว้ จะได้ไม่ต้องเสียเวลาลองซ้ำทุกคำขอ:
/// 429 โดนจำกัด / หมดเวลา / 5xx → 10 นาที · 401/403/404 key ผิดหรือไม่มีโมเดลนี้ → 1 ชั่วโมง
async fn try_one(b: &'static Backup, key: &str, input: &Value) -> Result<Value> {
    match call_backup(b, key, input).await {
        Ok(v) => Ok(v),
        Err((status, e)) => {
            let minutes = match status {
                429 | TIMEOUT | 500..=599 => 10.0,
                401 | 403 | 404 => 60.0,
                _ => 0.0,
            };
            if minutes > 0.0 {
                let now = Date::now().as_millis() as f64;
                COOL_UNTIL.with(|c| {
                    let mut c = c.borrow_mut();
                    c.retain(|(n, _)| *n != b.name);
                    c.push((b.name, now + minutes * 60_000.0));
                });
                queue_cooldown(b.name, (minutes * 60.0) as u32);
            }
            Err(e)
        }
    }
}

/// รอตัวสำรองแต่ละตัวได้นานสุดกี่วินาที (อ่านรูปตัดไวกว่าข้อความ) — เกินนี้ข้ามไปตัวถัดไป
const BACKUP_TIMEOUT_SECS: u64 = 15;
const GEMINI_TIMEOUT_SECS: u64 = 25;
const VISION_HEDGE_SECS: u64 = 4;
const CF_VISION_TIMEOUT_SECS: u64 = 14;
const CF_TEXT_FAST_TIMEOUT_SECS: u64 = 18;
const CF_TEXT_DEEP_TIMEOUT_SECS: u64 = 28;
const CF_PROBE_TIMEOUT_SECS: u64 = 8;
const VISION_BACKUP_TIMEOUT_SECS: u64 = 14;
const VISION_GEMINI_TIMEOUT_SECS: u64 = 16;
/// รหัสสถานะสมมติสำหรับ "หมดเวลา" (ใช้ตัดสินใจพักตัวนั้น)
const TIMEOUT: u16 = 599;

/// เรียกตัวสำรองหนึ่งเจ้า → Err((http status, error)) (status 0 = เรียกไม่ถึง)
async fn call_backup(b: &Backup, key: &str, input: &Value) -> std::result::Result<Value, (u16, Error)> {
    let fail = |st: u16, m: String| (st, Error::RustError(m));
    let effort = input.get("reasoning_effort").and_then(Value::as_str).unwrap_or("low").to_string();
    // ครั้งแรกส่ง reasoning_effort ไปด้วย (เฉพาะ Gemini/Groq) ถ้าเจ้านั้นไม่รับค่านี้ (400) ลองอีกครั้งแบบไม่ส่ง
    let attempts: &[Option<&str>] = if matches!(b.think, Think::Gemini | Think::Groq) {
        &[Some(effort.as_str()), None]
    } else {
        &[None]
    };
    for &effort in attempts {
        let headers = Headers::new();
        headers.set("Content-Type", "application/json").map_err(|e| (0, e))?;
        headers.set("Authorization", &format!("Bearer {key}")).map_err(|e| (0, e))?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post).with_headers(headers).with_body(Some(backup_body(b, input, effort).to_string().into()));
        let req = Request::new_with_init(b.url, &init).map_err(|e| (0, e))?;
        // จำกัดเวลารอ: ตัวไหนค้าง (เคยเจอค้าง 2 นาที) ให้ตัดทิ้งแล้วไปตัวถัดไป ผู้ใช้จะได้ไม่ต้องรอนาน
        let fetch = Fetch::Request(req);
        let send = Box::pin(async move {
            let mut resp = fetch.send().await.map_err(|e| (0, e))?;
            let status = resp.status_code();
            let text = resp.text().await.unwrap_or_default();
            Ok::<(u16, String), (u16, Error)>((status, text))
        });
        let is_img = has_image(input);
        let wait = match (matches!(b.think, Think::Gemini), is_img) {
            (true, true) => VISION_GEMINI_TIMEOUT_SECS,
            (true, false) => GEMINI_TIMEOUT_SECS,
            (false, true) => VISION_BACKUP_TIMEOUT_SECS,
            (false, false) => BACKUP_TIMEOUT_SECS,
        };
        let limit = Box::pin(Delay::from(std::time::Duration::from_secs(wait)));
        let (status, text) = match futures_util::future::select(send, limit).await {
            futures_util::future::Either::Left((r, _)) => r?,
            futures_util::future::Either::Right(_) => {
                console_error!("backup ai {} timeout", b.name);
                return Err(fail(TIMEOUT, format!("backup ai {}: timeout", b.name)));
            }
        };
        if status == 400 && effort.is_some() {
            continue;
        }
        if !(200..300).contains(&status) {
            // ไม่พิมพ์เนื้อหาคำขอ (มีข้อมูลผู้ใช้) — พิมพ์แค่สถานะกับข้อความ error สั้นๆ
            let short: String = text.chars().take(200).collect();
            console_error!("backup ai {} {status}: {short}", b.name);
            return Err(fail(status, format!("backup ai {} {status}", b.name)));
        }
        let out: Value = serde_json::from_str(&text).map_err(|_| fail(status, format!("backup ai {}: bad json", b.name)))?;
        return backup_reply(b.name, &out).ok_or_else(|| fail(status, format!("backup ai {}: empty reply", b.name)));
    }
    Err(fail(400, format!("backup ai {}: rejected", b.name)))
}

/// วันนี้ตามเวลา UTC (วันเดียวกับที่ Cloudflare รีเซ็ตโควตา)
fn today_utc() -> String {
    let ms = Date::now().as_millis() as i64;
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.date_naive()).unwrap_or_default().to_string()
}

/// บันทึกยอดและ shared cooldown ที่ค้างไว้ลงฐานข้อมูล — เรียกท้ายทุกคำขอ (ไม่มีอะไรค้าง = ไม่ทำอะไร, ล้มเหลว = ไม่ทำให้คำตอบพัง)
pub async fn flush(env: &Env) {
    let cooldowns = PENDING_COOLDOWNS.with(|c| std::mem::take(&mut *c.borrow_mut()));
    let pending = PENDING.with(|p| p.borrow_mut().take());
    let full_day = FULL.with(|f| f.borrow_mut().take());
    let usage_item = match (pending, full_day) {
        (Some((d, n)), Some(fd)) if d == fd => Some((d, n, true)),
        (Some((d, n)), Some(fd)) => {
            if fd > d {
                FULL.with(|f| *f.borrow_mut() = Some(fd));
                Some((d, n, false))
            } else {
                PENDING.with(|p| *p.borrow_mut() = Some((d, n)));
                Some((fd, 0.0, true))
            }
        }
        (Some((d, n)), None) => Some((d, n, false)),
        (None, Some(fd)) => Some((fd, 0.0, true)),
        (None, None) => None,
    };
    let has_usage = usage_item.as_ref().is_some_and(|(_, n, full)| *n > 0.0 || *full);
    if !has_usage && cooldowns.is_empty() {
        return;
    }
    let Some(service) = crate::cron::secret(env, "SUPABASE_SERVICE_ROLE_KEY") else { return };
    let Ok(s) = Supa::from_env(env) else { return };

    if let Some((day, n, full)) = usage_item.filter(|(_, n, full)| *n > 0.0 || *full) {
        let body = serde_json::json!({
            "p_day": day,
            "p_neurons": (n * 100.0).round() / 100.0,
            "p_floor": if full { FREE_NEURONS } else { 0.0 },
        });
        let url = format!("{}/rest/v1/rpc/ai_usage_add", s.url);
        let ok = matches!(s.raw_timeout(Method::Post, &url, &service, &service, Some(body.to_string()), None, 5).await, Ok((st, _)) if (200..300).contains(&st));
        if !ok {
            // เขียนไม่สำเร็จ (เช่น ยังไม่ได้รัน 006_ai_usage.sql) → คืนยอดไว้ลองใหม่คำขอหน้า
            add_pending(&day, n);
            if full {
                FULL.with(|f| {
                    let mut cur = f.borrow_mut();
                    if cur.is_none() {
                        *cur = Some(day);
                    }
                });
            }
            console_error!("ai usage not saved");
        }
    }

    if !cooldowns.is_empty() {
        let now = Date::now().as_millis() as f64;
        if COOLDOWN_MISSING_AT.with(Cell::get).is_some_and(|at| now - at < 10.0 * 60_000.0) {
            return;
        }
        let url = format!("{}/rest/v1/rpc/ai_cooldown_set", s.url);
        for (provider, secs) in cooldowns {
            let body = serde_json::json!({ "p_provider": provider, "p_seconds": secs });
            if let Ok((404, _)) = s.raw_timeout(Method::Post, &url, &service, &service, Some(body.to_string()), None, 3).await {
                COOLDOWN_MISSING_AT.with(|c| c.set(Some(now)));
                break;
            }
        }
    }
}

/// GET /api/ask/quota → {"used": 6200.5, "limit": 10000, "calls": 14}
/// used = null ถ้ายังไม่ได้ตั้งค่าที่เก็บยอด (ฝั่งแอปจะซ่อนแถบไว้)
pub async fn quota(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let token = match bearer(&req) {
        Ok(t) => t,
        Err(r) => return r,
    };
    let s = Supa::from_env(&ctx.env)?;
    if !s.verify_user(&token).await? {
        return error(401, "session expired");
    }
    let backup = has_backup();
    let unknown = || json_response(200, serde_json::json!({ "used": null, "limit": FREE_NEURONS, "backup": backup }).to_string());
    let ai = ctx.env.ai("AI")?;
    let Some(service) = crate::cron::secret(&ctx.env, "SUPABASE_SERVICE_ROLE_KEY") else { return unknown() };
    // คำขอนี้ไม่ได้ใช้ AI แต่คำขออื่นที่ค้างอยู่ใน isolate เดียวกันอาจยังไม่ถูกบันทึก — บันทึกก่อนอ่าน
    flush(&ctx.env).await;
    let url = format!("{}/rest/v1/ai_usage?select=neurons,calls&day=eq.{}", s.url, today_utc());
    let (st, body) = s.raw(Method::Get, &url, &service, &service, None, None).await?;
    if !(200..300).contains(&st) {
        return unknown();
    }
    let rows: Vec<Value> = serde_json::from_str(&body).unwrap_or_default();
    // supabase ส่ง numeric เป็นตัวเลข (หรือข้อความ แล้วแต่เวอร์ชัน) — รับทั้งสองแบบ
    let num = |k: &str| rows.first().and_then(|r| r.get(k)).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0.0);
    let used = num("neurons").round();
    // ถึงเพดานที่ตั้งเอง + มีตัวสำรอง → ลูกหลักพัก (คำขอใหม่ไปตัวสำรองหมดแล้ว)
    // ไม่มีตัวสำรองและนับว่าเต็ม → ลองเรียกของจริงดูว่ายังใช้ได้ไหม (ลูกแก้วจะได้ไม่หลับทั้งที่ยังใช้ได้)
    // เพิ่งโดน Cloudflare ปฏิเสธ (เช่น 4006 ที่ไม่ได้แปลว่าโควตาหมด ยอดเลยไม่เต็ม) → ลูกหลักพักอยู่
    let main = if backup && (used >= SOFT_CAP || cf_known_empty()) {
        Some("empty")
    } else if used >= FREE_NEURONS {
        Some(if main_alive(&ai).await { "ok" } else { "empty" })
    } else {
        None
    };
    json_response(200, serde_json::json!({ "used": used, "limit": FREE_NEURONS, "calls": num("calls"), "backup": backup, "main": main }).to_string())
}

/// Workers AI ยังรับคำขอไหม — ถามคำสั้นที่สุด (ราว 0.3 Neurons) แล้วจำผลไว้ 5 นาที
/// ถ้าเพิ่งโดน 4006 ใน isolate นี้ (ภายใน 30 นาที) ตอบว่าหมดเลยไม่ต้องถาม
async fn main_alive(ai: &Ai) -> bool {
    if cf_known_empty() {
        return false;
    }
    let now = Date::now().as_millis() as f64;
    if let Some((at, ok)) = PROBE.with(Cell::get) {
        if now - at < 5.0 * 60_000.0 {
            return ok;
        }
    }
    let input = serde_json::json!({"messages": [{"role": "user", "content": "hi"}], "max_tokens": 1});
    let r: Result<Value> = cf_run_timeout(ai, "@cf/meta/llama-4-scout-17b-16e-instruct", input, CF_PROBE_TIMEOUT_SECS).await;
    let ok = match &r {
        Ok(_) => true,
        Err(e) if is_quota(&e.to_string()) => {
            CF_EMPTY_AT.with(|c| c.set(Some(Date::now().as_millis() as f64)));
            false
        }
        // error อื่น (ล่มชั่วคราว) ไม่ได้แปลว่าโควตาหมด → ถือว่ายังใช้ได้ ให้ตัวเลขตัดสิน
        Err(_) => true,
    };
    PROBE.with(|p| p.set(Some((now, ok))));
    ok
}

/// รูปทดสอบ 96×64: ครึ่งซ้ายสีแดง ครึ่งขวาสีน้ำเงิน
const TEST_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAGAAAABACAIAAABqVuVZAAAAcUlEQVR42u3QQREAIBADsQMhFYNwlCAGG31kFexkvWSaOrlVP3sECBAgQIAAAQIkQIAAAQIECBAgAQIECBAgQIAAAUIACBAgQIAAAQIkQIAAAQIECBAgAQIECBAgQIAACRAgQIAAAQIECJAAAQIEqK4PexUCtiIP0q8AAAAASUVORK5CYII=";

fn selftest_allowed(until: Option<&str>, now_ms: f64, secret: Option<&str>, provided: Option<&str>) -> bool {
    let open = until.and_then(|v| v.parse::<f64>().ok()).is_some_and(|u| u.is_finite() && now_ms < u);
    let authed = match (secret.map(str::trim).filter(|s| !s.is_empty()), provided) {
        (Some(s), Some(p)) => crate::supa::constant_time_eq(s, p),
        _ => false,
    };
    open && authed
}

/// GET /api/ai/selftest — ลองเรียก AI ทุกตัว (ข้อความ + รูป) แล้วรายงานผล
/// เปิดใช้ได้เฉพาะช่วงที่ตั้งตัวแปร SELFTEST_UNTIL (เวลา ms) ไว้ตอน deploy และยังไม่ถึงเวลานั้น
/// พร้อมต้องแนบหัว X-Admin-Secret ให้ตรงกับ secret SELFTEST_SECRET (หรือ ADMIN_SECRET)
/// นอกเงื่อนไขตอบ 404 เหมือนไม่มีเส้นทางนี้ (กันคนอื่นเรียกมาเปลืองโควตา)
/// ผลลัพธ์มีแค่สถานะ เวลา และคำตอบสั้นๆ จากคำถามทดสอบตายตัว — ไม่มีข้อมูลผู้ใช้และไม่มี key
pub async fn selftest(req: Request, ctx: RouteContext<()>) -> Result<Response> {
    let now = Date::now().as_millis() as f64;
    let until = ctx.env.var("SELFTEST_UNTIL").ok().map(|v| v.to_string());
    let secret = crate::cron::secret(&ctx.env, "SELFTEST_SECRET").or_else(|| crate::cron::secret(&ctx.env, "ADMIN_SECRET"));
    let provided = req.headers().get("X-Admin-Secret").ok().flatten();
    if !selftest_allowed(until.as_deref(), now, secret.as_deref(), provided.as_deref()) {
        return error(404, "not found");
    }
    let text_q = serde_json::json!({"messages": [{"role": "user", "content": "ตอบสั้นๆ เป็นภาษาไทยคำเดียว: 2+3 เท่ากับเท่าไร"}], "max_tokens": 60, "temperature": 0.0});
    let image_q = serde_json::json!({"messages": [{"role": "user", "content": [
        {"type": "text", "text": "What are the two colors in this image, left then right? Answer in 3 words or fewer."},
        {"type": "image_url", "image_url": {"url": TEST_PNG}}
    ]}], "max_tokens": 60, "temperature": 0.0});
    let short = |v: &Result<Value>| match v {
        Ok(v) => v.get("response").map(|r| r.as_str().map(str::to_string).unwrap_or_else(|| r.to_string())).unwrap_or_default().chars().take(80).collect::<String>(),
        Err(e) => e.to_string().chars().take(160).collect(),
    };
    let timed = |f: std::pin::Pin<Box<dyn std::future::Future<Output = Result<Value>>>>| async move {
        let t = Date::now().as_millis();
        let r = f.await;
        (r, Date::now().as_millis() - t)
    };
    let mut rows = vec![];
    // Workers AI (ตัวหลัก) — เรียกตรง ไม่ผ่านตัวสำรอง
    let ai = ctx.env.ai("AI")?;
    let (r, ms) = timed(Box::pin(ai.run("@cf/meta/llama-4-scout-17b-16e-instruct", text_q.clone()))).await;
    rows.push(serde_json::json!({"name": "cloudflare", "model": "@cf/meta/llama-4-scout-17b-16e-instruct", "text": {"ok": r.is_ok(), "ms": ms, "reply": short(&r)}}));
    // ตัวสำรองทุกตัวที่ตั้ง key ไว้ (เรียกพร้อมกัน)
    let list = BACKUPS.with(|v| v.borrow().clone());
    let jobs = list.iter().map(|(b, key)| {
        let (tq, iq) = (text_q.clone(), image_q.clone());
        async move {
            let call = |q: Value| async move { call_backup(b, key, &q).await.map_err(|(st, e)| Error::RustError(format!("{st} {e}"))) };
            let (t, tms) = timed(Box::pin(call(tq))).await;
            let img = if b.vision { Some(timed(Box::pin(call(iq))).await) } else { None };
            let mut row = serde_json::json!({"name": b.name, "model": b.model, "text": {"ok": t.is_ok(), "ms": tms, "reply": short(&t)}});
            if let Some((i, ims)) = img {
                row["image"] = serde_json::json!({"ok": i.is_ok(), "ms": ims, "reply": short(&i)});
            }
            row
        }
    });
    rows.extend(futures_util::future::join_all(jobs).await);
    let missing: Vec<&str> = BACKUPS_ORDER.iter().filter(|b| !list.iter().any(|(x, _)| x.name == b.name)).map(|b| b.name).collect();
    json_response(200, serde_json::json!({"results": rows, "no_key": missing}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_neurons_from_usage() {
        // Scout: 1,000 token เข้า + 500 token ออก = 24.545 + 38.6365 ≈ 63.18 neurons
        let out = serde_json::json!({"response": "x", "usage": {"prompt_tokens": 1000, "completion_tokens": 500}});
        let n = neurons("@cf/meta/llama-4-scout-17b-16e-instruct", &out);
        assert!((n - 63.1815).abs() < 0.01, "{n}");
        // gpt-oss-120b: 2,000 เข้า + 1,000 ออก = 63.636 + 68.182 ≈ 131.82
        let out = serde_json::json!({"usage": {"input_tokens": 2000, "output_tokens": 1000}});
        let n = neurons("@cf/openai/gpt-oss-120b", &out);
        assert!((n - 131.818).abs() < 0.01, "{n}");
    }

    #[test]
    fn backup_request_and_reply_shape() {
        let input = serde_json::json!({"messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}, {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}]}], "max_tokens": 300, "temperature": 0.0});
        let by = |name: &str| BACKUPS_ORDER.iter().find(|b| b.name == name).unwrap();
        let (g, n) = (by("gemini-hydrogen"), by("nemotron-vl"));
        assert!(has_image(&input));
        assert!(!has_image(&serde_json::json!({"messages": [{"role": "user", "content": "hi"}]})));
        let d = backup_body(&Backup { name: "x", secret: "X", url: "", model: "m", think: Think::Default, vision: false }, &input, Some("low"));
        assert_eq!(d["max_tokens"], 1324);
        assert!(d.get("reasoning_effort").is_none() && d.get("chat_template_kwargs").is_none());
        // ชื่อไม่ซ้ำกัน (ใช้เป็นกุญแจตอนพักตัวที่โดนจำกัด)
        assert_eq!(BACKUPS_ORDER[0].name, "gemini-hydrogen");
        // ลำดับทั้งสามสายต้องครบทุกตัว ไม่ตกหล่น ไม่ซ้ำ
        for order in [&VISION_ORDER, &FAST_ORDER, &DEEP_ORDER] {
            let mut o: Vec<_> = order.to_vec();
            o.sort();
            let mut all: Vec<_> = BACKUPS_ORDER.iter().map(|b| b.name).collect();
            all.sort();
            assert_eq!(o, all);
        }
        let q = backup_body(by("groq-gpt-oss"), &input, Some("low"));
        assert_eq!((q["max_tokens"].as_u64(), q["reasoning_effort"].as_str()), (Some(1324), Some("low")));
        assert!(backup_body(by("groq-gpt-oss"), &input, None).get("reasoning_effort").is_none());
        // OpenRouter: ต้องเป็นตัวฟรีเท่านั้น (ไม่มีวันเรียกรุ่นที่คิดเงิน)
        for b in BACKUPS_ORDER.iter().filter(|b| b.url == OPENROUTER_URL) {
            assert!(b.model == "openrouter/free" || b.model.ends_with(":free"), "{}", b.model);
        }
        let mut names: Vec<_> = BACKUPS_ORDER.iter().map(|b| b.name).collect();
        names.dedup();
        assert_eq!(names.len(), BACKUPS_ORDER.len());
        let b = backup_body(g, &input, Some("low"));
        assert_eq!(b["model"], "gemini-4-hydrogen");
        assert_eq!(b["max_tokens"], 2348);
        assert_eq!(b["reasoning_effort"], "low");
        assert_eq!(b["messages"], input["messages"]);
        assert!(backup_body(g, &input, None).get("reasoning_effort").is_none());
        assert_eq!(backup_body(by("gemini-hydrogen"), &input, None)["model"], "gemini-4-hydrogen");
        let b = backup_body(n, &input, Some("low"));
        assert_eq!(b["max_tokens"], 300);
        assert_eq!(b["chat_template_kwargs"]["enable_thinking"], false);
        assert!(b.get("reasoning_effort").is_none());
        let out = serde_json::json!({"choices": [{"message": {"content": "  สวัสดีค่ะ "}}], "usage": {"prompt_tokens": 5}});
        let gemma = |c: &str| serde_json::json!({"choices": [{"message": {"content": c}}]});
        assert_eq!(backup_reply("gemma", &gemma("<thought>คิดก่อน</thought>\nห้า")).unwrap()["response"], "ห้า");
        assert!(backup_reply("gemma", &gemma("<thought>* Input: 2+3 ...")).is_none());
        assert_eq!(backup_reply("glm", &gemma("<think>x</think>ok")).unwrap()["response"], "ok");
        assert_eq!(extract_response_text(&out), "สวัสดีค่ะ");
        assert_eq!(extract_response_text(&serde_json::json!({"response": "<think>x</think>{\"total\":32}"})), "{\"total\":32}");
        assert_eq!(extract_response_text(&serde_json::json!({"response": {"total": 32}})), "{\"total\":32}");
        let r = backup_reply("gemini", &out).unwrap();
        assert_eq!((r["response"].as_str(), r["provider"].as_str()), (Some("สวัสดีค่ะ"), Some("gemini")));
        let out = serde_json::json!({"choices": [{"message": {"content": "<think>hmm</think>\nตอบค่ะ"}}]});
        assert_eq!(backup_reply("nvidia", &out).unwrap()["response"], "ตอบค่ะ");
        assert!(backup_reply("x", &serde_json::json!({"choices": [{"message": {"content": ""}}]})).is_none());
        assert!(is_quota("AiError: 4006: you have used up your daily free allocation"));
        assert!(!is_quota("AiError: 3040: out of capacity"));
        assert!(is_hard_quota("AiError: 3036: you have used up your daily free allocation"));
        assert!(!is_hard_quota("AiError: 4006: you have used up your daily free allocation"));
    }

    #[test]
    fn missing_or_bad_usage_is_zero() {
        assert_eq!(neurons("x", &serde_json::json!({"response": "hi"})), 0.0);
        assert_eq!(neurons("x", &serde_json::json!({"usage": {"prompt_tokens": -5, "completion_tokens": "abc"}})), 0.0);
    }

    #[test]
    fn enforces_per_user_ai_and_push_test_limits() {
        let base_ms: u64 = 1_800_000_000_000;
        let uid = "rate-limit-test-user-a";
        for _ in 0..USER_AI_PER_MIN {
            assert!(check_user_limit_at(uid, base_ms));
        }
        assert!(!check_user_limit_at(uid, base_ms));
        // Next minute resets per-minute counter
        assert!(check_user_limit_at(uid, base_ms + 60_000));
        // Different user is unaffected
        assert!(check_user_limit_at("rate-limit-test-user-b", base_ms));

        let puid = "push-limit-test-user";
        for _ in 0..USER_PUSH_TEST_PER_MIN {
            assert!(check_push_test_limit_at(puid, base_ms));
        }
        assert!(!check_push_test_limit_at(puid, base_ms));
        assert!(check_push_test_limit_at(puid, base_ms + 60_000));
    }

    #[test]
    fn pending_is_scoped_by_utc_day() {
        PENDING.with(|p| *p.borrow_mut() = None);
        add_pending("2026-11-24", 12.5);
        add_pending("2026-11-24", 7.5);
        assert!((pending_for("2026-11-24") - 20.0).abs() < 1e-9);
        assert_eq!(pending_for("2026-11-25"), 0.0);
        // Rolling to a newer day replaces older pending; an older failed flush cannot clobber the newer day
        add_pending("2026-11-25", 5.0);
        add_pending("2026-11-24", 99.0);
        assert!((pending_for("2026-11-25") - 5.0).abs() < 1e-9);
    }

    #[test]
    fn selftest_requires_both_window_and_secret() {
        assert!(selftest_allowed(Some("2000"), 1000.0, Some("s3cr3t"), Some("s3cr3t")));
        assert!(!selftest_allowed(Some("2000"), 1000.0, None, Some("s3cr3t")));
        assert!(!selftest_allowed(Some("2000"), 1000.0, Some("s3cr3t"), None));
        assert!(!selftest_allowed(Some("2000"), 1000.0, Some("s3cr3t"), Some("wrong")));
        assert!(!selftest_allowed(Some("500"), 1000.0, Some("s3cr3t"), Some("s3cr3t")));
        assert!(!selftest_allowed(None, 1000.0, Some("s3cr3t"), Some("s3cr3t")));
    }

    #[test]
    fn shared_cooldowns_and_text_timeout_tiers() {
        assert_eq!(cf_text_timeout_for(false), CF_TEXT_FAST_TIMEOUT_SECS);
        assert_eq!(cf_text_timeout_for(true), CF_TEXT_DEEP_TIMEOUT_SECS);
        assert!(cf_text_timeout_for(true) > cf_text_timeout_for(false));

        let now_ms = chrono::DateTime::parse_from_rfc3339("2026-12-17T12:00:00Z").unwrap().timestamp_millis() as f64;
        let body = serde_json::json!([
            { "provider": "cloudflare", "until_at": "2026-12-17T12:30:00Z" },
            { "provider": "gemini-hydrogen", "until_at": "2026-12-17T12:10:00Z" },
            { "provider": "nemotron-ultra", "until_at": "2026-12-17T11:59:00Z" },
            { "provider": "unknown-provider", "until_at": "2026-12-17T13:00:00Z" }
        ])
        .to_string();
        let parsed = parse_cooldown_rows(&body, now_ms);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].0, "cloudflare");
        assert_eq!(parsed[1].0, "gemini-hydrogen");

        PENDING_COOLDOWNS.with(|c| c.borrow_mut().clear());
        queue_cooldown("gemini-hydrogen", 600);
        queue_cooldown("gemini-hydrogen", 300); // shorter does not shrink longer cooldown
        queue_cooldown("gemini-hydrogen", 3600); // longer extends cooldown
        PENDING_COOLDOWNS.with(|c| {
            let v = c.borrow();
            assert_eq!(v.as_slice(), &[("gemini-hydrogen", 3600)]);
        });
        PENDING_COOLDOWNS.with(|c| c.borrow_mut().clear());
    }
}
