//! พลังชีวิตของทีม — ทุกตัวมีชีวิตอยู่ได้ด้วยเงินในกระปุก
//!
//! เงินเยอะ → ร่าเริงเด้งดึ๋ง / เงินใกล้หมด → เหนื่อย อ่อนแรง สีซีด / เงินหมด → เป็นลมตาลาย
//! พอมีเงินเข้ามา ทุกตัวฟื้นกลับมาเอง
//!
//! อารมณ์แสดง 3 ทาง:
//! 1. ตา: ซ่อนตาเดิม แล้ววาดตาใหม่ตามอารมณ์ทับในกลุ่มหัว (ขยับตามหัว)
//! 2. เอฟเฟกต์รอบหัว: หัวใจ / ถอนหายใจ / น้ำตา / ดาวหมุนตาลาย
//! 3. ท่าทางทั้งตัว (CSS ที่ .vit-*): เด้ง / ห่อตัว / สั่น / ล้มเอียง + สีซีด

use crate::cast::Who;
use crate::i18n::{tr, Lang};
use crate::pages::Snapshot;
use piggy_core::plan::Projection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Vital {
    /// เงินหมด / ติดลบ — เป็นลม
    Fainted,
    /// เงินพอใช้อีกไม่เกิน 3 วัน — อ่อนแรง สั่น
    Weak,
    /// เริ่มไม่พอ หรือเหลือไม่เกิน 10 วัน — เหนื่อย
    Tired,
    /// ปกติ
    Fine,
    /// เงินพอใช้ยาวเกิน 45 วัน — ร่าเริงเต็มพลัง
    Thriving,
}

impl Vital {
    /// พลังชีวิตจากเงินในกระปุกตอนนี้
    pub fn pick(snap: &Snapshot) -> Vital {
        if snap.balance <= 0.0 || matches!(snap.projection, Projection::Broke) {
            return Vital::Fainted;
        }
        let days = match snap.projection {
            Projection::Until { days, .. } => Some(days),
            Projection::Beyond { .. } => Some(i64::MAX),
            _ => None,
        };
        match days {
            Some(d) if d <= 3 => Vital::Weak,
            Some(d) if d <= 10 => Vital::Tired,
            _ if snap.advice.is_some() => Vital::Tired,
            Some(d) if d >= 45 && !snap.over_today() => Vital::Thriving,
            _ => Vital::Fine,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Vital::Fainted => "fainted",
            Vital::Weak => "weak",
            Vital::Tired => "tired",
            Vital::Fine => "fine",
            Vital::Thriving => "thriving",
        }
    }

    /// หัวใจพลัง (เต็ม 5)
    pub fn hearts(self) -> usize {
        match self {
            Vital::Fainted => 0,
            Vital::Weak => 1,
            Vital::Tired => 2,
            Vital::Fine => 4,
            Vital::Thriving => 5,
        }
    }

    pub fn name(self, l: Lang) -> &'static str {
        match self {
            Vital::Fainted => tr(l, "หมดแรงเป็นลม", "Fainted"),
            Vital::Weak => tr(l, "อ่อนแรง", "Weak"),
            Vital::Tired => tr(l, "เริ่มเหนื่อย", "Tired"),
            Vital::Fine => tr(l, "สบายดี", "Doing fine"),
            Vital::Thriving => tr(l, "เต็มพลัง", "Full of energy"),
        }
    }

    /// คำพูดสำรองตอนแรงหมด ตามแพ็กธีม (Classic = กระปุกหมู, Pokémon = HP / Revive สไตล์เทรนเนอร์)
    pub fn plea_for_pack(self, l: Lang, who: crate::cast::Who, is_pokemon: bool) -> Option<&'static str> {
        if !is_pokemon {
            return self.plea(l, who);
        }
        const POKE_WEAK: [(&str, &str); 4] = [
            ("HP ของทีมใกล้หมดแล้ว… วันนี้ใช้เท่าที่จำเป็นนะเทรนเนอร์", "Team HP is getting low… only spend what you need today, Trainer"),
            ("ช่วงนี้พักฟื้นที่ Poké Center ก่อนนะ อะไรไม่ด่วนรอไว้ทีหลัง", "Let's rest at the Poké Center — hold off on non-urgent buys"),
            ("แถบ HP ขึ้นสีแดงแล้ว… พรุ่งนี้ลองลดรายจ่ายไปด้วยกันนะ", "HP bar is in the red… let's ease up on spending tomorrow"),
            ("ยังสู้ไหวอยู่! แต่ถ้าได้รายรับเข้ามาเติมพลังจะดีมากเลย", "Still hanging in! Some income would really restore our HP"),
        ];
        const POKE_FAINTED: [(&str, &str); 3] = [
            ("…HP เหลือ 0 แล้ว… เติมรายรับมาใช้ Revive ให้ทีมหน่อยนะ…", "…HP hit 0… add some income to Revive the team…"),
            ("…หมดแรงกลางทาง… บันทึกรายรับแล้วจะลุกขึ้นมาช่วยต่อ…", "…fainted on the route… log income and I'll jump back in…"),
            ("…ต้องกลับ Poké Center แล้ว… มีเงินเข้าเมื่อไหร่บอกด้วยนะ…", "…need a Poké Center… let me know when money arrives…"),
        ];
        let pool: &[(&str, &str)] = match self {
            Vital::Fainted => &POKE_FAINTED,
            Vital::Weak => &POKE_WEAK,
            _ => return None,
        };
        let seed = format!("{}{}", crate::i18n::today(), who.key()).bytes().fold(13u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let (th, en) = pool[seed as usize % pool.len()];
        Some(tr(l, th, en))
    }

    /// คำพูดสำรองตอนแรงหมด (ใช้เมื่อยังไม่มีคำพูดประจำวันจาก AI — ปกติ AI แต่งให้ตามพลังทีมอยู่แล้ว)
    /// มีหลายประโยค: แต่ละตัวพูดไม่เหมือนกัน และเปลี่ยนทุกวัน (เลือกจาก วันที่ + ชื่อตัวละคร)
    pub fn plea(self, l: Lang, who: crate::cast::Who) -> Option<&'static str> {
        const WEAK: [(&str, &str); 6] = [
            ("เงินใกล้หมดแล้ว… แรงจะไม่ไหวแล้วน้า", "Money's almost gone… I'm running out of strength"),
            ("ช่วงนี้ขอประหยัดหน่อยนะ ใกล้หมดแรงแล้ว", "Let's go easy for a bit — I'm nearly out of energy"),
            ("กระปุกเบาลงเยอะเลย… วันนี้ใช้เท่าที่จำเป็นนะ", "The piggy bank feels light… only spend what you need today"),
            ("ยังไหวอยู่! แต่ถ้าได้รายรับเพิ่มจะดีมากเลย", "Still hanging in there! Some income would help a lot"),
            ("เหนื่อยนิดหน่อย… พรุ่งนี้ลองใช้น้อยลงด้วยกันนะ", "A bit tired… let's try spending less tomorrow"),
            ("เงินเหลือน้อยแล้ว อะไรไม่ด่วนรอไว้ก่อนเนอะ", "Money's running low — let's hold off on non-urgent stuff"),
        ];
        const FAINTED: [(&str, &str); 4] = [
            ("…ไม่มีเงินเหลือเลย หมดแรงแล้ว ช่วยเติมรายรับให้หน่อยนะ…", "…no money left… I've fainted. Please add some income…"),
            ("…กระปุกว่างเปล่า… ขอรายรับมาชุบชีวิตหน่อย…", "…the piggy bank is empty… some income would revive me…"),
            ("…หมดแรงแล้ว… มีเงินเข้าเมื่อไหร่บอกด้วยนะ…", "…out of energy… tell me when money comes in…"),
            ("…เป็นลมแป๊บ… เติมรายรับแล้วจะลุกขึ้นมาช่วยต่อ…", "…fainted for a bit… add income and I'll be back to help…"),
        ];
        let pool: &[(&str, &str)] = match self {
            Vital::Fainted => &FAINTED,
            Vital::Weak => &WEAK,
            _ => return None,
        };
        // วันที่ (YYYY-MM-DD) + ชื่อตัวละคร → เลขสุ่มคงที่ทั้งวัน
        let seed = format!("{}{}", crate::i18n::today(), who.key()).bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let (th, en) = pool[seed as usize % pool.len()];
        Some(tr(l, th, en))
    }
}

/// สีเส้นตา: ตัวที่หน้าสีเข้ม (แมวดำ แรคคูนลายพราง) ใช้สีอ่อนให้เห็นชัด
fn eye_ink(who: Who) -> &'static str {
    match who {
        Who::Cat => "#ffe59a",
        Who::Raccoon => "#ffffff",
        _ => "#3b3355",
    }
}

/// ตำแหน่งตา (ซ้าย, ขวา) และขนาด ในพิกัดของภาพตัวละคร — หมูเห็นตาข้างเดียว
fn eyes(who: Who) -> (&'static [(f32, f32)], f32) {
    match who {
        Who::Pig => (&[(156.0, 121.0)], 1.3),
        Who::Cat => (&[(46.5, 53.0), (73.5, 53.0)], 1.05),
        Who::Owl => (&[(47.5, 57.0), (72.5, 57.0)], 1.25),
        Who::Shiba => (&[(47.0, 55.0), (73.0, 55.0)], 0.95),
        Who::Rabbit => (&[(47.0, 55.0), (73.0, 55.0)], 1.0),
        Who::Squirrel => (&[(50.0, 52.0), (74.0, 52.0)], 1.0),
        Who::Sloth => (&[(47.0, 51.0), (73.0, 51.0)], 0.85),
        Who::Fox => (&[(46.5, 51.0), (73.5, 51.0)], 0.95),
        Who::Turtle => (&[(52.0, 37.0), (68.0, 37.0)], 0.85),
        Who::Raccoon => (&[(46.0, 51.5), (74.0, 51.5)], 1.05),
    }
}

/// จุดเหนือหัว (สำหรับดาวตาลาย / หัวใจ) — ใช้หัวของสกินเป็นหลัก
fn crown_spot(who: Who) -> (f32, f32, f32) {
    match who {
        Who::Pig => (128.0, 70.0, 1.8),
        Who::Turtle => (60.0, 20.0, 0.8),
        Who::Rabbit => (60.0, 26.0, 0.95),
        _ => (60.0, 24.0, 1.0),
    }
}

/// ตาหนึ่งข้างตามอารมณ์ (พิกัดกลางตา, ขนาดตาปกติ ~ รัศมี 4) — `left` ใช้กลับด้านคิ้ว/น้ำตา
fn eye(v: Vital, left: bool) -> String {
    let flip = if left { 1.0 } else { -1.0 };
    match v {
        // ตายิ้ม ^ ^ + ประกายวิ้ง
        Vital::Thriving => format!(
            r##"<path d="M-4.4 1.6 Q0 -4.6 4.4 1.6" fill="none" stroke="#3b3355" stroke-width="2.6" stroke-linecap="round"/>
<path class="vt-glint" d="M{:.1} -6.5 l.8 -1.9 l.8 1.9 l1.9 .8 l-1.9 .8 l-.8 1.9 l-.8 -1.9 l-1.9 -.8 Z" fill="#ffd54f" stroke="#3b3355" stroke-width=".6"/>"##,
            3.6 * flip
        ),
        // ตาปรือ หนังตาตกครึ่งหนึ่ง + ถุงใต้ตา
        Vital::Tired => r##"<path d="M-4 -.2 A4 4 0 0 0 4 -.2 Z" fill="#3b3355"/><circle cx="1.2" cy="1.4" r=".9" fill="#fff"/>
<path class="vt-lid" d="M-4.8 -.4 H4.8" stroke="#3b3355" stroke-width="2.2" stroke-linecap="round"/>
<path d="M-3 5 Q0 6.4 3 5" fill="none" stroke="#3b3355" stroke-width="1" stroke-linecap="round" opacity=".45"/>"##
            .into(),
        // ตาเศร้าคิ้วตก + น้ำตาคลอ/ไหล (ข้างซ้าย)
        Vital::Weak => format!(
            r##"<circle r="3.3" fill="#3b3355"/><circle cx="1.1" cy="-1.1" r="1.2" fill="#fff"/><circle cx="-1.2" cy="1.3" r=".6" fill="#fff"/>
<path d="M{:.1} -6.2 L{:.1} -8.4" stroke="#3b3355" stroke-width="1.9" stroke-linecap="round"/>{}"##,
            -4.4 * flip,
            3.0 * flip,
            if left {
                r##"<path class="vt-tear" d="M-2.4 3.4 C-1 5.8 -.8 7.2 -2.4 8.2 C-4 7.2 -3.8 5.8 -2.4 3.4 Z" fill="#9fd0ff" stroke="#3b3355" stroke-width=".8"/>"##
            } else {
                ""
            }
        ),
        // ตาลายวงก้นหอย หมุนช้าๆ
        Vital::Fainted => r##"<g class="vt-swirl"><path d="M0 0 m-.6 0 a.6 .6 0 1 1 1.2 0 a1.6 1.6 0 1 1 -3.2 0 a2.6 2.6 0 1 1 5.2 0 a3.6 3.6 0 1 1 -7.2 0" fill="none" stroke="#3b3355" stroke-width="1.5" stroke-linecap="round"/></g>"##.into(),
        Vital::Fine => String::new(),
    }
}

/// เอฟเฟกต์เหนือหัว/ข้างตัว ตามอารมณ์
fn aura(v: Vital) -> String {
    match v {
        // หัวใจเด้งขึ้น 2 ดวง
        Vital::Thriving => r##"<g transform="translate(-20 6)"><path class="vt-heart" style="--k:0" d="M0 3 C-5 -.6 -5 -5 -2.2 -5 C-.8 -5 0 -4 0 -3.4 C0 -4 .8 -5 2.2 -5 C5 -5 5 -.6 0 3 Z" fill="#ff8fae" stroke="#3b3355" stroke-width="1.2"/></g>
<g transform="translate(22 2)"><path class="vt-heart" style="--k:1" d="M0 3 C-5 -.6 -5 -5 -2.2 -5 C-.8 -5 0 -4 0 -3.4 C0 -4 .8 -5 2.2 -5 C5 -5 5 -.6 0 3 Z" fill="#ffb3c7" stroke="#3b3355" stroke-width="1.2"/></g>"##
            .into(),
        // ถอนหายใจ: ควันลอยออกข้างปาก
        Vital::Tired => r##"<g transform="translate(24 30)"><g class="vt-sigh"><path d="M0 0 C-3 -2 -3 -6 0 -6 C1 -9 6 -9 6.5 -5.6 C9.5 -5.4 9.5 -1 6.4 0 Z" fill="#fff" stroke="#3b3355" stroke-width="1.2" opacity=".9"/></g></g>"##
            .into(),
        // หนาวสั่น + เส้นสั่นข้างตัว
        Vital::Weak => r##"<g class="vt-shake-lines" stroke="#3b3355" stroke-width="1.5" stroke-linecap="round" opacity=".55"><path d="M-30 18 q-3 3 0 6 q3 3 0 6"/><path d="M30 18 q3 3 0 6 q-3 3 0 6"/></g>"##
            .into(),
        // ดาวหมุนรอบหัว (ตาลาย)
        Vital::Fainted => {
            let stars: String = (0..3)
                .map(|i| {
                    format!(
                        r##"<g class="vt-orbit" style="--k:{i}"><path transform="translate(19 0) scale(1.05)" d="M0 -5 L1.5 -1.6 L5 -1.4 L2.4 1 L3.2 4.6 L0 2.8 L-3.2 4.6 L-2.4 1 L-5 -1.4 L-1.5 -1.6 Z" fill="#ffe27a" stroke="#3b3355" stroke-width="1.2" stroke-linejoin="round"/></g>"##
                    )
                })
                .collect();
            format!(r##"<g transform="translate(0 -4) scale(1 .4)">{stars}</g>"##)
        }
        Vital::Fine => String::new(),
    }
}

/// ชิ้นส่วนอารมณ์ที่ต้องเสียบใน {HEAD} (ตา + เอฟเฟกต์รอบหัว) — Fine = ไม่มี
pub fn overlay(who: Who, v: Vital) -> String {
    if v == Vital::Fine {
        return String::new();
    }
    let (list, s) = eyes(who);
    let left = list.len() > 1;
    let eyes: String = list
        .iter()
        .enumerate()
        .map(|(i, (x, y))| format!(r#"<g data-skt transform="translate({x} {y}) scale({s})">{}</g>"#, eye(v, left && i == 0).replace("#3b3355", eye_ink(who))))
        .collect();
    let (cx, cy, cs) = crown_spot(who);
    format!(r#"<g class="vt-eyes">{eyes}</g><g data-skt transform="translate({cx} {cy}) scale({cs})">{}</g>"#, aura(v))
}

/// พลังชีวิตตอนนี้ (แชร์ทั้งแอปผ่าน context)
#[derive(Clone, Copy)]
pub struct Current(pub leptos::prelude::Memo<Vital>);

// ───────────────────────── หน้าจอ ─────────────────────────
use crate::state::{use_app, Tab};
use leptos::prelude::*;

/// แถบพลังทีม (หัวใจ 5 ดวง) + ถ้าหมดแรง มีปุ่มพาไปจดรายรับเพื่อชุบชีวิต
#[component]
pub fn TeamHealth() -> impl IntoView {
    let st = use_app();
    let Some(cur) = use_context::<Current>() else { return ().into_any() };
    view! {
        <div class=move || format!("team-hp hp-{}", cur.0.try_get().unwrap_or(Vital::Fine).id())>
            <span class="hp-hearts" aria-hidden="true">
                {move || {
                    let n = cur.0.try_get().unwrap_or(Vital::Fine).hearts();
                    (0..5).map(|i| view! { <i class:on={i < n} style=format!("--i:{i}")></i> }).collect_view()
                }}
            </span>
            <small>{move || { let l = st.lang.get(); format!("{} {}", tr(l, "พลังทีม:", "Team energy:"), cur.0.try_get().unwrap_or(Vital::Fine).name(l)) }}</small>
        </div>
        <Show when=move || { cur.0.try_get().unwrap_or(Vital::Fine) <= Vital::Weak }>
            <div class="revive">
                <p>{move || {
                    let is_poke = st.pack.get().is_pokemon();
                    let l = st.lang.get();
                    if cur.0.try_get().unwrap_or(Vital::Fine) == Vital::Fainted {
                        if is_poke {
                            tr(l, "ทีม HP หมดแล้วเพราะไม่มีเงินคงเหลือ จดรายรับเพื่อ Revive ทีม", "Your team fainted — no cash left. Add income to Revive them")
                        } else {
                            tr(l, "ทุกตัวหมดแรงเพราะไม่มีเงินในกระปุก จดรายรับเพื่อชุบชีวิตทีม", "The team fainted — there's no money in the bank. Add income to revive them")
                        }
                    } else {
                        tr(l, "เงินใกล้หมด ทีมเริ่มไม่ไหวแล้ว", "Money is almost gone — the team is getting weak")
                    }
                }}</p>
                <button class="btn primary" on:click=move |_| {
                    st.prefill.set(Some(crate::state::Prefill {
                        kind: piggy_core::Kind::Income,
                        category: "salary".into(),
                        amount: None,
                        note: None,
                        date: None,
                    }));
                    st.tab.set(Tab::Add);
                }>{move || tr(st.lang.get(), "+ จดรายรับ", "+ Add income")}</button>
            </div>
        </Show>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cast::TEAM;

    /// ทุกตัว × ทุกระดับพลัง: SVG สมบูรณ์ (ตั้ง VITAL_DUMP=โฟลเดอร์ เพื่อเขียนไฟล์ออกมาดูด้วยตา)
    #[test]
    fn every_mood_on_every_member() {
        let dump = std::env::var("VITAL_DUMP").ok();
        for w in TEAM {
            for v in [Vital::Thriving, Vital::Fine, Vital::Tired, Vital::Weak, Vital::Fainted] {
                let svg = w.svg(Lang::Th, None, Some(v));
                assert_eq!(svg.matches("<g").count(), svg.matches("</g>").count(), "{w:?} {v:?}");
                if let Some(d) = &dump {
                    std::fs::write(format!("{d}/{:?}_{}.svg", w, v.id()), svg).unwrap();
                }
            }
        }
    }
}
