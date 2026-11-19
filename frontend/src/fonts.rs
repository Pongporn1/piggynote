//! ชุดตัวอักษรของแอป (ตั้งค่า → ตัวอักษร)
//!
//! แต่ละชุดมี 2 ตัว: `--font` = ตัวเนื้อหา · `--hand` = ตัวหัวข้อ/ตัวเลขเงินใหญ่
//! CSS เลือกจาก `<html data-font="...">` (ดู style.css หัวข้อ "ชุดตัวอักษร")
//!
//! โหลดฟอนต์จาก Google Fonts เฉพาะชุดที่เลือก (ไม่โหลดทุกชุดทิ้งไว้)
//! ตอนโชว์ตัวอย่างในหน้าตั้งค่า ขอเฉพาะตัวอักษรที่ใช้ในตัวอย่าง (`&text=`) ไฟล์เลยเล็กมาก
//!
//! ⚠️ รายชื่อ key กับลิงก์ต้องตรงกับสคริปต์ต้นหน้าใน index.html (ตั้งฟอนต์ก่อนหน้าเว็บวาด กันตัวอักษรกระพริบ)

use gloo_storage::{LocalStorage, Storage};

pub const KEY: &str = "piggynote.font";

pub struct FontSet {
    pub key: &'static str,
    pub th: &'static str,
    pub en: &'static str,
    pub note_th: &'static str,
    pub note_en: &'static str,
    /// ส่วน `family=...` ของลิงก์ Google Fonts (ทั้งชุด)
    pub families: &'static str,
    /// ฟอนต์ตัวหัวข้อ (ใช้โหลดตัวอย่างแบบเล็ก)
    pub preview: &'static str,
}

pub const SETS: [FontSet; 5] = [
    FontSet {
        key: "cute",
        th: "น่ารัก",
        en: "Cute",
        note_th: "ลายมือ สดใส (แบบเดิม)",
        note_en: "Handwritten & cheerful (original)",
        families: "family=Mali:wght@400;500;600;700&family=Sriracha",
        preview: "family=Sriracha",
    },
    FontSet {
        key: "modern",
        th: "โมเดิร์น",
        en: "Modern",
        note_th: "เรียบ คม แบบแอปธนาคาร",
        note_en: "Clean & sharp, like a banking app",
        families: "family=Anuphan:wght@400;500;600;700&family=Prompt:wght@600",
        preview: "family=Prompt:wght@600",
    },
    FontSet {
        key: "formal",
        th: "ทางการ",
        en: "Formal",
        note_th: "สุภาพ ดูเป็นเอกสาร มีเชิง",
        note_en: "Polished, document-like serif headings",
        families: "family=Sarabun:wght@400;500;600;700&family=Noto+Serif+Thai:wght@600",
        preview: "family=Noto+Serif+Thai:wght@600",
    },
    FontSet {
        key: "clear",
        th: "อ่านง่าย",
        en: "Clear",
        note_th: "ชัดที่สุด ตัวเลขอ่านสบายตา",
        note_en: "Most legible, easy-to-read numbers",
        families: "family=Noto+Sans+Thai:wght@400;500;600;700&family=IBM+Plex+Sans+Thai:wght@600",
        preview: "family=IBM+Plex+Sans+Thai:wght@600",
    },
    FontSet {
        key: "round",
        th: "กลมมน",
        en: "Rounded",
        note_th: "หัวกลม นุ่มนวล เป็นมิตร",
        note_en: "Soft, round & friendly",
        families: "family=Mitr:wght@300;400;500;600",
        preview: "family=Mitr:wght@500",
    },
];

/// ข้อความตัวอย่างในหน้าตั้งค่า (ใช้ขอเฉพาะตัวอักษรเหล่านี้ตอนโหลดตัวอย่าง)
/// แยกคำกับตัวเลขเงิน → การ์ดแคบบนมือถือตัดบรรทัดระหว่างสองส่วนนี้ได้ ไม่ล้นขอบ
pub const SAMPLE_WORD: &str = "กระปุกจด";
pub const SAMPLE_AMT: &str = "฿1,234.50";

// ───────────── ตัวอักษรภาษาอังกฤษ (เลือกแยกจากชุดภาษาไทย) ─────────────
//
// ฟอนต์พวกนี้มีแต่ตัวละติน (ไม่มีตัวไทย) → CSS วางไว้หน้าชุดภาษาไทย:
//   --font: "Nunito", <ชุดไทย>   ตัวอังกฤษ/ตัวเลขใช้ Nunito · ตัวไทย (และ ฿) ตกไปใช้ชุดไทยเอง
// CSS เลือกจาก `<html data-en="...">` (ไม่มี = ใช้ตัวอังกฤษที่มากับชุดภาษาไทย)

pub const EN_KEY: &str = "piggynote.font_en";

pub struct EnFont {
    pub key: &'static str,
    pub th: &'static str,
    pub en: &'static str,
    pub note_th: &'static str,
    pub note_en: &'static str,
    /// ชื่อฟอนต์ใน CSS ("" = ตามชุดภาษาไทย)
    pub name: &'static str,
    /// ส่วน `family=...` ของลิงก์ Google Fonts
    pub families: &'static str,
}

pub const EN_SETS: [EnFont; 6] = [
    EnFont { key: "auto", th: "ตามชุดภาษาไทย", en: "Match Thai font", note_th: "ใช้ตัวอังกฤษที่มากับชุดด้านบน", note_en: "Uses the English letters of the set above", name: "", families: "" },
    EnFont { key: "friendly", th: "เป็นมิตร", en: "Friendly", note_th: "กลมมน อ่านสบาย", note_en: "Rounded & easy to read", name: "Nunito", families: "family=Nunito:wght@400;500;600;700" },
    EnFont { key: "handy", th: "ลายมือ", en: "Handwritten", note_th: "เหมือนเขียนด้วยปากกา", note_en: "Like a pen on paper", name: "Patrick Hand", families: "family=Patrick+Hand" },
    EnFont { key: "modern", th: "โมเดิร์น", en: "Modern", note_th: "เรขาคณิต คมชัด", note_en: "Geometric & crisp", name: "Poppins", families: "family=Poppins:wght@400;500;600;700" },
    EnFont { key: "clean", th: "เรียบ", en: "Clean", note_th: "แบบแอปทั่วไป ตัวเลขชัด", note_en: "App-style, clear numbers", name: "Inter", families: "family=Inter:wght@400;500;600;700" },
    EnFont { key: "classic", th: "คลาสสิก", en: "Classic", note_th: "มีเชิง ดูเป็นหนังสือ", note_en: "Bookish serif", name: "Lora", families: "family=Lora:wght@400;500;600;700" },
];

/// ตัวอย่างของตัวอักษรอังกฤษ
pub const EN_SAMPLE_WORD: &str = "PiggyNote";
pub const EN_SAMPLE_AMT: &str = "฿1,234.50";

pub fn get_en(key: &str) -> &'static EnFont {
    EN_SETS.iter().find(|f| f.key == key).unwrap_or(&EN_SETS[0])
}

/// ตัวอักษรอังกฤษที่เลือกไว้ในเครื่อง (ไม่มี/ค่าแปลก → ตามชุดภาษาไทย)
pub fn saved_en() -> &'static str {
    get_en(&LocalStorage::get::<String>(EN_KEY).unwrap_or_default()).key
}

/// ใช้ตัวอักษรอังกฤษ: โหลดฟอนต์ + ใส่ data-en ที่ <html> + จำไว้ในเครื่อง
pub fn apply_en(key: &str) {
    let f = get_en(key);
    let auto = f.name.is_empty();
    if !auto {
        ensure_css(&format!("font-en-{}", f.key), &url(f.families, None));
    }
    if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
        if auto {
            let _ = root.remove_attribute("data-en");
        } else {
            let _ = root.set_attribute("data-en", f.key);
        }
    }
    if auto {
        LocalStorage::delete(EN_KEY);
    } else {
        let _ = LocalStorage::set(EN_KEY, f.key);
    }
}

/// โหลดตัวอย่างของตัวอักษรอังกฤษทุกแบบ (เฉพาะตัวอักษรที่ใช้ในการ์ด → ไฟล์เล็กมาก)
pub fn load_en_previews() {
    for f in EN_SETS.iter().filter(|f| !f.name.is_empty()) {
        let text = format!("{EN_SAMPLE_WORD}{EN_SAMPLE_AMT}{}{}", f.en, f.note_en);
        ensure_css(&format!("font-prev-en-{}", f.key), &url(f.families, Some(&text)));
    }
}

pub fn get(key: &str) -> &'static FontSet {
    SETS.iter().find(|f| f.key == key).unwrap_or(&SETS[0])
}

/// ชุดที่เลือกไว้ในเครื่อง (ไม่มี/ค่าแปลก → แบบเดิม)
pub fn saved() -> &'static str {
    get(&LocalStorage::get::<String>(KEY).unwrap_or_default()).key
}

fn url(families: &str, text: Option<&str>) -> String {
    let mut u = format!("https://fonts.googleapis.com/css2?{families}&display=swap");
    if let Some(t) = text {
        u.push_str("&text=");
        u.push_str(&String::from(js_sys::encode_uri_component(t)));
    }
    u
}

/// ใส่ <link rel=stylesheet> ครั้งเดียวต่อ id
fn ensure_css(id: &str, href: &str) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    if doc.get_element_by_id(id).is_some() {
        return;
    }
    let (Ok(link), Some(head)) = (doc.create_element("link"), doc.head()) else { return };
    let _ = link.set_attribute("id", id);
    let _ = link.set_attribute("rel", "stylesheet");
    let _ = link.set_attribute("href", href);
    let _ = head.append_child(&link);
}

/// ใช้ชุดตัวอักษร: โหลดฟอนต์ + ใส่ data-font ที่ <html> + จำไว้ในเครื่อง
pub fn apply(key: &str) {
    let f = get(key);
    if f.key != "cute" {
        // แบบเดิมโหลดไว้แล้วใน index.html
        ensure_css(&format!("font-{}", f.key), &url(f.families, None));
    }
    if let Some(root) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
        if f.key == "cute" {
            let _ = root.remove_attribute("data-font");
        } else {
            let _ = root.set_attribute("data-font", f.key);
        }
    }
    if f.key == "cute" {
        LocalStorage::delete(KEY);
    } else {
        let _ = LocalStorage::set(KEY, f.key);
    }
}

/// โหลดตัวอย่างของทุกชุด (เฉพาะตัวอักษรในตัวอย่าง + ชื่อชุด → ไฟล์เล็กมาก)
pub fn load_previews() {
    for f in SETS.iter().filter(|f| f.key != "cute") {
        let text = format!("{SAMPLE_WORD} {SAMPLE_AMT}{}{}", f.th, f.en);
        ensure_css(&format!("font-prev-{}", f.key), &url(f.preview, Some(&text)));
        // ตัวเนื้อหาของชุด สำหรับคำอธิบายใต้ชื่อ
        let body = f.families.split('&').next().unwrap_or_default();
        if body != f.preview {
            let text = format!("{}{}", f.note_th, f.note_en);
            ensure_css(&format!("font-prevb-{}", f.key), &url(body, Some(&text)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets_are_unique_and_default_is_cute() {
        let mut keys: Vec<_> = SETS.iter().map(|f| f.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), SETS.len());
        assert_eq!(get("nope").key, "cute");
        assert_eq!(get("formal").th, "ทางการ");
        for f in &SETS {
            assert!(f.families.starts_with("family=") && f.preview.starts_with("family="), "{}", f.key);
        }
    }

    /// สคริปต์ต้นหน้าใน index.html ต้องโหลดชุดเดียวกับที่นี่ (ไม่งั้นเปิดแอปแล้วตัวอักษรกระพริบเปลี่ยนแบบ)
    #[test]
    fn index_html_boot_script_matches() {
        let html = include_str!("../index.html");
        for f in SETS.iter().filter(|f| f.key != "cute") {
            assert!(html.contains(&format!("{}: \"{}\"", f.key, f.families)), "index.html ไม่ตรงกับชุด {}", f.key);
        }
        assert!(html.contains("family=Mali") && html.contains("family=Sriracha"), "แบบเดิมต้องโหลดใน index.html");
        for f in EN_SETS.iter().filter(|f| !f.name.is_empty()) {
            assert!(html.contains(&format!("{}: \"{}\"", f.key, f.families)), "index.html ไม่ตรงกับตัวอังกฤษ {}", f.key);
        }
    }

    /// ทุกตัวอักษรอังกฤษ (ยกเว้น auto) ต้องมีกฎ data-en ใน style.css
    #[test]
    fn en_sets_have_css() {
        let css = include_str!("../style.css");
        assert_eq!(get_en("nope").key, "auto");
        for f in EN_SETS.iter().filter(|f| !f.name.is_empty()) {
            assert!(f.families.starts_with("family="), "{}", f.key);
            assert!(css.contains(&format!("html[data-en=\"{}\"]", f.key)), "style.css ไม่มีกฎของ {}", f.key);
        }
    }
}
