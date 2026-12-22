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
    /// ชื่อย่อภาษาอังกฤษ (ใช้เป็นคีย์คำพูดประจำวันจาก AI)
    pub fn key(self) -> &'static str {
        match self {
            Who::Pig => "pig",
            Who::Cat => "cat",
            Who::Owl => "owl",
            Who::Shiba => "shiba",
            Who::Rabbit => "rabbit",
            Who::Squirrel => "squirrel",
            Who::Sloth => "sloth",
            Who::Fox => "fox",
            Who::Turtle => "turtle",
            Who::Raccoon => "raccoon",
        }
    }
    pub fn from_key(k: &str) -> Option<Who> {
        TEAM.iter().copied().find(|w| w.key() == k)
    }
    /// ชื่อที่ใช้เรียกด้วย @ (ชื่อเต็ม ชื่อสั้น ภาษาอังกฤษ) — เรียงยาวไปสั้นตอนจับคู่
    pub fn aliases(self) -> &'static [&'static str] {
        match self {
            Who::Pig => &["น้องหมู", "หมู", "piggy", "pig"],
            Who::Cat => &["แม่หมอเหมียว", "แม่หมอ", "เหมียว", "meow", "cat"],
            Who::Owl => &["คุณฮูก", "ฮูก", "hoot", "owl"],
            Who::Shiba => &["โค้ชชิบะ", "ชิบะ", "โค้ช", "shiba", "coach"],
            Who::Rabbit => &["น้องต่าย", "ต่าย", "bun", "rabbit"],
            Who::Squirrel => &["กระรอกน้อย", "กระรอก", "nutty", "squirrel"],
            Who::Sloth => &["พี่สลอธ", "สลอธ", "slo", "sloth"],
            Who::Fox => &["คุณจิ้งจอก", "จิ้งจอก", "fox"],
            Who::Turtle => &["ลุงเต่า", "เต่า", "turtle"],
            Who::Raccoon => &["แรคคูน", "snap", "raccoon"],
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
    pub fn custom_name(self, st: crate::state::AppState) -> Option<String> {
        st.profile.try_with(|p| p.as_ref().and_then(|p| p.discipline.buddy_names.get(self.key()).cloned())).flatten()
    }
    pub fn display_name(self, st: crate::state::AppState, l: Lang) -> String {
        if let Some(custom) = self.custom_name(st) {
            return custom;
        }
        if st.pack.try_get().is_some_and(|p| p.is_pokemon()) {
            crate::pack::poke_name(self, l).into()
        } else {
            self.name(l).into()
        }
    }
    pub fn display_role(self, st: crate::state::AppState, l: Lang) -> &'static str {
        if st.pack.try_get().is_some_and(|p| p.is_pokemon()) {
            crate::pack::poke_role(self, l)
        } else {
            self.role(l)
        }
    }
    pub fn display_line(self, st: crate::state::AppState, l: Lang) -> &'static str {
        if st.pack.try_get().is_some_and(|p| p.is_pokemon()) {
            crate::pack::poke_line(self, l)
        } else {
            self.line(l)
        }
    }
    /// รวมชื่อเรียก @ ทั้งชุดคลาสสิกและชุดโปเกม่อน
    pub fn all_aliases(self) -> impl Iterator<Item = &'static str> {
        self.aliases()
            .iter()
            .copied()
            .chain(crate::pack::poke_aliases(self).iter().copied())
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
    sticker_anim(who, l, size, None)
}

/// ตัวละครพร้อมบังคับท่าอนิเมชั่น (ใช้ในหน้าหลัก/หน้าย่อย — สุ่มเจอโปเกม่อนได้ทุกตัว #001–#1025)
pub fn sticker_anim(who: Who, l: Lang, size: u32, anim: Option<crate::pack::PokeAnim>) -> impl IntoView {
    // try_get: ตอนออกจากระบบ หน้าหลักถูกรื้อก่อน ตัวละครที่ยังวาดค้างอยู่จะได้ไม่พังเพราะอ่านค่าที่ถูกลบไปแล้ว
    let skin = use_context::<crate::skin::Current>().and_then(|c| c.0.try_get());
    let vital = use_context::<crate::vital::Current>().and_then(|c| c.0.try_get());
    dressed_with_mode(who, l, size, skin, vital, anim, true)
}

/// ตัวละครประจำบทบาทแบบไม่สุ่มเปลี่ยนตัว (ใช้ในห้องแชตให้รูปตรงกับชื่อ @พิคาชู / @เอสเปียน ที่กำลังพูด)
pub fn sticker_anim_fixed(who: Who, l: Lang, size: u32, anim: Option<crate::pack::PokeAnim>) -> impl IntoView {
    let skin = use_context::<crate::skin::Current>().and_then(|c| c.0.try_get());
    let vital = use_context::<crate::vital::Current>().and_then(|c| c.0.try_get());
    dressed_with_mode(who, l, size, skin, vital, anim, false)
}

/// ตัวละครใส่สกิน/อารมณ์ที่กำหนดเอง — คลาส vit-* บอก CSS ให้เล่นท่าทางทั้งตัวตามพลังชีวิต
/// โหมดธีม Pokémon: รองรับ 3 สไตล์ทั้งแอป (`Live3D` + Shiny / `ActionPmd` 5 ท่า / `Art`)
#[allow(dead_code)]
pub fn dressed(who: Who, l: Lang, size: u32, skin: Option<crate::skin::Skin>, vital: Option<crate::vital::Vital>) -> impl IntoView {
    dressed_with_mode(who, l, size, skin, vital, None, true)
}

#[allow(dead_code)]
pub fn dressed_with(
    who: Who,
    l: Lang,
    size: u32,
    skin: Option<crate::skin::Skin>,
    vital: Option<crate::vital::Vital>,
    anim_override: Option<crate::pack::PokeAnim>,
) -> impl IntoView {
    dressed_with_mode(who, l, size, skin, vital, anim_override, true)
}

fn dressed_with_mode(
    who: Who,
    l: Lang,
    size: u32,
    skin: Option<crate::skin::Skin>,
    vital: Option<crate::vital::Vital>,
    anim_override: Option<crate::pack::PokeAnim>,
    wild: bool,
) -> impl IntoView {
    use crate::pack::{
        poke_3d_url, poke_art_url, poke_is_shiny, poke_pmd_box, poke_pmd_meta, poke_pmd_url, poke_type, PokeAnim,
        PokeStyle,
    };
    use crate::pokedex;
    let app_st = use_context::<crate::state::AppState>();
    move || {
        let is_poke = app_st.and_then(|s| s.pack.try_get()).is_some_and(|p| p.is_pokemon());
        if is_poke {
            let style = app_st.and_then(|s| s.poke_style.try_get()).unwrap_or(PokeStyle::Live3D);
            let skin_id = skin.map(|s| s.id()).unwrap_or("none");
            let vit_id = vital.map(|v| v.id()).unwrap_or("fine");
            let anim = anim_override.unwrap_or_else(|| PokeAnim::from_state(skin, vital));
            match style {
                PokeStyle::ActionPmd => {
                    let pmd_who = if wild {
                        app_st.map(|s| s.active_pmd_who(who)).unwrap_or(who)
                    } else {
                        who
                    };
                    let (_, _, type_hex) = poke_type(pmd_who, l);
                    let (frames, fw, fh, dur_ms) = poke_pmd_meta(pmd_who, anim);
                    let (bw, bh) = poke_pmd_box(fw, fh, size);
                    let src = poke_pmd_url(pmd_who, anim);
                    let cls = format!("buddy-pic poke-buddy is-pmd skin-{skin_id} vit-{vit_id} anim-{}", anim.key());
                    view! {
                        <span class=cls style=format!("--bd:{size}px;--ptype:{type_hex}")>
                            <span class="poke-pmd" style=format!("width:{bw}px;height:{bh}px")>
                                <img
                                    class=format!("poke-pmd-strip pf-{frames}")
                                    style=format!("animation-duration:{dur_ms}ms")
                                    src=src
                                    alt=""
                                    decoding="async"
                                />
                            </span>
                        </span>
                    }
                    .into_any()
                }
                PokeStyle::Live3D | PokeStyle::Art => {
                    if wild {
                        let clk = app_st.and_then(|s| s.clock.try_get()).unwrap_or_else(crate::i18n::clock);
                        let seed = app_st.and_then(|s| s.poke_seed.try_get()).unwrap_or(0);
                        let id = pokedex::encounter_id(who, clk.today, clk.minute, seed);
                        let sp = pokedex::species(id);
                        let (_, _, type_hex) = pokedex::type_meta(sp.type_id, l);
                        let shiny = poke_is_shiny(skin) || pokedex::encounter_is_wild_shiny(id, clk.today, clk.minute, seed);
                        let (src, is_3d_anim) = pokedex::sprite_url(id, style, shiny);
                        let mode_cls = if is_3d_anim { "is-3d" } else { "is-art" };
                        let cls = format!(
                            "buddy-pic poke-buddy {mode_cls}{} skin-{skin_id} vit-{vit_id} anim-{}",
                            if shiny { " is-shiny" } else { "" },
                            anim.key()
                        );
                        view! {
                            <span class=cls style=format!("--bd:{size}px;--ptype:{type_hex}")>
                                <img
                                    class="poke-sprite"
                                    src=src
                                    alt=""
                                    decoding="async"
                                    on:error=move |ev| pokedex::handle_sprite_error(ev, id, who, style, shiny)
                                />
                                {shiny.then(|| view! { <span class="poke-shiny-tag" aria-hidden="true">"✨"</span> })}
                            </span>
                        }
                        .into_any()
                    } else {
                        let (_, _, type_hex) = poke_type(who, l);
                        let shiny = poke_is_shiny(skin);
                        match style {
                            PokeStyle::Live3D => {
                                let cls = format!(
                                    "buddy-pic poke-buddy is-3d{} skin-{skin_id} vit-{vit_id} anim-{}",
                                    if shiny { " is-shiny" } else { "" },
                                    anim.key()
                                );
                                view! {
                                    <span class=cls style=format!("--bd:{size}px;--ptype:{type_hex}")>
                                        <img class="poke-sprite" src=poke_3d_url(who, shiny) alt="" decoding="async"/>
                                        {shiny.then(|| view! { <span class="poke-shiny-tag" aria-hidden="true">"✨"</span> })}
                                    </span>
                                }
                                .into_any()
                            }
                            _ => {
                                let cls = format!("buddy-pic poke-buddy is-art skin-{skin_id} vit-{vit_id} anim-{}", anim.key());
                                view! {
                                    <span class=cls style=format!("--bd:{size}px;--ptype:{type_hex}")>
                                        <img class="poke-sprite" src=poke_art_url(who) alt="" decoding="async"/>
                                    </span>
                                }
                                .into_any()
                            }
                        }
                    }
                }
            }
        } else {
            let cls = format!("buddy-pic vit-{}", vital.map(|v| v.id()).unwrap_or("fine"));
            view! { <span class=cls style=format!("--bd:{size}px") inner_html=who.svg(l, skin, vital)></span> }.into_any()
        }
    }
}

/// ตัวละครประจำหน้า: ยืนคู่กับกรอบคำพูด (ชื่อ · หน้าที่ + คำพูด)
/// `say` = คำพูดเฉพาะหน้านี้ (ไทย, อังกฤษ) — ไม่ใส่จะใช้คำพูดประจำตัว
#[component]
pub fn Buddy(who: Who, #[prop(optional)] say: Option<(&'static str, &'static str)>) -> impl IntoView {
    let st = use_app();
    let tapped = RwSignal::new(false);
    let tap_gen = StoredValue::new(0u32);
    let trigger_hop = move || {
        let n = tap_gen.get_value().wrapping_add(1);
        tap_gen.set_value(n);
        tapped.set(true);
        set_timeout(
            move || {
                if tap_gen.try_get_value() == Some(n) {
                    tapped.try_set(false);
                }
            },
            std::time::Duration::from_millis(1350),
        );
    };
    let on_tap = move |_| {
        if !st.pack.get_untracked().is_pokemon() {
            return;
        }
        trigger_hop();
    };
    let on_reroll = move |_| {
        st.reroll_wild_pokemon();
        trigger_hop();
    };
    let line_text = move |is_poke: bool| {
        let l = st.lang.get();
        let plea = use_context::<crate::vital::Current>()
            .and_then(|c| c.0.try_get())
            .and_then(|v| v.plea_for_pack(l, who, is_poke))
            .map(String::from);
        crate::lines::today(who, l)
            .or(plea)
            .unwrap_or_else(|| say.map(|(th, en)| tr(l, th, en)).unwrap_or_else(|| who.display_line(st, l)).to_string())
    };
    view! {
        {move || {
            let l = st.lang.get();
            if st.pack.get().is_pokemon() {
                let style = st.poke_style.get();
                let (dex, mon_name, type_lbl, type_hex) = match style {
                    crate::pack::PokeStyle::ActionPmd => {
                        let pw = st.active_pmd_who(who);
                        let (_, tl, hx) = crate::pack::poke_type(pw, l);
                        (crate::pack::poke_dex(pw).to_string(), crate::pack::poke_name(pw, l).to_string(), tl, hx)
                    }
                    _ => {
                        let id = st.active_poke_id(who);
                        let sp = crate::pokedex::species(id);
                        let (_, tl, hx) = crate::pokedex::type_meta(sp.type_id, l);
                        (crate::pokedex::dex_code(id), crate::pokedex::display_name(id, l).to_string(), tl, hx)
                    }
                };
                let is_tapped = tapped.get();
                let anim = is_tapped.then_some(crate::pack::PokeAnim::Hop);
                view! {
                    <div class="buddy poke-dialogue">
                        <button type="button" class="poke-portrait" class:poke-tapped=is_tapped
                            style=format!("--ptype:{type_hex}")
                            aria-label=mon_name.clone()
                            on:click=on_tap>
                            {sticker_anim(who, l, 74, anim)}
                            <span class="poke-shadow" aria-hidden="true"></span>
                            {is_tapped.then(|| view! { <span class="poke-burst" aria-hidden="true"></span> })}
                        </button>
                        <div class="buddy-bubble poke-box">
                            <div class="poke-dlg-head">
                                <span class="poke-dex-pill">{dex}</span>
                                <b>{mon_name}</b>
                                <span class="poke-type-tag" style=format!("--ptype:{type_hex}")>{type_lbl}</span>
                                <small class="muted poke-dlg-role">{who.display_role(st, l)}</small>
                                <button type="button" class="poke-reroll-mini"
                                    title=tr(l, "สุ่มเจอโปเกม่อนตัวใหม่", "Encounter another wild Pokémon")
                                    aria-label=tr(l, "สุ่มเจอโปเกม่อนตัวใหม่", "Encounter another wild Pokémon")
                                    on:click=on_reroll>
                                    "🎲"
                                </button>
                            </div>
                            <p>{line_text(true)}</p>
                            <span class="poke-dlg-next" aria-hidden="true">"▾"</span>
                        </div>
                    </div>
                }
                .into_any()
            } else {
                view! {
                    <div class="buddy">
                        {sticker(who, l, 100)}
                        <div class="buddy-bubble">
                            <b>{who.display_name(st, l)}</b>
                            <small class="muted">{format!(" · {}", who.display_role(st, l))}</small>
                            <p>{line_text(false)}</p>
                        </div>
                    </div>
                }
                .into_any()
            }
        }}
    }
}

/// การ์ด "ทีมงานกระปุกจด": แนะนำทุกตัวพร้อมหน้าที่ (ตอนนี้ซ่อนจากหน้าตั้งค่า — ใส่ <crate::cast::TeamCard/> กลับใน settings.rs เพื่อแสดงอีกครั้ง)
#[allow(dead_code)]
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
                            <b>{w.display_name(st, l)}</b>
                            <small class="muted">{w.display_role(st, l)}</small>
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

/// กำลังเล่นแอนิเมชันปิดหน้าแชต (เลื่อนลง) — หน้าแชตยังอยู่บนจอจนเล่นจบ แล้วค่อยรื้อออก
#[derive(Clone, Copy)]
pub struct AskClosing(pub RwSignal<bool>);

/// ตัวปิดหน้าแชตแบบมีแอนิเมชัน (ปุ่มย้อนกลับ / ปัดลง / Esc / แตะฉากหลังบนจอใหญ่)
/// เรียกตอนสร้าง component (อ่าน context ได้) แล้วเอาไปใช้ในปุ่มต่างๆ
pub fn chat_closer() -> impl Fn() + Copy + 'static {
    let open = use_context::<AskOpen>().map(|o| o.0);
    let closing = use_context::<AskClosing>().map(|c| c.0);
    move || {
        if let (Some(o), Some(c)) = (open, closing) {
            close_with(o, c);
        }
    }
}

fn close_with(open: RwSignal<bool>, closing: RwSignal<bool>) {
    if !open.get_untracked() || closing.get_untracked() {
        return;
    }
    closing.set(true);
    // ลดการเคลื่อนไหว: ปิดทันที
    let ms = if reduced_motion() { 0 } else { 260 };
    set_timeout(move || {
        open.try_set(false);
        closing.try_set(false);
    }, std::time::Duration::from_millis(ms));
}

fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
        .is_some_and(|m| m.matches())
}

/// แม่หมอเหมียวเกาะขอบจอขวาทุกหน้า แตะแล้วเปิดแผ่น "ถามกระปุก" ขึ้นมาถามได้ทันที
#[component]
pub fn AskBuddy() -> impl IntoView {
    let st = use_app();
    let open = expect_context::<AskOpen>().0;
    let closing = RwSignal::new(false);
    provide_context(AskClosing(closing));
    let close = move || close_with(open, closing);
    let tap = move |_| if open.get_untracked() { close() } else { open.set(true) };
    // PC/iPad มีคีย์บอร์ด: กด Esc เพื่อปิดแชต
    let esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && open.get_untracked() {
            close();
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
        <button class="ask-fab" class:poke-fab=move || st.pack.get().is_pokemon() class:hide=move || open.get() class:tucked=move || tucked.get() on:click=tap
            aria-label=move || tr(st.lang.get(), "ถามกระปุก", "Ask Piggy")>
            <span class="ask-fab-tip">{move || tr(st.lang.get(), "ถาม?", "Ask?")}</span>
            {move || if st.pack.get().is_pokemon() {
                view! { <span class="poke-fab-orb">{sticker(Who::Cat, st.lang.get(), 28)}</span> }.into_any()
            } else {
                sticker(Who::Cat, st.lang.get(), 44).into_any()
            }}
        </button>
        // หน้าแชต: มือถือ = เต็มจอ (เลื่อนขึ้นจากล่าง) · จอกว้าง = แผงด้านขวาเต็มความสูง
        // สร้างเฉพาะตอนเปิด แต่บทสนทนาเก็บใน context (pages::ask::Chat) จึงไม่หาย
        <Show when=move || open.get()>
            <ChatScreen closing=closing on_scrim=move || close()/>
        </Show>
    }
}

/// กรอบหน้าแชต: ฉากหลังมืด (จอกว้าง) + หน้าแชต ที่ยืดตามความสูงจอที่มองเห็นจริง
/// (มือถือเปิดแป้นพิมพ์ → visualViewport เตี้ยลง → ช่องพิมพ์ขยับขึ้นตาม ไม่โดนแป้นพิมพ์บัง)
#[component]
fn ChatScreen(closing: RwSignal<bool>, on_scrim: impl Fn() + Copy + 'static) -> impl IntoView {
    use wasm_bindgen::{closure::Closure, JsCast};
    let screen = NodeRef::<leptos::html::Div>::new();
    // ล็อกไม่ให้หน้าข้างหลังเลื่อนตามนิ้ว ระหว่างเปิดแชต
    // - body.chat-lock = overflow:hidden (พอสำหรับคอม/Android)
    // - Safari บน iPhone ไม่สน overflow:hidden เวลาปัดนิ้ว → ดักการปัดในหน้าแชตเอง:
    //   ปัดตรงที่ "ไม่มีอะไรให้เลื่อนแล้ว" (เช่น แชตข้อความน้อย หรือเลื่อนสุดขอบแล้ว) → กันไว้ ไม่ให้ไหลไปเลื่อนหน้าหลัง
    //   (ไม่ใช้วิธีตรึง body ด้วย position:fixed — บน iPhone ทำให้ปุ่มที่ติดขอบจอ เช่น ปุ่ม "จด"/กล้อง กดไม่ติดหลังปิดแชต)
    let body = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body());
    if let Some(b) = &body {
        let _ = b.class_list().add_1("chat-lock");
    }
    on_cleanup(move || {
        if let Some(b) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) {
            let _ = b.class_list().remove_1("chat-lock");
        }
    });
    let start = std::rc::Rc::new(std::cell::Cell::new((0.0_f64, 0.0_f64)));
    let on_start = {
        let start = start.clone();
        Closure::<dyn Fn(web_sys::TouchEvent)>::new(move |ev: web_sys::TouchEvent| {
            if let Some(t) = ev.touches().get(0) {
                start.set((t.client_x() as f64, t.client_y() as f64));
            }
        })
    };
    let on_move = Closure::<dyn Fn(web_sys::TouchEvent)>::new(move |ev: web_sys::TouchEvent| {
        let Some(t) = ev.touches().get(0) else { return };
        if ev.touches().length() > 1 {
            return; // สองนิ้ว (ซูม) ปล่อยไป
        }
        let (x0, y0) = start.get();
        let (dx, dy) = (t.client_x() as f64 - x0, t.client_y() as f64 - y0);
        let vertical = dy.abs() >= dx.abs();
        // ไล่จากจุดที่แตะขึ้นไปหากล่องที่ยังเลื่อนไปทางนั้นได้อีก — เจอ = ปล่อยให้เลื่อนตามปกติ
        let mut el = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        while let Some(e) = el {
            if e.class_list().contains("chat-screen") {
                break;
            }
            let style = web_sys::window().and_then(|w| w.get_computed_style(&e).ok().flatten());
            let ov = |k: &str| style.as_ref().and_then(|s| s.get_property_value(k).ok()).unwrap_or_default();
            if vertical {
                let can = matches!(ov("overflow-y").as_str(), "auto" | "scroll") || e.tag_name() == "TEXTAREA";
                let (top, max) = (e.scroll_top() as f64, (e.scroll_height() - e.client_height()) as f64);
                // นิ้วลง (dy>0) = เลื่อนขึ้น ต้องยังไม่ถึงบนสุด · นิ้วขึ้น = เลื่อนลง ต้องยังไม่ถึงล่างสุด
                if can && max > 1.0 && ((dy > 0.0 && top > 0.0) || (dy < 0.0 && top < max - 1.0)) {
                    return;
                }
            } else {
                let can = matches!(ov("overflow-x").as_str(), "auto" | "scroll");
                if can && e.scroll_width() > e.client_width() + 1 {
                    return;
                }
            }
            el = e.parent_element();
        }
        if ev.cancelable() {
            ev.prevent_default();
        }
    });
    {
        let opts = web_sys::AddEventListenerOptions::new();
        opts.set_passive(false);
        let (s_cb, m_cb) = (StoredValue::new_local(on_start), StoredValue::new_local(on_move));
        request_animation_frame(move || {
            if let Some(node) = screen.try_get_untracked().flatten() {
                let t: &web_sys::EventTarget = node.as_ref();
                s_cb.try_with_value(|cb| { let _ = t.add_event_listener_with_callback("touchstart", cb.as_ref().unchecked_ref()); });
                m_cb.try_with_value(|cb| { let _ = t.add_event_listener_with_callback_and_add_event_listener_options("touchmove", cb.as_ref().unchecked_ref(), &opts); });
            }
        });
        on_cleanup(move || {
            if let Some(node) = screen.try_get_untracked().flatten() {
                let t: &web_sys::EventTarget = node.as_ref();
                s_cb.try_with_value(|cb| { let _ = t.remove_event_listener_with_callback("touchstart", cb.as_ref().unchecked_ref()); });
                m_cb.try_with_value(|cb| { let _ = t.remove_event_listener_with_callback("touchmove", cb.as_ref().unchecked_ref()); });
            }
        });
    }
    let vv = web_sys::window().and_then(|w| js_sys::Reflect::get(&w, &"visualViewport".into()).ok()).filter(|v| !v.is_undefined() && !v.is_null());
    if let Some(vv) = vv {
        let fit = {
            let vv = vv.clone();
            move || {
                let num = |k: &str| js_sys::Reflect::get(&vv, &k.into()).ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
                if let Some(el) = screen.try_get_untracked().flatten() {
                    let _ = el.set_attribute("style", &format!("--vvh:{:.0}px;--vvt:{:.0}px", num("height"), num("offsetTop")));
                }
            }
        };
        fit();
        let cb = Closure::<dyn Fn()>::new(fit.clone());
        let target: web_sys::EventTarget = vv.clone().unchecked_into();
        let _ = target.add_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
        let _ = target.add_event_listener_with_callback("scroll", cb.as_ref().unchecked_ref());
        // วาดครั้งแรกหลัง node พร้อม
        request_animation_frame(fit);
        let cb = StoredValue::new_local(cb);
        on_cleanup(move || {
            cb.try_with_value(|cb| {
                let _ = target.remove_event_listener_with_callback("resize", cb.as_ref().unchecked_ref());
                let _ = target.remove_event_listener_with_callback("scroll", cb.as_ref().unchecked_ref());
            });
        });
    }
    view! {
        <div class="chat-scrim" class:out=move || closing.get() on:click=move |_| on_scrim()></div>
        <div class="chat-screen" class:out=move || closing.get() node_ref=screen role="dialog" aria-modal="true">
            <crate::pages::ask::AskPiggy/>
        </div>
    }
}
