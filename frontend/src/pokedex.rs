//! สมุดภาพ Pokédex ครบทั้ง 1,025 ตัว (#001–#1025) + ระบบสุ่มเจอโปเกม่อนป่า
//!
//! - ข้อมูลชื่อและธาตุของทุกตัว (#001–#1025) ฝังอยู่ในแอปจาก `pokedex_data.txt` (~11.5 KB, ทำงานออฟไลน์ทันที)
//! - ภาพ 3D Live (Showdown GIF) และ Official Artwork โหลดจาก PokeAPI/sprites CDN
//!   พร้อมระบบ fallback อัตโนมัติ (Showdown 3D → Official Artwork → 10 คู่หูในเครื่องเมื่อออฟไลน์)
//! - เปลี่ยนตัวอัตโนมัติ 3 ช่วงเวลาต่อวัน (เช้า / บ่าย / ค่ำ) ให้สอดคล้องกับพื้นหลัง 3 ฉาก และกดสุ่มใหม่ได้ตลอด

use crate::cast::{Who, TEAM};
use crate::i18n::{tr, Lang};
use crate::pack::{self, PokeStyle};
use chrono::{Datelike, NaiveDate};
use gloo_storage::{LocalStorage, Storage};
use std::sync::OnceLock;

pub const MAX_DEX: u16 = 1025;
pub const POKE_SEED_KEY: &str = "piggynote.poke_seed";

const RAW_DEX: &str = include_str!("pokedex_data.txt");

const SHOWDOWN_BASE: &str = "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/showdown";
const ARTWORK_BASE: &str = "https://raw.githubusercontent.com/PokeAPI/sprites/master/sprites/pokemon/other/official-artwork";

/// 14 ตัวใน Gen 9 DLC ที่ยังไม่มี Showdown GIF บน PokeAPI/sprites (ใช้ Official Artwork โดยตรง ไม่ยิง 404)
const NO_SHOWDOWN_3D: [u16; 14] = [
    990, 991, 992, 993, 994, 995, 1006, 1008, 1010, 1017, 1022, 1023, 1024, 1025,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Species {
    pub id: u16,
    pub name_en: &'static str,
    pub type_id: u8,
}

fn table() -> &'static [Species] {
    static TABLE: OnceLock<Vec<Species>> = OnceLock::new();
    TABLE.get_or_init(|| {
        RAW_DEX
            .lines()
            .enumerate()
            .filter_map(|(i, line)| {
                let (t, name) = line.split_once('|')?;
                let type_id = t.trim().parse::<u8>().ok()?;
                Some(Species { id: (i + 1) as u16, name_en: name.trim(), type_id })
            })
            .collect()
    })
}

/// ค้นข้อมูลสายพันธุ์จากเลข Pokédex (#1..=#1025)
pub fn species(id: u16) -> Species {
    let t = table();
    let idx = id.clamp(1, MAX_DEX) as usize - 1;
    t.get(idx).copied().unwrap_or(Species { id: 25, name_en: "Pikachu", type_id: 13 })
}

/// เลข Pokédex เช่น `#025` หรือ `#1025`
pub fn dex_code(id: u16) -> String {
    let id = id.clamp(1, MAX_DEX);
    if id >= 1000 {
        format!("#{id}")
    } else {
        format!("#{id:03}")
    }
}

/// ชื่อภาษาไทยสำหรับคู่หูหลักและโปเกม่อนยอดนิยม (ตัวอื่นใช้ชื่อ Official ภาษาอังกฤษ)
pub fn display_name(id: u16, l: Lang) -> &'static str {
    let sp = species(id);
    if l == Lang::En {
        return sp.name_en;
    }
    match sp.id {
        1 => "ฟุชิงิดาเนะ",
        4 => "ฮิโตคาเงะ",
        6 => "ลิซาร์ดอน",
        7 => "เซนิกาเมะ",
        25 => "พิคาชู",
        26 => "ไรชู",
        37 => "โรคอน",
        39 => "พูริน",
        52 => "เนียส",
        54 => "โกดัก",
        58 => "การ์ดี",
        59 => "วินดี",
        79 => "ยาดง",
        94 => "เกงการ์",
        131 => "ลาพลาส",
        132 => "เมตามอน",
        133 => "อีวุย",
        134 => "ชาวเวอร์ส",
        135 => "ธันเดอร์ส",
        136 => "บูสเตอร์",
        143 => "คาบิกอน",
        149 => "ไคริว",
        150 => "มิวทู",
        151 => "มิว",
        152 => "จิโคริตา",
        155 => "ฮิโนอาราชิ",
        158 => "วานิโนโกะ",
        172 => "พิชู",
        175 => "โทเกปี้",
        196 => "เอสเปียน",
        197 => "แบล็กกี้",
        249 => "ลูเกีย",
        250 => "โฮโอ",
        252 => "คิโมริ",
        255 => "อาชาโม",
        258 => "มิซึโกโร",
        282 => "เซอร์ไนท์",
        384 => "เร็คควอซา",
        393 => "โพจามะ",
        445 => "กาเบรียส",
        448 => "ลูคาริโอ",
        470 => "ลีเฟีย",
        471 => "เกรเซีย",
        658 => "เก็คโคกะ",
        700 => "นิมเฟีย",
        722 => "โรวเล็ต",
        778 => "มิมิคคิว",
        906 => "เนียวฮะ",
        909 => "โฮเกเตอร์",
        912 => "แคว็กซ์",
        959 => "เดคานุจัง",
        _ => sp.name_en,
    }
}

/// ธาตุทั้ง 18 ชนิดของโปเกม่อน: `(css_key, label, accent_hex)`
pub fn type_meta(type_id: u8, l: Lang) -> (&'static str, &'static str, &'static str) {
    match type_id {
        1 => ("normal", tr(l, "ปกติ", "NORMAL"), "#a8a29e"),
        2 => ("fighting", tr(l, "ต่อสู้", "FIGHTING"), "#dc2626"),
        3 => ("flying", tr(l, "บิน", "FLYING"), "#60a5fa"),
        4 => ("poison", tr(l, "พิษ", "POISON"), "#a855f7"),
        5 => ("ground", tr(l, "ดิน", "GROUND"), "#d97706"),
        6 => ("rock", tr(l, "หิน", "ROCK"), "#b45309"),
        7 => ("bug", tr(l, "แมลง", "BUG"), "#84cc16"),
        8 => ("ghost", tr(l, "ผี", "GHOST"), "#7c3aed"),
        9 => ("steel", tr(l, "เหล็ก", "STEEL"), "#64748b"),
        10 => ("fire", tr(l, "ไฟ", "FIRE"), "#f97316"),
        11 => ("water", tr(l, "น้ำ", "WATER"), "#0ea5e9"),
        12 => ("grass", tr(l, "พืช", "GRASS"), "#22c55e"),
        13 => ("electric", tr(l, "ไฟฟ้า", "ELECTRIC"), "#eab308"),
        14 => ("psychic", tr(l, "พลังจิต", "PSYCHIC"), "#ec4899"),
        15 => ("ice", tr(l, "น้ำแข็ง", "ICE"), "#06b6d4"),
        16 => ("dragon", tr(l, "มังกร", "DRAGON"), "#6366f1"),
        17 => ("dark", tr(l, "ความมืด", "DARK"), "#475569"),
        18 => ("fairy", tr(l, "แฟรี่", "FAIRY"), "#f472b6"),
        _ => ("normal", tr(l, "ปกติ", "NORMAL"), "#a8a29e"),
    }
}

/// ถ้าเลข Pokédex ตรงกับ 1 ใน 10 คู่หูที่ฝังไฟล์ไว้ในเครื่อง → ใช้ไฟล์ในเครื่องทันที (โหลดไว + ออฟไลน์ได้)
pub fn bundled_who_for(id: u16) -> Option<Who> {
    match id {
        25 => Some(Who::Pig),
        196 => Some(Who::Cat),
        722 => Some(Who::Owl),
        58 => Some(Who::Shiba),
        133 => Some(Who::Rabbit),
        52 => Some(Who::Squirrel),
        143 => Some(Who::Sloth),
        37 => Some(Who::Fox),
        158 => Some(Who::Turtle),
        54 => Some(Who::Raccoon),
        _ => None,
    }
}

/// ตรวจว่ามี Showdown 3D GIF บน PokeAPI/sprites หรือไม่
pub fn has_showdown_3d(id: u16) -> bool {
    let id = id.clamp(1, MAX_DEX);
    !NO_SHOWDOWN_3D.contains(&id)
}

/// URL ภาพหลักของโปเกม่อน #1..=#1025 ตามสไตล์ที่เลือก (`Live3D` หรือ `Art`)
/// คืน `(primary_url, uses_animated_3d)`
pub fn sprite_url(id: u16, style: PokeStyle, shiny: bool) -> (String, bool) {
    let id = id.clamp(1, MAX_DEX);
    if let Some(w) = bundled_who_for(id) {
        return match style {
            PokeStyle::Art => (pack::poke_art_url(w).to_string(), false),
            PokeStyle::Live3D | PokeStyle::ActionPmd => (pack::poke_3d_url(w, shiny).to_string(), true),
        };
    }
    match style {
        PokeStyle::Live3D | PokeStyle::ActionPmd if has_showdown_3d(id) => {
            let url = if shiny {
                format!("{SHOWDOWN_BASE}/shiny/{id}.gif")
            } else {
                format!("{SHOWDOWN_BASE}/{id}.gif")
            };
            (url, true)
        }
        _ => (artwork_url(id, shiny), false),
    }
}

/// URL ภาพ Official Artwork PNG (ครบทั้ง 1,025 ตัว ทั้งปกติและ Shiny)
pub fn artwork_url(id: u16, shiny: bool) -> String {
    let id = id.clamp(1, MAX_DEX);
    if shiny {
        format!("{ARTWORK_BASE}/shiny/{id}.png")
    } else {
        format!("{ARTWORK_BASE}/{id}.png")
    }
}

/// URL ภาพสำรองในเครื่องเมื่อไม่มีเน็ต
pub fn local_fallback_url(who: Who, style: PokeStyle, shiny: bool) -> &'static str {
    match style {
        PokeStyle::Art => pack::poke_art_url(who),
        PokeStyle::Live3D | PokeStyle::ActionPmd => pack::poke_3d_url(who, shiny),
    }
}

/// ช่วงเวลา 3 รอบต่อวัน (เช้า 05:00–11:59 · บ่าย 12:00–17:59 · ค่ำ 18:00–04:59)
/// หลังเที่ยงคืนถึง 04:59 นับเป็นรอบค่ำของวันก่อน เพื่อไม่ให้ฉากเปลี่ยนฉับพลันตอน 00:00
pub fn time_slot(today: NaiveDate, minute: u32) -> (i32, usize) {
    let m = minute % 1440;
    let day_num = today.num_days_from_ce();
    if (300..720).contains(&m) {
        (day_num, 0)
    } else if (720..1080).contains(&m) {
        (day_num, 1)
    } else if m >= 1080 {
        (day_num, 2)
    } else {
        (day_num - 1, 2)
    }
}

/// ชื่อรอบเวลา (เช้า / บ่าย / ค่ำ)
pub fn slot_label(slot: usize, l: Lang) -> &'static str {
    match slot {
        0 => tr(l, "เช้า (05:00–11:59)", "Morning (05:00–11:59)"),
        1 => tr(l, "บ่าย (12:00–17:59)", "Afternoon (12:00–17:59)"),
        _ => tr(l, "ค่ำ (18:00–04:59)", "Night (18:00–04:59)"),
    }
}

/// SplitMix32 deterministic hash (ใช้ร่วมกันทั้งพื้นหลังและสุ่มโปเกม่อน)
pub(crate) fn mix32(mut x: u32) -> u32 {
    x = x.wrapping_add(0x9E37_79B9);
    x = (x ^ (x >> 16)).wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 13)).wrapping_mul(0xC2B2_AE35);
    x ^ (x >> 16)
}

fn who_index(who: Who) -> usize {
    TEAM.iter().position(|w| *w == who).unwrap_or(0)
}

/// สุ่มทีม 10 ตัวที่ไม่ซ้ำกันจากทั้ง Pokédex (#001–#1025) สำหรับ `(วัน, รอบเวลา 0..2, seed)`
pub fn encounter_team(today: NaiveDate, minute: u32, seed: u32) -> [u16; 10] {
    let (eff_day, slot) = time_slot(today, minute);
    let base = mix32((eff_day as u32).wrapping_mul(0x27D4_EB2D) ^ ((slot as u32).wrapping_mul(0x1656_67B1)) ^ seed);
    let mut ids = [0u16; 10];
    for i in 0..10 {
        let h = mix32(base ^ ((i as u32).wrapping_add(1).wrapping_mul(0x9E37_79B9)));
        let mut candidate = ((h % u32::from(MAX_DEX)) as u16) + 1;
        while ids[..i].contains(&candidate) {
            candidate = (candidate % MAX_DEX) + 1;
        }
        ids[i] = candidate;
    }
    ids
}

/// เลข Pokédex ที่สุ่มเจอสำหรับตำแหน่ง `who` ในช่วงเวลานี้
pub fn encounter_id(who: Who, today: NaiveDate, minute: u32, seed: u32) -> u16 {
    encounter_team(today, minute, seed)[who_index(who)]
}

/// โอกาสเจอ Shiny ป่า (~5% ต่อการสุ่ม)
pub fn encounter_is_wild_shiny(id: u16, today: NaiveDate, minute: u32, seed: u32) -> bool {
    let (eff_day, slot) = time_slot(today, minute);
    let h = mix32((eff_day as u32) ^ ((slot as u32) << 12) ^ seed ^ (u32::from(id).wrapping_mul(0x045D_9F3B)));
    h.is_multiple_of(20)
}

/// สำหรับโหมด 5 ท่า (PMDCollab): สุ่มสลับ 10 คู่หูที่มีสไปรต์ 5 ท่าครบในเครื่องแบบไม่ซ้ำกัน
pub fn encounter_pmd_who(who: Who, today: NaiveDate, minute: u32, seed: u32) -> Who {
    let (eff_day, slot) = time_slot(today, minute);
    let mut order = TEAM;
    let mut h = mix32((eff_day as u32).wrapping_mul(0x9E37_79B9) ^ (slot as u32).wrapping_mul(0x7F4A_7C15) ^ seed);
    for i in (1..order.len()).rev() {
        h = mix32(h ^ (i as u32));
        let j = (h as usize) % (i + 1);
        order.swap(i, j);
    }
    order[who_index(who)]
}

pub fn load_seed() -> u32 {
    LocalStorage::get::<u32>(POKE_SEED_KEY).unwrap_or(0)
}

pub fn save_seed(seed: u32) {
    let _ = LocalStorage::set(POKE_SEED_KEY, seed);
}

pub fn fresh_seed(prev: u32) -> u32 {
    let mut raw = [0u8; 4];
    let candidate = if getrandom::getrandom(&mut raw).is_ok() {
        u32::from_le_bytes(raw)
    } else {
        mix32(prev.wrapping_add(1))
    };
    if candidate == prev {
        candidate.wrapping_add(1)
    } else {
        candidate
    }
}

/// ติดตัวจัดการ `on:error` สำหรับ `<img>` โปเกม่อนจาก CDN:
/// ลำดับสำรอง: Showdown 3D GIF → Official Artwork PNG → คู่หูในเครื่อง (ไม่มีวันเกิดรูปแตก/loop)
pub fn handle_sprite_error(
    ev: impl Into<web_sys::Event>,
    id: u16,
    fallback_who: Who,
    style: PokeStyle,
    shiny: bool,
) {
    use wasm_bindgen::JsCast;
    let ev: web_sys::Event = ev.into();
    let Some(img) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlImageElement>().ok()) else {
        return;
    };
    let step = img
        .get_attribute("data-fb")
        .and_then(|s| s.parse::<u8>().ok())
        .unwrap_or(0);
    let cur = img.src();
    if step == 0 && cur.contains("/showdown/") {
        let _ = img.set_attribute("data-fb", "1");
        img.set_src(&artwork_url(id, shiny));
    } else if step < 2 {
        let _ = img.set_attribute("data-fb", "2");
        img.set_src(local_fallback_url(fallback_who, style, shiny));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pokedex_table_has_all_1025_species_with_valid_names_and_types() {
        let t = table();
        assert_eq!(t.len(), 1025);
        for id in 1..=MAX_DEX {
            let sp = species(id);
            assert_eq!(sp.id, id);
            assert!(!sp.name_en.is_empty(), "empty name for #{id}");
            assert!((1..=18).contains(&sp.type_id), "invalid type {} for #{id}", sp.type_id);
            let (tk, lbl_th, hex) = type_meta(sp.type_id, Lang::Th);
            assert!(!tk.is_empty() && !lbl_th.is_empty() && hex.starts_with('#'));
            assert!(!display_name(id, Lang::Th).is_empty());
            assert!(!display_name(id, Lang::En).is_empty());
        }
        assert_eq!(species(1).name_en, "Bulbasaur");
        assert_eq!(species(25).name_en, "Pikachu");
        assert_eq!(display_name(25, Lang::Th), "พิคาชู");
        assert_eq!(species(1025).name_en, "Pecharunt");
        assert_eq!(dex_code(25), "#025");
        assert_eq!(dex_code(1025), "#1025");
    }

    #[test]
    fn sprite_urls_use_local_bundled_or_valid_cdn_without_missing_showdown_404s() {
        // Bundled local Pikachu uses local asset directly
        let (pika_3d, anim) = sprite_url(25, PokeStyle::Live3D, false);
        assert_eq!(pika_3d, "/themes/pokemon/ani3d-pig.gif");
        assert!(anim);
        assert_eq!(sprite_url(25, PokeStyle::Art, false).0, "/themes/pokemon/art-pig.webp");

        // Regular Pokédex species uses Showdown 3D in Live3D mode and Official Artwork in Art mode
        let (char_3d, anim) = sprite_url(6, PokeStyle::Live3D, false);
        assert!(char_3d.ends_with("/showdown/6.gif") && anim);
        let (char_shiny, _) = sprite_url(6, PokeStyle::Live3D, true);
        assert!(char_shiny.ends_with("/showdown/shiny/6.gif"));
        let (char_art, anim) = sprite_url(6, PokeStyle::Art, false);
        assert!(char_art.ends_with("/official-artwork/6.png") && !anim);

        // Missing Showdown IDs (e.g. #1025 Pecharunt) jump straight to official-artwork
        for &id in &NO_SHOWDOWN_3D {
            let (u, anim) = sprite_url(id, PokeStyle::Live3D, false);
            assert!(u.contains("/official-artwork/") && !anim, "id {id} should avoid missing showdown GIF");
        }
    }

    #[test]
    fn encounters_produce_10_distinct_species_and_rotate_across_slots_and_seeds() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let morning = encounter_team(d, 8 * 60, 0);
        let afternoon = encounter_team(d, 14 * 60, 0);
        let night = encounter_team(d, 21 * 60, 0);
        let rerolled = encounter_team(d, 8 * 60, 42);

        for team in [morning, afternoon, night, rerolled] {
            let set: std::collections::HashSet<u16> = team.into_iter().collect();
            assert_eq!(set.len(), 10, "all 10 slots must be distinct");
            assert!(team.iter().all(|&id| (1..=MAX_DEX).contains(&id)));
        }
        assert_ne!(morning, afternoon);
        assert_ne!(afternoon, night);
        assert_ne!(morning, rerolled);

        // Post-midnight (02:00) stays in previous day's night slot
        let next_d = d.succ_opt().unwrap();
        assert_eq!(time_slot(d, 22 * 60), time_slot(next_d, 2 * 60));
        assert_eq!(encounter_team(d, 22 * 60, 0), encounter_team(next_d, 2 * 60, 0));
    }

    #[test]
    fn pmd_encounter_shuffles_all_10_without_duplicates() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
        let picks: Vec<Who> = TEAM.into_iter().map(|w| encounter_pmd_who(w, d, 14 * 60, 7)).collect();
        for w in TEAM {
            assert_eq!(picks.iter().filter(|&&x| x == w).count(), 1, "{w:?} missing or duplicated");
        }
    }
}
