//! ลูกเล่นการเคลื่อนไหวที่ CSS ทำเองไม่ได้
//!
//! - `count_up`: ตัวเลขเงิน "วิ่ง" จากค่าเก่าไปค่าใหม่ (เช่น จดรายจ่ายแล้วกลับหน้าหลัก ยอดคงเหลือค่อยๆ ลดลง)
//! - `page_direction`: หน้าใหม่ควรเลื่อนเข้ามาจากทางไหน ให้สัมพันธ์กับตำแหน่งปุ่มในเมนูล่าง

use crate::i18n;
use crate::state::Tab;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;

/// ผู้ใช้ตั้งค่าเครื่องว่า "ลดการเคลื่อนไหว" ไว้ไหม (ตั้งค่า → การช่วยการเข้าถึง) — ถ้าใช่ ไม่เล่นแอนิเมชัน
pub fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

thread_local! {
    /// ยอดที่โชว์ครั้งล่าสุด (ไว้เป็นจุดเริ่มของการวิ่งครั้งถัดไป)
    static LAST: Cell<Option<f64>> = const { Cell::new(None) };
    /// เลขรุ่นของการวิ่ง: เริ่มรอบใหม่เมื่อไหร่ รอบเก่าจะหยุดเอง (กันสองรอบแย่งกันเขียนตัวเลข)
    static RUN: Cell<u32> = const { Cell::new(0) };
}

const COUNT_MS: f64 = 650.0;

/// ให้ตัวเลขใน element `id` วิ่งไปหา `to` — คืนค่าที่ควรแสดง "ตอนเริ่ม" (ค่าเก่า ถ้าจะวิ่ง / ค่าใหม่ ถ้าไม่วิ่ง)
pub fn count_up(id: &'static str, to: f64) -> f64 {
    let from = LAST.with(|l| l.replace(Some(to)));
    let run = RUN.with(|r| {
        r.set(r.get().wrapping_add(1));
        r.get()
    });
    let Some(from) = from.filter(|f| (f - to).abs() >= 0.005) else { return to };
    if i18n::is_hidden() || reduced_motion() {
        return to;
    }
    let Some(win) = web_sys::window() else { return to };
    let start = js_sys::Date::now();
    // ฟังก์ชันที่เรียกตัวเองทุกเฟรม (≈60 ครั้ง/วินาที) ผ่าน requestAnimationFrame
    type TickHandle = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;
    let tick: TickHandle = Rc::new(RefCell::new(None));
    let again = tick.clone();
    *tick.borrow_mut() = Some(Closure::new(move || {
        let done = || {
            again.borrow_mut().take(); // ปล่อยหน่วยความจำของ closure
        };
        if RUN.with(|r| r.get()) != run {
            return done();
        }
        let Some(el) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id(id)) else {
            return done();
        };
        let t = ((js_sys::Date::now() - start) / COUNT_MS).min(1.0);
        // ease-out: เร็วตอนต้น ค่อยๆ ช้าลงตอนใกล้ถึง
        let eased = 1.0 - (1.0 - t).powi(3);
        let v = from + (to - from) * eased;
        el.set_inner_html(&i18n::money_big(if t >= 1.0 { to } else { v.round() }).0);
        if t >= 1.0 {
            return done();
        }
        if let (Some(w), Some(cb)) = (web_sys::window(), again.borrow().as_ref()) {
            let _ = w.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    }));
    if let Some(cb) = tick.borrow().as_ref() {
        let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
    }
    from
}

/// ตำแหน่งของแท็บหลักในเมนูล่าง (ซ้าย → ขวา) — หน้าย่อยไม่มีตำแหน่ง
pub fn nav_index(t: Tab) -> Option<usize> {
    match t {
        Tab::Home => Some(0),
        Tab::Stats => Some(1),
        Tab::Add => Some(2),
        Tab::History => Some(3),
        Tab::Settings => Some(4),
        _ => None,
    }
}

/// หน้าใหม่เลื่อนเข้าจากทางไหน
/// - แท็บหลัก → แท็บหลัก: ตามทิศของปุ่ม (ไปปุ่มขวา = เข้าจากขวา)
/// - เข้าหน้าย่อย (เช่น ยืม-คืน): เข้าจากขวา เหมือน "เปิดลึกเข้าไป"
/// - กลับจากหน้าย่อย: เข้าจากซ้าย เหมือน "ถอยกลับ"
pub fn page_direction(from: Tab, to: Tab) -> &'static str {
    match (nav_index(from), nav_index(to)) {
        (Some(a), Some(b)) if b < a => "from-left",
        (None, Some(_)) => "from-left",
        _ => "from-right",
    }
}
