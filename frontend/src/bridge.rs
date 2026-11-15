//! เรียกฟังก์ชัน JavaScript ใน index.html (window.piggyPush / window.piggySaveFile)
//!
//! ทำไมไม่เขียนด้วย web-sys ล้วนๆ? API แจ้งเตือนต้องใช้หลายขั้น และ iPhone ต้องการให้
//! Notification.requestPermission() ถูกเรียก "ตรงจากการกดปุ่ม" — เขียนใน JS สั้นและชัวร์กว่า

use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = piggyPush, js_name = status)]
    fn js_push_status() -> js_sys::Promise;
    #[wasm_bindgen(js_namespace = piggyPush, js_name = enable)]
    fn js_push_enable(key: &str) -> js_sys::Promise;
    #[wasm_bindgen(js_namespace = piggyPush, js_name = disable)]
    fn js_push_disable() -> js_sys::Promise;
    #[wasm_bindgen(js_name = piggySaveFile)]
    fn js_save_file(name: &str, text: &str, mime: &str) -> js_sys::Promise;
}

/// สถานะแจ้งเตือนในเครื่องนี้
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushStatus {
    On,
    Off,
    /// ผู้ใช้กดไม่อนุญาตไว้ ต้องไปเปิดในตั้งค่าเครื่อง
    Denied,
    /// iPhone: ต้อง "เพิ่มไปยังหน้าจอโฮม" ก่อนถึงจะใช้แจ้งเตือนได้
    Install,
    Unsupported,
}

fn err_text(e: JsValue) -> String {
    js_sys::Reflect::get(&e, &"message".into()).ok().and_then(|m| m.as_string()).unwrap_or_else(|| format!("{e:?}"))
}

pub async fn push_status() -> PushStatus {
    match JsFuture::from(js_push_status()).await.ok().and_then(|v| v.as_string()).as_deref() {
        Some("on") => PushStatus::On,
        Some("off") => PushStatus::Off,
        Some("denied") => PushStatus::Denied,
        Some("install") => PushStatus::Install,
        _ => PushStatus::Unsupported,
    }
}

/// ขั้นที่ 1 — ต้องเรียก "ตรงๆ ในตัวจัดการการกด" (ห้ามมี await ก่อนหน้า)
/// เพราะ iPhone จะถามสิทธิ์แจ้งเตือนได้เฉพาะตอนที่ผู้ใช้เพิ่งแตะหน้าจอ
pub fn push_enable_start(key: &str) -> js_sys::Promise {
    js_push_enable(key)
}

/// ขั้นที่ 2 — รอผล คืน subscription JSON ไว้ส่งให้เซิร์ฟเวอร์
pub async fn push_enable_finish(p: js_sys::Promise) -> Result<String, String> {
    let v = JsFuture::from(p).await.map_err(err_text)?;
    v.as_string().ok_or_else(|| "no subscription".into())
}

/// ยกเลิกในเครื่องนี้ → คืน endpoint ที่ต้องลบออกจากเซิร์ฟเวอร์
pub async fn push_disable() -> Option<String> {
    JsFuture::from(js_push_disable()).await.ok().and_then(|v| v.as_string())
}

/// บันทึก/แชร์ไฟล์ข้อความ
pub async fn save_file(name: &str, text: &str, mime: &str) -> Result<(), String> {
    JsFuture::from(js_save_file(name, text, mime)).await.map(|_| ()).map_err(err_text)
}
