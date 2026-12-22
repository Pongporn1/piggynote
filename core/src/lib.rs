//! piggy-core: ตรรกะที่ใช้ร่วมกันระหว่างหน้าเว็บ (Leptos) และ API (Cloudflare Worker)
//! เขียนครั้งเดียว ใช้ได้ทั้งสองฝั่ง และเทสต์ได้ด้วย `cargo test -p piggy-core`

pub mod ask;
pub mod meals;
pub mod highlight;
pub mod brain;
pub mod budget;
pub mod cash;
pub mod category;
pub mod coach;
pub mod discipline;
pub mod jwt;
pub mod agent;
pub mod agent_sim;
pub mod alerts;
pub mod guess;
pub mod living;
pub mod lookup;
pub mod model;
pub mod payday;
pub mod payee;
pub mod plan;
pub mod proactive;
pub mod quick;
pub mod routine;
pub mod utilities;

pub use model::{Kind, Loan, LoanDir, NewLoan, NewRecurring, NewTx, Profile, Recurring, Tx};

/// เช็กว่าเป็น UUID หน้าตาถูกต้องไหม (ใช้กัน id แปลกๆ ใน URL)
pub fn is_uuid(s: &str) -> bool {
    s.len() == 36
        && s.chars().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn uuid_check() {
        assert!(is_uuid("3f2b8c1e-9a4d-4e2f-8b7a-1c2d3e4f5a6b"));
        assert!(!is_uuid("3f2b8c1e-9a4d-4e2f-8b7a-1c2d3e4f5a6"));
        assert!(!is_uuid("../../etc/passwd-xxxxxxxxxxxxxxxxxxx"));
    }

    #[test]
    fn validation() {
        let ok = NewTx {
            kind: Kind::Expense,
            amount: 45.0,
            category: "drink".into(),
            note: Some("ชานม".into()),
            date: NaiveDate::from_ymd_opt(2026, 11, 12).unwrap(),
        };
        assert!(model::validate_new_tx(&ok).is_ok());
        assert!(model::validate_new_tx(&NewTx { amount: 0.0, ..ok.clone() }).is_err());
        assert!(model::validate_new_tx(&NewTx { amount: f64::NAN, ..ok.clone() }).is_err());
        assert!(model::validate_new_tx(&NewTx { category: "salary".into(), ..ok.clone() }).is_err());
        assert!(model::validate_new_tx(&NewTx { kind: Kind::Income, category: "salary".into(), ..ok }).is_ok());
    }

    #[test]
    fn json_shape_matches_supabase() {
        let row = r#"{"id":"3f2b8c1e-9a4d-4e2f-8b7a-1c2d3e4f5a6b","user_id":"u","kind":"expense",
            "amount":60.5,"category":"food","note":null,"date":"2026-11-12","created_at":"2026-11-12T05:00:00+00:00"}"#;
        let t: Tx = serde_json::from_str(row).unwrap();
        assert_eq!(t.amount, 60.5);
        assert_eq!(t.kind, Kind::Expense);
        let p: Profile = serde_json::from_str(r#"{"start_balance":3000,"goal_date":"2026-11-30","lang":"th"}"#).unwrap();
        assert_eq!(p.start_balance, 3000.0);
        assert!(p.daily_budget.is_none());
    }
}
