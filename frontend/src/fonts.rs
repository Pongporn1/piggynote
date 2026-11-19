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
pub const SAMPLE: &str = "กระปุกจด ฿1,234.50";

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

/// โหลดตัวอย่างของทุกชุด (เฉพาะตัวอักษรใน SAMPLE + ชื่อชุด → ไฟล์เล็กมาก)
pub fn load_previews() {
    for f in SETS.iter().filter(|f| f.key != "cute") {
        let text = format!("{SAMPLE}{}{}", f.th, f.en);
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
    }
}
