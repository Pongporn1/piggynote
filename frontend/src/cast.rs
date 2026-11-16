//! ทีมงานกระปุกจด — สัตว์แต่ละตัวมีหน้าที่ของตัวเอง และประจำอยู่ในพื้นที่ของตัวเองเสมอ
//!
//! | ตัวละคร        | หน้าที่            | ประจำอยู่ที่                          |
//! |----------------|--------------------|---------------------------------------|
//! | น้องหมู        | เจ้าของกระปุก      | หน้าล็อกอิน, หัวแอป                    |
//! | แม่หมอเหมียว   | ฝ่ายพยากรณ์        | การ์ด "พอใช้ถึง" และการ์ดสมองหมู       |
//! | คุณฮูก         | ฝ่ายบัญชี          | หน้าสถิติ, หน้าประวัติ                 |
//! | โค้ชชิบะ       | ฝ่ายวินัย          | แผนคำแนะนำ, หน้าวินัยการเงิน           |
//! | น้องต่าย       | เลขาจดบันทึก       | หน้าจด                                 |
//! | กระรอกน้อย     | ฝ่ายเงินออม        | หน้าเป้าออมเงิน                        |
//! | พี่สลอธ        | ฝ่ายใจเย็น         | หน้าพักก่อนซื้อ                        |
//! | คุณจิ้งจอก     | ฝ่ายยืม-คืน        | หน้ายืม/ให้ยืม                         |
//! | ลุงเต่า        | ผู้ดูแลปฏิทิน      | หน้าประจำ/ล่วงหน้า                     |
//! | แรคคูน         | ช่างภาพใบเสร็จ     | หน้าสแกนใบเสร็จ                        |
//!
//! ภาพ (SVG) และการเคลื่อนไหว (CSS) สร้างจากสคริปต์ tools/gen_cast.py — ไฟล์ SVG ถูกฝังเข้าแอปตอน build

use crate::i18n::{tr, Lang};
use crate::state::use_app;
use leptos::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Pig,
    Cat,
    Owl,
    Shiba,
    Rabbit,
    Squirrel,
    Sloth,
    Fox,
    Turtle,
    Raccoon,
}

pub const TEAM: [Who; 10] =
    [Who::Pig, Who::Cat, Who::Owl, Who::Shiba, Who::Rabbit, Who::Squirrel, Who::Sloth, Who::Fox, Who::Turtle, Who::Raccoon];

impl Who {
    /// ภาพ SVG พร้อมแอนิเมชัน ใส่สกินตามที่ระบุ (None = ชุดปกติ)
    pub fn svg(self, l: Lang, skin: Option<crate::skin::Skin>, vital: Option<crate::vital::Vital>) -> String {
        crate::skin::dress(&self.raw(l), self, skin, vital)
    }
    /// ภาพดิบที่ยังมีตำแหน่งเสียบสกิน
    fn raw(self, l: Lang) -> String {
        match self {
            Who::Pig => crate::mascot::raw(l),
            Who::Cat => include_str!("cast/cat.svg").into(),
            Who::Owl => include_str!("cast/owl.svg").into(),
            Who::Shiba => include_str!("cast/shiba.svg").into(),
            Who::Rabbit => include_str!("cast/rabbit.svg").into(),
            Who::Squirrel => include_str!("cast/squirrel.svg").into(),
            Who::Sloth => include_str!("cast/sloth.svg").into(),
            Who::Fox => include_str!("cast/fox.svg").into(),
            Who::Turtle => include_str!("cast/turtle.svg").into(),
            Who::Raccoon => include_str!("cast/raccoon.svg").into(),
        }
    }
    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Who::Pig => tr(l, "น้องหมู", "Piggy"),
            Who::Cat => tr(l, "แม่หมอเหมียว", "Madam Meow"),
            Who::Owl => tr(l, "คุณฮูก", "Mr. Hoot"),
            Who::Shiba => tr(l, "โค้ชชิบะ", "Coach Shiba"),
            Who::Rabbit => tr(l, "น้องต่าย", "Bun"),
            Who::Squirrel => tr(l, "กระรอกน้อย", "Nutty"),
            Who::Sloth => tr(l, "พี่สลอธ", "Slo"),
            Who::Fox => tr(l, "คุณจิ้งจอก", "Mr. Fox"),
            Who::Turtle => tr(l, "ลุงเต่า", "Uncle Turtle"),
            Who::Raccoon => tr(l, "แรคคูน", "Snap"),
        }
    }
    pub fn role(self, l: Lang) -> &'static str {
        match self {
            Who::Pig => tr(l, "เจ้าของกระปุก", "Keeper of the bank"),
            Who::Cat => tr(l, "ฝ่ายพยากรณ์", "Forecasting"),
            Who::Owl => tr(l, "ฝ่ายบัญชี", "Accounting"),
            Who::Shiba => tr(l, "ฝ่ายวินัย", "Discipline coach"),
            Who::Rabbit => tr(l, "เลขาจดบันทึก", "Note-taking secretary"),
            Who::Squirrel => tr(l, "ฝ่ายเงินออม", "Savings"),
            Who::Sloth => tr(l, "ฝ่ายใจเย็น", "Patience dept."),
            Who::Fox => tr(l, "ฝ่ายยืม-คืน", "Loans desk"),
            Who::Turtle => tr(l, "ผู้ดูแลปฏิทิน", "Calendar keeper"),
            Who::Raccoon => tr(l, "ช่างภาพใบเสร็จ", "Receipt photographer"),
        }
    }
    /// คำพูดประจำตัว
    pub fn line(self, l: Lang) -> &'static str {
        match self {
            Who::Pig => tr(l, "กินเก่ง แต่เก็บเก่งกว่า!", "I eat a lot — but I save even more!"),
            Who::Cat => tr(l, "ลูกแก้วบอกว่า… เงินของเธอจะเป็นแบบนี้นะ", "The crystal ball says… here's your money's future"),
            Who::Owl => tr(l, "ตัวเลขทุกตัว ผมตรวจให้แล้วครับ", "Every number here is checked and filed"),
            Who::Shiba => tr(l, "วันละนิด ทำได้แน่! โฮ่ง!", "A little every day — you've got this! Woof!"),
            Who::Rabbit => tr(l, "บอกมาเลย เดี๋ยวจดให้!", "Tell me, I'll jot it down!"),
            Who::Squirrel => tr(l, "เก็บทีละเหรียญ เดี๋ยวก็เต็มโพรง", "One coin at a time fills the nest"),
            Who::Sloth => tr(l, "อยากได้เหรอ… รอ 24 ชั่วโมงก่อนน้า…", "Want it? Let's… wait… 24 hours… first"),
            Who::Fox => tr(l, "ใครยืมใคร เท่าไหร่ ผมจำได้หมด", "Who owes whom, and how much — I remember it all"),
            Who::Turtle => tr(l, "ถึงวันเมื่อไหร่ ลุงจัดการให้เอง", "When the day comes, leave it to me"),
            Who::Raccoon => tr(l, "ยื่นใบเสร็จมา แชะเดียวจบ!", "Hand me the receipt — one snap and done!"),
        }
    }
}

/// ตัวละครอย่างเดียว (ไม่มีกรอบคำพูด) — `size` คือความกว้างเป็นพิกเซล
/// ใส่สกินและอารมณ์ตามสภาพเงินตอนนี้อัตโนมัติ (ถ้าล็อกอินแล้ว) — เปลี่ยนเองเมื่อสถานะเปลี่ยน
pub fn sticker(who: Who, l: Lang, size: u32) -> impl IntoView {
    let skin = use_context::<crate::skin::Current>().map(|c| c.0.get());
    let vital = use_context::<crate::vital::Current>().map(|c| c.0.get());
    dressed(who, l, size, skin, vital)
}

/// ตัวละครใส่สกิน/อารมณ์ที่กำหนดเอง — คลาส vit-* บอก CSS ให้เล่นท่าทางทั้งตัวตามพลังชีวิต
pub fn dressed(who: Who, l: Lang, size: u32, skin: Option<crate::skin::Skin>, vital: Option<crate::vital::Vital>) -> impl IntoView {
    let cls = format!("buddy-pic vit-{}", vital.map(|v| v.id()).unwrap_or("fine"));
    view! { <span class=cls style=format!("--bd:{size}px") inner_html=who.svg(l, skin, vital)></span> }
}

/// ตัวละครประจำหน้า: ยืนคู่กับกรอบคำพูด (ชื่อ · หน้าที่ + คำพูด)
/// `say` = คำพูดเฉพาะหน้านี้ (ไทย, อังกฤษ) — ไม่ใส่จะใช้คำพูดประจำตัว
#[component]
pub fn Buddy(who: Who, #[prop(optional)] say: Option<(&'static str, &'static str)>) -> impl IntoView {
    let st = use_app();
    view! {
        <div class="buddy">
            {move || sticker(who, st.lang.get(), 100)}
            <div class="buddy-bubble">
                <b>{move || who.name(st.lang.get())}</b>
                <small class="muted">{move || format!(" · {}", who.role(st.lang.get()))}</small>
                <p>{move || {
                    let l = st.lang.get();
                    // แรงหมด: พูดขอความช่วยเหลือแทนคำพูดประจำตัว
                    let plea = use_context::<crate::vital::Current>().and_then(|c| c.0.get().plea(l));
                    plea.unwrap_or_else(|| say.map(|(th, en)| tr(l, th, en)).unwrap_or_else(|| who.line(l)))
                }}</p>
            </div>
        </div>
    }
}

/// การ์ด "ทีมงานกระปุกจด" ในหน้าตั้งค่า: แนะนำทุกตัวพร้อมหน้าที่
#[component]
pub fn TeamCard() -> impl IntoView {
    let st = use_app();
    view! {
        <div class="card team-card">
            <h3 class="hand">{move || tr(st.lang.get(), "ทีมงานกระปุกจด", "The PiggyNote team")}</h3>
            <p class="muted small">{move || tr(st.lang.get(), "แต่ละตัวมีหน้าที่ของตัวเอง เจอได้ประจำที่หน้าของเขา", "Everyone has a job — you'll find each of them at their own desk")}</p>
            <div class="team-grid">
                {move || {
                    let l = st.lang.get();
                    TEAM.iter().map(|w| view! {
                        <div class="team-member">
                            {sticker(*w, l, 86)}
                            <b>{w.name(l)}</b>
                            <small class="muted">{w.role(l)}</small>
                        </div>
                    }).collect_view()
                }}
            </div>
        </div>
    }
}

/// สถานะ "แผ่นถามกระปุกเปิดอยู่ไหม" — แชร์ผ่าน context ให้ปุ่มที่หน้าอื่นสั่งเปิดได้ด้วย
#[derive(Clone, Copy)]
pub struct AskOpen(pub RwSignal<bool>);

/// แม่หมอเหมียวเกาะขอบจอขวาทุกหน้า แตะแล้วเปิดแผ่น "ถามกระปุก" ขึ้นมาถามได้ทันที
#[component]
pub fn AskBuddy() -> impl IntoView {
    let st = use_app();
    let open = expect_context::<AskOpen>().0;
    let tap = move |_| open.update(|o| *o = !*o);
    // PC/iPad มีคีย์บอร์ด: กด Esc เพื่อปิดแชต
    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && open.get_untracked() {
            open.set(false);
        }
    });
    on_cleanup(move || esc.remove());
    // เลื่อนจอลง (กำลังอ่านรายการ) → แมวหลบออกขอบจอ ไม่บังตัวเลข / เลื่อนขึ้นหรือหยุดเลื่อน → กลับมา
    let tucked = RwSignal::new(false);
    let last_y = StoredValue::new(0.0_f64);
    let idle = StoredValue::new(0_u32);
    let scroll = window_event_listener(leptos::ev::scroll, move |_| {
        let y = web_sys::window().and_then(|w| w.scroll_y().ok()).unwrap_or(0.0);
        let dy = y - last_y.get_value();
        last_y.set_value(y);
        if dy > 4.0 && y > 80.0 {
            tucked.set(true);
        } else if dy < -4.0 || y <= 80.0 {
            tucked.set(false);
        }
        // หยุดเลื่อน 1.2 วินาที → กลับมาให้กดได้
        let n = idle.get_value().wrapping_add(1);
        idle.set_value(n);
        set_timeout(move || { if idle.try_get_value() == Some(n) { tucked.try_set(false); } }, std::time::Duration::from_millis(1200));
    });
    on_cleanup(move || scroll.remove());
    view! {
        <button class="ask-fab" class:hide=move || open.get() class:tucked=move || tucked.get() on:click=tap
            aria-label=move || tr(st.lang.get(), "ถามกระปุก", "Ask Piggy")>
            <span class="ask-fab-tip">{move || tr(st.lang.get(), "ถาม?", "Ask?")}</span>
            {move || sticker(Who::Cat, st.lang.get(), 70)}
        </button>
        // แผ่นแชต: สร้างเฉพาะตอนเปิด แต่บทสนทนาเก็บใน context (pages::ask::Chat) จึงไม่หาย
        <Show when=move || open.get()>
            <div class="modal-back ask-back" on:click=move |_| open.set(false)>
                // stop_propagation: แตะในแผ่นต้องไม่ทะลุไปปิดฉากหลัง
                <div class="ask-sheet" on:click=move |ev| ev.stop_propagation()>
                    <button class="icon-btn ask-close" aria-label=move || tr(st.lang.get(), "ปิด", "Close")
                        on:click=move |_| open.set(false)>"✕"</button>
                    <crate::pages::ask::AskPiggy/>
                </div>
            </div>
        </Show>
    }
}
