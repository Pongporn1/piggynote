//! หมวดหมู่รายรับ/รายจ่าย พร้อมชื่อสองภาษา สี และชื่อไอคอนวาดมือ

use crate::model::Kind;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Category {
    /// รหัสที่เก็บในฐานข้อมูล (ห้ามเปลี่ยนภายหลัง ไม่งั้นข้อมูลเก่าจะหาหมวดไม่เจอ)
    pub id: &'static str,
    pub th: &'static str,
    pub en: &'static str,
    /// สีพาสเทลที่ใช้ระบายไอคอน/กราฟ
    pub color: &'static str,
    /// ชื่อไอคอนใน frontend/src/icons.rs
    pub icon: &'static str,
}

// สีพาสเทลชุดเดียวกับใน style.css
pub const PINK: &str = "#ffc2d1";
pub const MINT: &str = "#bdebd3";
pub const YELLOW: &str = "#ffe59a";
pub const BLUE: &str = "#b5dcf7";
pub const LAV: &str = "#dccdfa";
pub const PEACH: &str = "#ffd3b0";

const fn c(
    id: &'static str,
    th: &'static str,
    en: &'static str,
    color: &'static str,
    icon: &'static str,
) -> Category {
    Category { id, th, en, color, icon }
}

/// หมวดรายจ่าย (เรียงตามที่ใช้บ่อย)
pub const EXPENSE: &[Category] = &[
    c("food", "อาหาร", "Food", PEACH, "food"),
    c("drink", "เครื่องดื่ม", "Drinks", BLUE, "drink"),
    c("snack", "ขนม", "Snacks", PINK, "snack"),
    c("travel", "เดินทาง", "Transport", YELLOW, "bus"),
    c("shopping", "ช้อปปิ้ง", "Shopping", LAV, "bag"),
    c("bills", "ค่าน้ำค่าไฟ/บิล", "Bills", MINT, "receipt"),
    c("phone", "โทรศัพท์/เน็ต", "Phone & Net", BLUE, "phone"),
    c("housing", "ที่พัก", "Housing", PEACH, "house"),
    c("health", "สุขภาพ", "Health", PINK, "heart"),
    c("fun", "บันเทิง", "Fun", YELLOW, "star"),
    c("education", "การศึกษา", "Education", MINT, "book"),
    c("household", "ของใช้ในบ้าน", "Household", LAV, "basket"),
    c("gift", "ให้ของขวัญ", "Gifts", PINK, "gift"),
    c("other", "อื่นๆ", "Other", LAV, "cloud"),
];

/// หมวดรายรับ
pub const INCOME: &[Category] = &[
    c("salary", "เงินเดือน/ค่าขนม", "Salary / Allowance", YELLOW, "coin"),
    c("side", "รายได้เสริม", "Side income", MINT, "coin"),
    c("received", "ได้รับมา", "Received", PINK, "gift"),
    c("other_in", "อื่นๆ", "Other", LAV, "cloud"),
];

pub fn list(kind: Kind) -> &'static [Category] {
    match kind {
        Kind::Expense => EXPENSE,
        Kind::Income => INCOME,
    }
}

pub fn find(kind: Kind, id: &str) -> Option<&'static Category> {
    list(kind).iter().find(|c| c.id == id)
}

/// หาหมวด ถ้าไม่เจอ (เช่นข้อมูลเก่า) ให้ตกไปที่ "อื่นๆ"
pub fn find_or_other(kind: Kind, id: &str) -> &'static Category {
    find(kind, id).unwrap_or_else(|| list(kind).last().expect("non-empty"))
}
