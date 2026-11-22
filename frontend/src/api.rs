//! คุยกับ Worker (/api/*) และ Supabase Auth (ล็อกอิน Google)
//!
//! ขั้นตอนล็อกอิน:
//! 1. กดปุ่ม → ไปที่ {SUPABASE}/auth/v1/authorize?provider=google
//! 2. Google ถามบัญชี → Supabase ส่งกลับมาที่หน้าเว็บเรา พร้อม #access_token=...&refresh_token=...
//! 3. เราเก็บ token ไว้ใน localStorage แล้วแนบไปกับทุกคำขอ API
//! 4. access_token หมดอายุทุก ~1 ชม. → ใช้ refresh_token ขอใหม่อัตโนมัติ

use crate::state::{AppState, Phase};
use gloo_net::http::{Request, RequestBuilder};
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use piggy_core::model::{LoanUpdate, ReceiptGuess};
use piggy_core::{Loan, NewLoan, NewRecurring, NewTx, Profile, Recurring, Tx};
use serde::{Deserialize, Serialize};

const SESSION_KEY: &str = "piggynote.session";
const CACHE_KEY: &str = "piggynote.cache";
const CONFIG_KEY: &str = "piggynote.config";
const QUEUE_KEY: &str = "piggynote.queue";
const BRAIN_KEY: &str = "piggynote.brain";
const AVATAR_KEY: &str = "piggynote.avatar";
/// สัปดาห์ที่ขอให้เซิร์ฟเวอร์สรุปล่าสุด + เวลาที่ขอ (กันขอซ้ำทุกครั้งที่เปิดแอปตอน AI ล่ม)
const BRAIN_ASKED_KEY: &str = "piggynote.brain_asked";

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Config {
    pub supabase_url: String,
    pub supabase_anon_key: String,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    /// หมดอายุเมื่อไหร่ (มิลลิวินาที แบบ Date.now())
    pub expires_at: f64,
    pub email: Option<String>,
}

/// ข้อมูลที่เก็บสำรองในเครื่อง เปิดแอปครั้งต่อไปจะเห็นทันทีไม่ต้องรอเน็ต
#[derive(Deserialize, Serialize)]
pub struct Cache {
    pub profile: Option<Profile>,
    pub txs: Vec<Tx>,
    #[serde(default)]
    pub recurring: Vec<Recurring>,
    #[serde(default)]
    pub loans: Vec<Loan>,
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

/// โหลดค่า Supabase จาก Worker — ถ้าไม่มีเน็ต ใช้ค่าที่จำไว้ครั้งก่อน (เปิดแอปออฟไลน์ได้)
pub async fn load_config() -> Result<Config, String> {
    let fresh = async {
        let r = Request::get("/api/config").send().await.map_err(|e| e.to_string())?;
        if !r.ok() {
            return Err(format!("config {}", r.status()));
        }
        r.json::<Config>().await.map_err(|e| e.to_string())
    };
    match fresh.await {
        Ok(c) => {
            let _ = LocalStorage::set(CONFIG_KEY, &c);
            Ok(c)
        }
        Err(e) => LocalStorage::get(CONFIG_KEY).map_err(|_| e),
    }
}

/// ลิงก์ไปหน้าเลือกบัญชี Google (ผ่าน Supabase)
pub fn login_url(cfg: &Config) -> String {
    let origin = web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default();
    let back = js_sys::encode_uri_component(&format!("{origin}/"));
    format!("{}/auth/v1/authorize?provider=google&redirect_to={back}", cfg.supabase_url)
}

/// หลังล็อกอิน Supabase ส่ง token มาใน URL หลังเครื่องหมาย # — อ่านแล้วลบออกจาก URL
pub fn take_session_from_url() -> Option<Session> {
    let win = web_sys::window()?;
    let hash = win.location().hash().ok()?;
    let hash = hash.strip_prefix('#')?;
    let mut access = None;
    let mut refresh = None;
    let mut expires_in = 3600.0;
    for pair in hash.split('&') {
        let (k, v) = pair.split_once('=')?;
        let v = js_sys::decode_uri_component(v).ok()?.as_string()?;
        match k {
            "access_token" => access = Some(v),
            "refresh_token" => refresh = Some(v),
            "expires_in" => expires_in = v.parse().unwrap_or(3600.0),
            _ => {}
        }
    }
    let access_token = access?;
    // ลบ token ออกจากแถบที่อยู่ จะได้ไม่ติดไปตอนแชร์ลิงก์
    if let Ok(h) = win.history() {
        let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"));
    }
    let email = piggy_core::jwt::claims(&access_token).and_then(|c| c.email);
    Some(Session { access_token, refresh_token: refresh?, expires_at: now_ms() + expires_in * 1000.0, email })
}

pub fn load_session() -> Option<Session> {
    LocalStorage::get(SESSION_KEY).ok()
}
pub fn save_session(s: &Session) {
    let _ = LocalStorage::set(SESSION_KEY, s);
}
pub fn clear_local() {
    LocalStorage::delete(SESSION_KEY);
    LocalStorage::delete(CACHE_KEY);
    LocalStorage::delete(QUEUE_KEY);
    LocalStorage::delete(BRAIN_KEY);
    LocalStorage::delete(AVATAR_KEY);
    // ประวัติแชตกับแม่หมอเหมียว (เก็บแยกตามบัญชี) — ลบออกจากเครื่องเมื่อออกจากระบบ
    let raw = LocalStorage::raw();
    let keys: Vec<String> = (0..raw.length().unwrap_or(0)).filter_map(|i| raw.key(i).ok().flatten()).filter(|k| k.starts_with("piggynote.chat.")).collect();
    for k in keys {
        LocalStorage::delete(&k);
    }
}
pub fn load_cache() -> Option<Cache> {
    LocalStorage::get(CACHE_KEY).ok()
}
pub fn save_cache(profile: &Option<Profile>, txs: &[Tx], recurring: &[Recurring], loans: &[Loan]) {
    let _ = LocalStorage::set(
        CACHE_KEY,
        Cache { profile: profile.clone(), txs: txs.to_vec(), recurring: recurring.to_vec(), loans: loans.to_vec() },
    );
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    refresh_token: String,
    expires_in: f64,
}

/// ขอ access_token ใหม่ด้วย refresh_token
async fn refresh(cfg: &Config, s: &Session) -> Result<Session, String> {
    let url = format!("{}/auth/v1/token?grant_type=refresh_token", cfg.supabase_url);
    let r = Request::post(&url)
        .header("apikey", &cfg.supabase_anon_key)
        .json(&serde_json::json!({ "refresh_token": s.refresh_token }))
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|_| "offline".to_string())?; // เน็ตหลุด ≠ ต้องล็อกอินใหม่
    if !r.ok() {
        // 400/401/403 = refresh_token ใช้ไม่ได้แล้วจริงๆ (ถูกเพิกถอน/หมดอายุ) → ต้องล็อกอินใหม่
        // อย่างอื่น (429 ถูกจำกัดความถี่, 5xx Supabase ล่ม) = ชั่วคราว → เก็บการล็อกอินไว้ ลองใหม่ทีหลัง
        return Err(if matches!(r.status(), 400 | 401 | 403) { "refresh failed" } else { "busy" }.into());
    }
    let t: TokenResponse = r.json().await.map_err(|e| e.to_string())?;
    Ok(Session {
        email: piggy_core::jwt::claims(&t.access_token).and_then(|c| c.email).or_else(|| s.email.clone()),
        access_token: t.access_token,
        refresh_token: t.refresh_token,
        expires_at: now_ms() + t.expires_in * 1000.0,
    })
}

thread_local! {
    /// กำลังต่ออายุ token อยู่ไหม (กันสองคำขอต่ออายุพร้อมกันด้วย refresh_token ตัวเดียวกัน
    /// ซึ่ง Supabase อาจมองว่าถูกขโมยแล้วตัดการล็อกอินทิ้ง)
    static REFRESHING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// กำลังโหลดข้อมูลใหม่อยู่ไหม (กันโหลดซ้อน และกันส่งรายการออฟไลน์ซ้ำสองรอบ)
    static RELOADING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

async fn sleep_ms(ms: i32) {
    let p = js_sys::Promise::new(&mut |res, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

/// ต่ออายุ token แบบ "ทีละคำขอ": ถ้ามีคนกำลังต่ออยู่ รอแล้วใช้ผลของเขา
/// ถ้าต่อไม่สำเร็จ แต่ session ในเครื่องถูกอัปเดตไปแล้ว (อีกคำขอต่อให้แล้ว) ก็ใช้ตัวนั้น
async fn refresh_once(st: AppState, cfg: &Config, used: &Session) -> Result<Session, String> {
    for _ in 0..50 {
        if !REFRESHING.with(|r| r.get()) {
            break;
        }
        sleep_ms(100).await;
    }
    if let Some(cur) = load_session().filter(|c| c.refresh_token != used.refresh_token) {
        st.session.set(Some(cur.clone()));
        return Ok(cur);
    }
    REFRESHING.with(|r| r.set(true));
    let result = refresh(cfg, used).await;
    REFRESHING.with(|r| r.set(false));
    match result {
        Ok(s) => {
            save_session(&s);
            st.session.set(Some(s.clone()));
            Ok(s)
        }
        Err(e) => match load_session().filter(|c| c.refresh_token != used.refresh_token) {
            Some(cur) => {
                st.session.set(Some(cur.clone()));
                Ok(cur)
            }
            None => Err(e),
        },
    }
}

/// ออกจากระบบ: ไปหน้าล็อกอินทันที + ลบข้อมูลในเครื่อง แล้วค่อยแจ้ง Supabase เบื้องหลัง (เน็ตช้า/ไม่มีก็ไม่ต้องรอ)
///
/// ลำดับสำคัญ: เปลี่ยนหน้าก่อน → หน้าหลักถูกรื้อครั้งเดียว ไม่ต้องคำนวณสมอง/ตัวละครใหม่ทุกครั้งที่ล้างข้อมูลแต่ละชิ้น
pub async fn logout(st: AppState) {
    let (cfg, session) = (st.config.get_untracked(), st.session.get_untracked());
    if session.is_none() && st.phase.get_untracked() == Phase::LoggedOut {
        return; // กดซ้ำ / ออกไปแล้ว
    }
    st.phase.set(Phase::LoggedOut);
    clear_local();
    st.session.set(None);
    st.avatar.set(None);
    st.weeks.set(Vec::new());
    st.profile.set(None);
    st.txs.set(Vec::new());
    st.recurring.set(Vec::new());
    st.loans.set(Vec::new());
    if let (Some(cfg), Some(s)) = (cfg, session) {
        // scope=local = ออกจากระบบเฉพาะเครื่องนี้ (ค่าเริ่มต้นของ Supabase คือ global
        // ซึ่งเตะทุกเครื่องที่ล็อกอินบัญชีเดียวกันออกหมด เช่น กดออกบนคอม แล้ว iPad ก็หลุดตาม)
        let _ = Request::post(&format!("{}/auth/v1/logout?scope=local", cfg.supabase_url))
            .header("apikey", &cfg.supabase_anon_key)
            .header("Authorization", &format!("Bearer {}", s.access_token))
            .send()
            .await;
    }
}

#[derive(Clone, Copy)]
enum M {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// ส่งคำขอพร้อม token — ถ้าเจอ 401 จะต่ออายุ token แล้วลองใหม่ 1 ครั้ง
async fn authed(st: AppState, m: M, path: &str, body: Option<String>) -> Result<String, String> {
    let cfg = st.config.get_untracked().ok_or("no config")?;
    let mut session = st.session.get_untracked().ok_or("not signed in")?;

    // ต่ออายุล่วงหน้าถ้าจะหมดใน 1 นาที
    if session.expires_at < now_ms() + 60_000.0 {
        if let Ok(s) = refresh_once(st, &cfg, &session).await {
            session = s;
        }
    }

    for attempt in 0..2 {
        let b: RequestBuilder = match m {
            M::Get => Request::get(path),
            M::Post => Request::post(path),
            M::Put => Request::put(path),
            M::Patch => Request::patch(path),
            M::Delete => Request::delete(path),
        }
        .header("Authorization", &format!("Bearer {}", session.access_token))
        .header("Content-Type", "application/json");
        let req = match &body {
            Some(b2) => b.body(b2.clone()),
            None => b.build(),
        }
        .map_err(|e| e.to_string())?;
        let r = req.send().await.map_err(|_| "offline".to_string())?;
        if r.status() == 401 && attempt == 0 {
            match refresh_once(st, &cfg, &session).await {
                Ok(s) => {
                    session = s;
                    continue;
                }
                // เน็ตหลุด / เซิร์ฟเวอร์ล่มชั่วคราว ≠ ต้องล็อกอินใหม่
                Err(e) if e == "offline" || e == "busy" => return Err(e),
                Err(_) => break,
            }
        }
        let text = r.text().await.map_err(|e| e.to_string())?;
        if r.ok() {
            return Ok(text);
        }
        // อ่านข้อความ error จาก Worker
        let msg = serde_json::from_str::<serde_json::Value>(&text)
            .ok()
            .and_then(|v| v.get("error")?.as_str().map(String::from))
            .unwrap_or_else(|| format!("HTTP {}", r.status()));
        return Err(msg);
    }
    // ต่ออายุไม่ได้ → ให้ล็อกอินใหม่
    logout(st).await;
    Err("session expired".into())
}

/// เรียก API แล้วแปลงผลเป็น type ที่ต้องการ
async fn call<T: serde::de::DeserializeOwned>(st: AppState, m: M, path: &str, body: Option<String>) -> Result<T, String> {
    let t = authed(st, m, path, body).await?;
    serde_json::from_str(&t).map_err(|e| e.to_string())
}

fn to_json<T: Serialize>(v: &T) -> Result<Option<String>, String> {
    serde_json::to_string(v).map(Some).map_err(|e| e.to_string())
}

pub async fn fetch_profile(st: AppState) -> Result<Option<Profile>, String> {
    call(st, M::Get, "/api/profile", None).await
}
pub async fn save_profile(st: AppState, p: &Profile) -> Result<Profile, String> {
    call(st, M::Put, "/api/profile", to_json(p)?).await
}

pub async fn fetch_txs(st: AppState) -> Result<Vec<Tx>, String> {
    call(st, M::Get, "/api/transactions", None).await
}
pub async fn add_tx(st: AppState, tx: &NewTx) -> Result<Tx, String> {
    call(st, M::Post, "/api/transactions", to_json(tx)?).await
}
/// แก้ไขรายการ — รายการที่ยังรอส่ง (จดตอนไม่มีเน็ต) แก้ในคิวในเครื่อง
pub async fn update_tx(st: AppState, id: &str, tx: &NewTx) -> Result<Tx, String> {
    if id.starts_with(LOCAL_PREFIX) {
        let mut q = load_queue();
        let item = q.iter_mut().find(|t| t.id == id).ok_or_else(|| "not found".to_string())?;
        item.kind = tx.kind;
        item.amount = (tx.amount * 100.0).round() / 100.0;
        item.category = tx.category.clone();
        item.note = tx.note.clone();
        item.date = tx.date;
        let out = item.clone();
        save_queue(&q);
        return Ok(out);
    }
    call(st, M::Patch, &format!("/api/transactions/{id}"), to_json(tx)?).await
}

pub async fn delete_tx(st: AppState, id: &str) -> Result<(), String> {
    // รายการที่ยังรอส่ง (จดตอนไม่มีเน็ต) → ลบจากคิวในเครื่องอย่างเดียว
    if id.starts_with(LOCAL_PREFIX) {
        let mut q = load_queue();
        q.retain(|t| t.id != id);
        save_queue(&q);
        st.pending.set(q.len());
        return Ok(());
    }
    authed(st, M::Delete, &format!("/api/transactions/{id}"), None).await.map(|_| ())
}

// ───────────────────────── จดตอนไม่มีเน็ต ─────────────────────────
//
// จดแล้วส่งไม่ได้เพราะไม่มีเน็ต → เก็บรายการไว้ในเครื่อง (localStorage) พร้อม id ชั่วคราว "local-..."
// พอเน็ตกลับมา (หรือเปิดแอปครั้งถัดไป) ค่อยส่งขึ้นเซิร์ฟเวอร์ทีละรายการตามลำดับ แล้วเปลี่ยนเป็น id จริง

const LOCAL_PREFIX: &str = "local-";

pub fn load_queue() -> Vec<Tx> {
    LocalStorage::get(QUEUE_KEY).unwrap_or_default()
}
fn save_queue(q: &[Tx]) {
    if q.is_empty() {
        LocalStorage::delete(QUEUE_KEY);
    } else {
        let _ = LocalStorage::set(QUEUE_KEY, q);
    }
}

/// จดรายการ: ส่งขึ้นเซิร์ฟเวอร์ — ถ้าไม่มีเน็ต เก็บไว้ในเครื่องก่อน
/// คืน (รายการ, เก็บไว้ในเครื่องหรือเปล่า)
pub async fn add_tx_or_queue(st: AppState, tx: &NewTx) -> Result<(Tx, bool), String> {
    // มีรายการรอส่งอยู่แล้ว → ต่อคิวไปเลย จะได้ส่งตามลำดับที่จด
    if load_queue().is_empty() {
        match add_tx(st, tx).await {
            Ok(t) => return Ok((t, false)),
            Err(e) if e != "offline" => return Err(e),
            Err(_) => {}
        }
    }
    let local = Tx {
        id: format!("{LOCAL_PREFIX}{}{}", now_ms() as u64, (js_sys::Math::random() * 1000.0) as u32),
        kind: tx.kind,
        amount: (tx.amount * 100.0).round() / 100.0,
        category: tx.category.clone(),
        note: tx.note.clone(),
        date: tx.date,
        created_at: js_sys::Date::new_0().to_iso_string().as_string(),
        source_key: None,
    };
    let mut q = load_queue();
    q.push(local.clone());
    save_queue(&q);
    st.pending.set(q.len());
    st.offline.set(true);
    Ok((local, true))
}

/// ส่งรายการที่รออยู่ขึ้นเซิร์ฟเวอร์ คืนจำนวนที่ส่งสำเร็จ
pub async fn flush_queue(st: AppState) -> usize {
    let mut sent = 0;
    loop {
        let q = load_queue();
        let Some(local) = q.first().cloned() else { break };
        let new = NewTx {
            kind: local.kind,
            amount: local.amount,
            category: local.category.clone(),
            note: local.note.clone(),
            date: local.date,
        };
        let result = add_tx(st, &new).await;
        if result.as_ref().is_err_and(|e| e == "offline") {
            break; // ยังไม่มีเน็ต ไว้ลองใหม่
        }
        // อ่านคิวใหม่อีกรอบ (ระหว่างรอ ผู้ใช้อาจลบรายการนี้ทิ้งไปแล้ว)
        let mut q = load_queue();
        q.retain(|t| t.id != local.id);
        save_queue(&q);
        match result {
            Ok(saved) => {
                st.txs.update(|v| {
                    if let Some(t) = v.iter_mut().find(|t| t.id == local.id) {
                        *t = saved;
                    }
                });
                sent += 1;
            }
            // เซิร์ฟเวอร์ไม่รับ (เช่นข้อมูลผิด) → ทิ้ง แล้วบอกผู้ใช้
            Err(e) => {
                st.txs.update(|v| v.retain(|t| t.id != local.id));
                st.notify(e);
            }
        }
    }
    st.pending.set(load_queue().len());
    if sent > 0 {
        st.persist_cache();
    }
    sent
}

// ───────────────────────── แจ้งเตือนบนมือถือ ─────────────────────────

/// public key ของแอปสำหรับลงทะเบียนแจ้งเตือน (None = ฝั่งเซิร์ฟเวอร์ยังไม่ได้ตั้งค่า)
pub async fn push_key() -> Option<String> {
    #[derive(Deserialize)]
    struct K {
        key: String,
    }
    // กุญแจนี้สร้างครั้งเดียวแล้วไม่เปลี่ยน → จำไว้ทั้งรอบที่เปิดแอป (เดิมถามเซิร์ฟเวอร์ทุกครั้งที่เข้าหน้าตั้งค่า)
    // (จำทั้งกรณีได้กุญแจ และกรณีเซิร์ฟเวอร์ตอบว่ายังไม่ได้ตั้งค่า · เน็ตหลุดไม่จำ จะได้ลองใหม่ได้)
    if let Some(k) = PUSH_KEY.with(|c| c.borrow().clone()) {
        return k;
    }
    let r = Request::get("/api/push/key").send().await.ok()?;
    let key = if r.ok() { r.json::<K>().await.ok().map(|k| k.key) } else { None };
    PUSH_KEY.with(|c| *c.borrow_mut() = Some(key.clone()));
    key
}

thread_local! {
    /// None = ยังไม่เคยถาม · Some(None) = เซิร์ฟเวอร์ยังไม่ได้ตั้งค่าแจ้งเตือน · Some(Some(k)) = กุญแจ
    static PUSH_KEY: std::cell::RefCell<Option<Option<String>>> = const { std::cell::RefCell::new(None) };
}
pub async fn push_subscribe(st: AppState, subscription_json: String) -> Result<(), String> {
    authed(st, M::Post, "/api/push/subscribe", Some(subscription_json)).await.map(|_| ())
}
pub async fn push_unsubscribe(st: AppState, endpoint: &str) -> Result<(), String> {
    let body = serde_json::json!({ "endpoint": endpoint }).to_string();
    authed(st, M::Post, "/api/push/unsubscribe", Some(body)).await.map(|_| ())
}
/// ส่งแจ้งเตือนทดสอบ คืนจำนวนเครื่องที่ส่งถึง
pub async fn push_test(st: AppState) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct R {
        sent: usize,
    }
    let path = format!("/api/push/test?lang={}", st.lang.get_untracked().code());
    call::<R>(st, M::Post, &path, None).await.map(|r| r.sent)
}

// ───────────────────────── รูปโปรไฟล์ ─────────────────────────
//
// รูปจริงอยู่บน Cloudflare R2 — ในเครื่องเก็บสำเนาไว้ (เปิดแอปแล้วเห็นทันที และใช้ได้ตอนไม่มีเน็ต)
// พร้อม etag = "ลายนิ้วมือ" ของรูป ไว้ถามเซิร์ฟเวอร์ว่า "รูปเปลี่ยนไหม" โดยไม่ต้องโหลดรูปซ้ำ

#[derive(Serialize, Deserialize)]
struct AvatarCache {
    etag: String,
    image: String,
}

pub fn load_avatar() -> Option<String> {
    LocalStorage::get::<AvatarCache>(AVATAR_KEY).ok().map(|c| c.image)
}

/// เช็กกับเซิร์ฟเวอร์ว่ารูปเปลี่ยนไหม (เช่น เปลี่ยนจากอีกเครื่อง) แล้วอัปเดตสำเนาในเครื่อง
pub async fn sync_avatar(st: AppState) {
    #[derive(Deserialize)]
    struct R {
        #[serde(default)]
        none: bool,
        #[serde(default)]
        etag: Option<String>,
        #[serde(default)]
        image: Option<String>,
    }
    let have = LocalStorage::get::<AvatarCache>(AVATAR_KEY).map(|c| c.etag).unwrap_or_default();
    let path = format!("/api/avatar?have={}", js_sys::encode_uri_component(&have));
    let Ok(r) = call::<R>(st, M::Get, &path, None).await else { return };
    if r.none {
        LocalStorage::delete(AVATAR_KEY);
        st.avatar.set(None);
    } else if let (Some(etag), Some(image)) = (r.etag, r.image) {
        // รับเฉพาะรูป JPEG แบบ data URL (กันค่าแปลกปลอมไปโผล่ใน <img>)
        if image.starts_with("data:image/jpeg;base64,") {
            let _ = LocalStorage::set(AVATAR_KEY, &AvatarCache { etag, image: image.clone() });
            st.avatar.set(Some(image));
        }
    } // ไม่งั้น = unchanged ใช้ของเดิม
}

/// อัปโหลดรูปใหม่ (data URL ที่ย่อแล้ว)
pub async fn upload_avatar(st: AppState, image: String) -> Result<(), String> {
    #[derive(Deserialize)]
    struct R {
        etag: String,
    }
    let body = serde_json::json!({ "image": image }).to_string();
    let r: R = call(st, M::Post, "/api/avatar", Some(body)).await?;
    let _ = LocalStorage::set(AVATAR_KEY, &AvatarCache { etag: r.etag, image: image.clone() });
    st.avatar.set(Some(image));
    Ok(())
}

pub async fn delete_avatar(st: AppState) -> Result<(), String> {
    authed(st, M::Delete, "/api/avatar", None).await?;
    LocalStorage::delete(AVATAR_KEY);
    st.avatar.set(None);
    Ok(())
}

// ───────────────────────── สมองหมู: สรุปรายสัปดาห์ ─────────────────────────

/// สรุปหนึ่งสัปดาห์ที่เซิร์ฟเวอร์คำนวณและเก็บไว้ (ตัวเลข + คำแนะนำจาก AI)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrainWeek {
    pub week_start: chrono::NaiveDate,
    pub through: chrono::NaiveDate,
    pub report: piggy_core::brain::WeekReport,
    #[serde(default)]
    pub ai_text: Option<String>,
}

/// อ่านทีละแถวแบบยืดหยุ่น: แถวไหนรูปแบบเก่า/เสีย ข้ามไป ไม่ทำให้ทั้งรายการพัง
fn parse_weeks(rows: Vec<serde_json::Value>) -> Vec<BrainWeek> {
    rows.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

/// สรุปที่จำไว้ในเครื่อง (เปิดแอปแล้วเห็นทันที ไม่ต้องรอเน็ต)
pub fn load_weeks() -> Vec<BrainWeek> {
    LocalStorage::get::<Vec<serde_json::Value>>(BRAIN_KEY).map(parse_weeks).unwrap_or_default()
}

thread_local! {
    /// สัปดาห์ที่ขอให้เซิร์ฟเวอร์สรุปไปแล้วในการเปิดแอปครั้งนี้ (กันขอซ้ำถ้า AI ล่ม)
    static BRAIN_ASKED: std::cell::Cell<Option<(chrono::NaiveDate, chrono::NaiveDate)>> = const { std::cell::Cell::new(None) };
}

/// ดึงสรุปรายสัปดาห์ และถ้ายังไม่มีของสัปดาห์ล่าสุด ขอให้เซิร์ฟเวอร์คิด + ให้ AI เขียน (สัปดาห์ละครั้ง)
pub async fn sync_brain(st: AppState) {
    if let Ok(rows) = call::<Vec<serde_json::Value>>(st, M::Get, "/api/brain", None).await {
        let weeks = parse_weeks(rows);
        let _ = LocalStorage::set(BRAIN_KEY, &weeks);
        st.weeks.set(weeks);
    }
    let today = crate::i18n::today();
    let Some(target) = st.txs.with_untracked(|t| piggy_core::brain::report_target(t, today)) else { return };
    let have = st.weeks.with_untracked(|w| w.iter().any(|w| w.week_start == target.0 && w.through >= target.1 && w.ai_text.is_some()));
    if have || BRAIN_ASKED.with(|a| a.replace(Some(target))) == Some(target) {
        return;
    }
    // ขอสัปดาห์เดียวกันไปแล้วไม่ถึง 6 ชม. (เช่น AI ล่มตอนนั้น) → ไม่ขอซ้ำทุกครั้งที่เปิดแอป
    let now = now_ms();
    let recent = LocalStorage::get::<(chrono::NaiveDate, chrono::NaiveDate, f64)>(BRAIN_ASKED_KEY)
        .is_ok_and(|(w, t, at)| (w, t) == target && now - at < 6.0 * 3_600_000.0);
    if recent {
        return;
    }
    let _ = LocalStorage::set(BRAIN_ASKED_KEY, (target.0, target.1, now));
    let body = serde_json::json!({ "today": today }).to_string();
    if let Ok(v) = call::<serde_json::Value>(st, M::Post, "/api/brain/refresh", Some(body)).await {
        if let Ok(row) = serde_json::from_value::<BrainWeek>(v) {
            st.weeks.update(|w| {
                w.retain(|x| x.week_start != row.week_start);
                w.insert(0, row);
                w.sort_by(|a, b| b.week_start.cmp(&a.week_start));
            });
            let _ = LocalStorage::set(BRAIN_KEY, &st.weeks.get_untracked());
        }
    }
}

pub async fn fetch_recurring(st: AppState) -> Result<Vec<Recurring>, String> {
    call(st, M::Get, "/api/recurring", None).await
}
pub async fn add_recurring(st: AppState, r: &NewRecurring) -> Result<Recurring, String> {
    call(st, M::Post, "/api/recurring", to_json(r)?).await
}
pub async fn delete_recurring(st: AppState, id: &str) -> Result<(), String> {
    authed(st, M::Delete, &format!("/api/recurring/{id}"), None).await.map(|_| ())
}
/// ลงรายรับประจำที่ถึงกำหนด คืนจำนวนรายการที่เพิ่ม
pub async fn sync_recurring(st: AppState) -> Result<usize, String> {
    #[derive(Deserialize)]
    struct R {
        added: usize,
    }
    let body = serde_json::json!({ "today": crate::i18n::today() }).to_string();
    call::<R>(st, M::Post, "/api/recurring/sync", Some(body)).await.map(|r| r.added)
}

pub async fn fetch_loans(st: AppState) -> Result<Vec<Loan>, String> {
    call(st, M::Get, "/api/loans", None).await
}
pub async fn add_loan(st: AppState, l: &NewLoan) -> Result<Loan, String> {
    call(st, M::Post, "/api/loans", to_json(l)?).await
}

/// จดยืม/ให้ยืม แล้วอัปเดตในเครื่อง — ถ้า "เขาจ่ายค่าของให้แทน" (paid_for) จดรายจ่ายคู่กันด้วย
/// ไม่งั้นยอดเงินจะเพิ่มเองทั้งที่ไม่ได้เงินสดมาจริง (ใช้ทั้งหน้ายืม/ให้ยืม และตอนสั่งผ่านแชต)
/// คืนค่า: true = จดรายจ่ายคู่ให้แล้ว
pub async fn add_loan_full(st: AppState, l: &NewLoan, paid_for: Option<&str>) -> Result<bool, String> {
    let saved = add_loan(st, l).await?;
    st.loans.update(|v| v.insert(0, saved));
    st.persist_cache();
    let Some(what) = paid_for else { return Ok(false) };
    let cat = st
        .txs
        .with_untracked(|t| piggy_core::guess::category_for(what, piggy_core::Kind::Expense, t))
        .unwrap_or_else(|| "other".into());
    let Some(tx) = piggy_core::model::paid_for_expense(l, what, cat) else { return Ok(false) };
    let lang = st.lang.get_untracked();
    let (t, _) = add_tx_or_queue(st, &tx).await.map_err(|e| {
        crate::i18n::tr(lang, "จดยืมแล้ว แต่จดรายจ่ายคู่ไม่สำเร็จ — ไปจดรายจ่ายเองด้วยนะ: ", "Loan saved, but the matching expense failed — please add it: ").to_string() + &e
    })?;
    st.txs.update(|v| {
        v.insert(0, t);
        v.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.created_at.cmp(&a.created_at)));
    });
    st.persist_cache();
    Ok(true)
}
pub async fn update_loan(st: AppState, id: &str, u: &LoanUpdate) -> Result<Loan, String> {
    call(st, M::Patch, &format!("/api/loans/{id}"), to_json(u)?).await
}
pub async fn delete_loan(st: AppState, id: &str) -> Result<(), String> {
    authed(st, M::Delete, &format!("/api/loans/{id}"), None).await.map(|_| ())
}

/// ส่งรูปใบเสร็จ (data URL ที่ย่อแล้ว) ให้ AI อ่าน
pub async fn scan_receipt(st: AppState, data_url: String) -> Result<ReceiptGuess, String> {
    let body = serde_json::json!({ "image": data_url, "today": crate::i18n::today() }).to_string();
    call(st, M::Post, "/api/receipts/scan", Some(body)).await
}

pub async fn wipe_all(st: AppState) -> Result<(), String> {
    authed(st, M::Delete, "/api/all", None).await.map(|_| ())
}

/// โหลดข้อมูลล่าสุดจากเซิร์ฟเวอร์: ส่งรายการที่ค้างในเครื่อง → ลงรายการประจำที่ถึงกำหนด → ดึงทุกอย่าง
pub async fn reload(st: AppState) {
    if RELOADING.with(|r| r.replace(true)) {
        return; // กำลังโหลดอยู่แล้ว
    }
    reload_inner(st).await;
    RELOADING.with(|r| r.set(false));
}

async fn reload_inner(st: AppState) {
    let flushed = flush_queue(st).await;
    let added = sync_recurring(st).await.unwrap_or(0);
    let p = fetch_profile(st).await;
    let t = fetch_txs(st).await;
    let r = fetch_recurring(st).await;
    let l = fetch_loans(st).await;
    match (p, t, r, l) {
        (Ok(p), Ok(mut t), Ok(r), Ok(l)) => {
            // ระหว่างรอ ผู้ใช้กดออกจากระบบไปแล้ว → ทิ้งผล (ไม่งั้นข้อมูลเก่าจะกลับมาเต็มจอ)
            if st.session.get_untracked().is_none() {
                return;
            }
            // รายการที่ยังส่งไม่ได้ ยังต้องโชว์อยู่ (ไม่งั้นจะหายไปจากจอ)
            let pending = load_queue();
            st.pending.set(pending.len());
            if !pending.is_empty() {
                t.extend(pending);
                t.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
            }
            save_cache(&p, &t, &r, &l);
            if let Some(code) = p.as_ref().and_then(|p| p.lang.clone()) {
                st.set_lang(crate::i18n::Lang::from_code(&code));
            }
            st.profile.set(p);
            st.txs.set(t);
            st.recurring.set(r);
            st.loans.set(l);
            st.offline.set(st.pending.get_untracked() > 0);
            st.phase.set(Phase::Ready);
            // ข้อมูลตรงกับเซิร์ฟเวอร์แล้ว → จดของประจำที่ถึงเวลาได้ (ดู smart::run_autos)
            crate::smart::mark_synced();
            crate::smart::run_autos(st);
            // สมองหมู: ทำเบื้องหลัง ไม่ให้หน้าจอรอ (AI ใช้เวลาหลายวินาที)
            leptos::task::spawn_local(sync_brain(st));
            // คำพูดประจำวันของทีม (AI วันละครั้ง)
            leptos::task::spawn_local(crate::lines::refresh(st));
            leptos::task::spawn_local(sync_avatar(st));
            let lang = st.lang.get_untracked();
            if added > 0 {
                st.notify(match lang {
                    crate::i18n::Lang::Th => format!("ลงรายการประจำให้แล้ว {added} รายการ"),
                    crate::i18n::Lang::En => format!("Added {added} recurring entries"),
                });
            } else if flushed > 0 {
                st.notify(match lang {
                    crate::i18n::Lang::Th => format!("ส่งรายการที่จดตอนออฟไลน์แล้ว {flushed} รายการ"),
                    crate::i18n::Lang::En => format!("Synced {flushed} entries saved offline"),
                });
            }
        }
        (Err(e), ..) | (_, Err(e), ..) | (_, _, Err(e), _) | (.., Err(e)) => {
            if st.phase.get_untracked() == Phase::LoggedOut {
                return;
            }
            if st.phase.get_untracked() == Phase::Ready {
                st.offline.set(true);
            } else {
                st.phase.set(Phase::Error(e));
            }
        }
    }
}

/// The endpoint interprets a question only. Transactions stay on the device.
pub async fn interpret_question(st: AppState, question: &str) -> Result<piggy_core::ask::Intent, String> {
    call(st, M::Post, "/api/ask/interpret", to_json(&serde_json::json!({"question":question}))?).await
}

/// คุยกับแม่หมอเหมียว: ส่งคำถาม + สรุปตัวเลข (ไม่ใช่รายการดิบ) ให้ AI ตอบเป็นภาษาคน
/// คำตอบของแม่หมอเหมียว: ข้อความ อารมณ์ งานที่เสนอให้ทำ (รอผู้ใช้ยืนยัน) และโมเดลที่ใช้ตอบ
#[derive(serde::Deserialize)]
pub struct ChatReply {
    #[serde(default)]
    pub sources: Vec<piggy_core::meals::Source>,
    #[serde(default)]
    pub reply: String,
    #[serde(default)]
    pub mood: Option<String>,
    /// อ่านทีละชิ้น — ชิ้นที่แอปเวอร์ชันนี้ไม่รู้จักถูกข้าม (ไม่ทำให้ทั้งคำตอบพัง)
    #[serde(default, deserialize_with = "lenient_actions")]
    pub actions: Vec<piggy_core::agent::Action>,
    /// fast / deep / vision
    #[serde(default)]
    pub model: String,
    /// สรุปว่ารูปที่ส่งไปคืออะไร (เก็บแทนรูปในประวัติแชต)
    #[serde(default)]
    pub photo: Option<String>,
    /// ฟองของแต่ละตัวละคร (ตัวหลักก่อน แล้วแขกรับเชิญ / ทีมในสภากระปุก)
    #[serde(default)]
    pub turns: Vec<ChatTurn>,
}

#[derive(serde::Deserialize)]
pub struct ChatTurn {
    #[serde(default)]
    pub who: String,
    #[serde(default)]
    pub mood: String,
    #[serde(default)]
    pub text: String,
}

fn lenient_actions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<piggy_core::agent::Action>, D::Error> {
    let raw: Vec<serde_json::Value> = serde::Deserialize::deserialize(d).unwrap_or_default();
    Ok(raw.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect())
}

/// คุยกับแม่หมอเหมียว
pub async fn chat(st: AppState, body: &serde_json::Value) -> Result<ChatReply, String> {
    call(st, M::Post, "/api/ask/chat", to_json(body)?).await
}

/// พลังลูกแก้ววันนี้: โควตา AI ฟรีรายวันของ Cloudflare (Neurons) ใช้ไปเท่าไหร่
/// used = None ถ้าฝั่งเซิร์ฟเวอร์ยังไม่ได้ตั้งที่เก็บยอด (หน้าแชตจะซ่อนแถบไว้)
#[derive(serde::Deserialize, Clone, PartialEq, Debug)]
pub struct AiQuota {
    #[serde(default)]
    pub used: Option<f64>,
    #[serde(default)]
    pub limit: f64,
    /// มีลูกแก้วสำรอง (AI เจ้าอื่น) รับช่วงต่อเมื่อโควตาหลักหมด
    #[serde(default)]
    pub backup: bool,
    /// เซิร์ฟเวอร์ลองเรียก AI หลักจริง: "ok" ใช้ได้ / "empty" โควตาหมด / null ไม่ได้ลอง
    #[serde(default)]
    pub main: Option<String>,
}

pub async fn ai_quota(st: AppState) -> Result<AiQuota, String> {
    call(st, M::Get, "/api/ask/quota", None).await
}

/// AI เขียนคำพูดประจำวันของทีม (ส่งแค่ตัวเลขสรุป) → {"pig": "...", "cat": "...", ...}
pub async fn ai_lines(st: AppState, lang: &str, facts: &str) -> Result<std::collections::HashMap<String, String>, String> {
    #[derive(serde::Deserialize)]
    struct R { lines: std::collections::HashMap<String, String> }
    let r: R = call(st, M::Post, "/api/ai/lines", to_json(&serde_json::json!({ "lang": lang, "facts": facts }))?).await?;
    Ok(r.lines)
}

/// AI (คุณฮูก) เล่าเรื่องเงินประจำเดือนจากตัวเลขที่แอปคิดไว้
pub async fn ai_month(st: AppState, lang: &str, facts: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct R { story: String }
    let r: R = call(st, M::Post, "/api/ai/month", to_json(&serde_json::json!({ "lang": lang, "facts": facts }))?).await?;
    Ok(r.story)
}
