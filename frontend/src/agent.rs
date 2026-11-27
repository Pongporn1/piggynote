//! ลงมือทำตามที่แม่หมอเหมียวเสนอ — หลังผู้ใช้กด "ยืนยัน" บนการ์ดเท่านั้น
//!
//! แต่ละงานใช้ API ตัวเดียวกับหน้าจอปกติ (จด / รายการประจำ / ยืม-ให้ยืม / โปรไฟล์) จึงผ่านการตรวจ
//! ฝั่งเซิร์ฟเวอร์เหมือนกดเองทุกอย่าง และอัปเดตหน้าจอทันทีเหมือนทำจากหน้านั้นๆ

use leptos::prelude::*;
use crate::api;
use crate::i18n::{self, tr, Lang};
use crate::state::{AppState, Tab, Theme};
use piggy_core::agent::{resolve, Action, Screen};
use piggy_core::category;
use piggy_core::discipline::{Planned, SavingsGoal, Wish, WishStatus};
use piggy_core::{Kind, NewTx, Tx};

/// รายการล่าสุดที่ผู้ใช้จดเอง (ไม่นับที่แอปลงให้อัตโนมัติ) — เป้าหมายของ "แก้/ลบรายการล่าสุด"
pub fn last_manual(txs: &[Tx]) -> Option<Tx> {
    txs.iter()
        .filter(|t| !t.is_auto() && !t.id.starts_with("local-"))
        .max_by(|a, b| a.created_at.cmp(&b.created_at).then(a.date.cmp(&b.date)))
        .cloned()
}

/// ข้อความบนการ์ด — ตอนรอยืนยันจะบอกด้วยว่า "ของชิ้นไหน" (แก้/ลบอะไร) และเตือนถ้าดูเหมือนจดซ้ำ
pub fn card_text(st: AppState, a: &Action, l: Lang, pending: bool) -> String {
    let base = piggy_core::agent::describe(a, l == Lang::Th);
    if !pending {
        return base;
    }
    let is = tr(l, "คือ", "that's");
    let missing = || format!("{base} — ⚠️ {}", tr(l, "หาไม่เจอแล้ว (อาจถูกลบไปแล้ว)", "can't find it any more"));
    let tx_text = |t: &Tx| format!("\"{}\" {} ({})", t.note.clone().unwrap_or_else(|| super_cat(l, t.kind, &t.category)), i18n::money(t.amount), i18n::date_short(l, t.date));
    match a {
        Action::EditLastTx { .. } | Action::DeleteLastTx => match st.txs.with_untracked(|t| last_manual(t)) {
            Some(t) => format!("{base} — {is} {}", tx_text(&t)),
            None => format!("{base} — {}", tr(l, "ยังไม่มีรายการให้แก้", "nothing to change yet")),
        },
        Action::EditTx { target, .. } | Action::DeleteTx { target } => match find_tx(st, target) {
            Some(t) => format!("{base} — {is} {}", tx_text(&t)),
            None => missing(),
        },
        // จดใหม่: ถ้ามีรายการยอดเท่ากันใกล้ๆ วันเดียวกัน → เตือนว่าอาจซ้ำ (ต้องกด "จดซ้ำอยู่ดี" เท่านั้น)
        Action::AddTx { .. } => match duplicate_of(st, a) {
            Some(t) => format!("{base}\n⚠️ {} {}", tr(l, "ดูเหมือนจดไปแล้ว:", "Looks already recorded:"), tx_text(&t)),
            None => base,
        },
        Action::AddRecurring { .. } => match duplicate_recurring(st, a) {
            Some(r) => format!(
                "{base}\n⚠️ {} \"{}\" {} {} {}",
                tr(l, "ดูเหมือนมีรายการประจำนี้อยู่แล้ว:", "Looks like this recurring item already exists:"),
                r.name,
                i18n::money(r.amount),
                tr(l, "ทุกวันที่", "on day"),
                r.day
            ),
            None => base,
        },
        Action::EditRecurring { target, .. } => match st.recurring.with_untracked(|v| resolve(v, target, |x| &x.id).cloned()) {
            Some(x) => format!("{base} — {is} \"{}\" {} {} {}", x.name, i18n::money(x.amount), tr(l, "ทุกวันที่", "on day"), x.day),
            None => missing(),
        },
        Action::EditSavingsGoal { goal_ref, .. } => match profile_item(st, |d| resolve(&d.goals, goal_ref, |x| &x.id).cloned()) {
            Some(g) => format!("{base} — {is} \"{}\" ({} {} / {})", g.name, tr(l, "ออมแล้ว", "saved"), i18n::money(g.saved), i18n::money(g.target)),
            None => missing(),
        },
        Action::EditLoan { target, .. } => match st.loans.with_untracked(|v| resolve(v, target, |x| &x.id).cloned()) {
            Some(x) => {
                let who = match (x.direction, l) {
                    (piggy_core::LoanDir::Lend, Lang::Th) => format!("{} ยืมเรา", x.person),
                    (piggy_core::LoanDir::Borrow, Lang::Th) => format!("เรายืม{}", x.person),
                    (piggy_core::LoanDir::Lend, Lang::En) => format!("{} owes you", x.person),
                    (piggy_core::LoanDir::Borrow, Lang::En) => format!("you owe {}", x.person),
                };
                format!("{base} — {who} {} ({} {})", i18n::money(x.amount), tr(l, "เหลือ", "left"), i18n::money((x.amount - x.paid).max(0.0)))
            }
            None => missing(),
        },
        Action::RepayLoan { target, .. } | Action::DeleteLoan { target } => match st.loans.with_untracked(|v| resolve(v, target, |x| &x.id).cloned()) {
            Some(x) => {
                let who = match (x.direction, l) {
                    (piggy_core::LoanDir::Lend, Lang::Th) => format!("{} ยืมเรา", x.person),
                    (piggy_core::LoanDir::Borrow, Lang::Th) => format!("เรายืม{}", x.person),
                    (piggy_core::LoanDir::Lend, Lang::En) => format!("{} owes you", x.person),
                    (piggy_core::LoanDir::Borrow, Lang::En) => format!("you owe {}", x.person),
                };
                format!("{base} — {who} {} ({} {})", i18n::money(x.amount), tr(l, "เหลือ", "left"), i18n::money((x.amount - x.paid).max(0.0)))
            }
            None => missing(),
        },
        Action::DeleteRecurring { target } => match st.recurring.with_untracked(|v| resolve(v, target, |x| &x.id).cloned()) {
            Some(x) => format!("{base} — \"{}\" {} {} {}", x.name, i18n::money(x.amount), tr(l, "ทุกวันที่", "on day"), x.day),
            None => missing(),
        },
        Action::SavingsMove { target, .. } | Action::DeleteSavingsGoal { target } => match profile_item(st, |d| resolve(&d.goals, target, |x| &x.id).cloned()) {
            Some(g) => format!("{base} — \"{}\" ({} {} / {})", g.name, tr(l, "ออมแล้ว", "saved"), i18n::money(g.saved), i18n::money(g.target)),
            None => missing(),
        },
        Action::DecideWish { target, .. } => match profile_item(st, |d| resolve(&d.wishlist, target, |x| &x.id).cloned()) {
            Some(w) => format!("{base} — \"{}\" {}", w.name, i18n::money(w.price)),
            None => missing(),
        },
        Action::DeletePlanned { target } => match profile_item(st, |d| resolve(&d.planned, target, |x| &x.id).cloned()) {
            Some(p) => format!("{base} — \"{}\" {} ({})", p.name, i18n::money(p.amount), i18n::date_short(l, p.date)),
            None => missing(),
        },
        Action::SetBalance { .. } => format!("{base} ({} {})", tr(l, "ตอนนี้แอปคิดว่ามี", "app currently shows"), i18n::money(crate::pages::snapshot(st).balance)),
        _ => base,
    }
}

/// ตัวละครที่ "ถือการ์ด" ใบนี้ — ใครรับผิดชอบงานไหน (กำหนดตายตัว ไม่ขึ้นกับ AI)
#[allow(dead_code)]
pub fn owner(a: &Action) -> crate::cast::Who {
    use crate::cast::Who;
    match a {
        Action::AddTx { .. } | Action::EditLastTx { .. } | Action::DeleteLastTx | Action::EditTx { .. } | Action::DeleteTx { .. } => Who::Rabbit,
        Action::SetDailyBudget { .. } | Action::SetMonthlyBudget { .. } | Action::SetCategoryLimit { .. } | Action::NoSpend { .. } => Who::Shiba,
        Action::SetGoalDate { .. } | Action::SetMonthlyIncome { .. } => Who::Cat,
        Action::AddRecurring { .. } | Action::EditRecurring { .. } | Action::DeleteRecurring { .. } | Action::AddPlanned { .. } | Action::DeletePlanned { .. } => Who::Turtle,
        Action::AddWish { .. } | Action::DecideWish { .. } => Who::Sloth,
        Action::AddSavingsGoal { .. } | Action::EditSavingsGoal { .. } | Action::SavingsMove { .. } | Action::DeleteSavingsGoal { .. } => Who::Squirrel,
        Action::AddLoan { .. } | Action::EditLoan { .. } | Action::RepayLoan { .. } | Action::DeleteLoan { .. } => Who::Fox,
        Action::SetBalance { .. } => Who::Pig,
        Action::SetNickname { .. } | Action::SetTheme { .. } | Action::SetLang { .. } | Action::Open { .. } => Who::Owl,
    }
}

/// การ์ด "จด" ที่น่าจะซ้ำของเดิม: ชนิดเดียวกัน ยอดเท่ากัน (±0.5) วันห่างไม่เกิน 3 วัน
pub fn duplicate_of(st: AppState, a: &Action) -> Option<Tx> {
    let Action::AddTx { kind, amount, date, .. } = a else { return None };
    let day = date.unwrap_or_else(|| st.clock.get_untracked().today);
    st.txs.with_untracked(|t| {
        t.iter()
            .filter(|x| x.kind == *kind && (x.amount - amount).abs() < 0.5 && (x.date - day).num_days().abs() <= 3)
            .min_by_key(|x| (x.date - day).num_days().abs())
            .cloned()
    })
}

/// รายการประจำที่น่าจะซ้ำของเดิม: ชนิดเดียวกัน ชื่อเหมือนกัน หรือวันเดียวกันและยอดใกล้กัน (±0.5)
pub fn duplicate_recurring(st: AppState, a: &Action) -> Option<piggy_core::Recurring> {
    let Action::AddRecurring { kind, name, amount, day, .. } = a else { return None };
    let n = name.trim().to_lowercase();
    st.recurring.with_untracked(|v| {
        v.iter()
            .find(|r| r.active && r.kind == *kind && (r.name.trim().to_lowercase() == n || (r.day == *day && (r.amount - amount).abs() < 0.5)))
            .cloned()
    })
}

pub fn has_duplicate(st: AppState, a: &Action) -> bool {
    duplicate_of(st, a).is_some() || duplicate_recurring(st, a).is_some()
}

fn find_tx(st: AppState, target: &str) -> Option<Tx> {
    st.txs.with_untracked(|t| resolve(t, target, |x| &x.id).cloned())
}

fn profile_item<T>(st: AppState, f: impl FnOnce(&piggy_core::discipline::Discipline) -> Option<T>) -> Option<T> {
    st.profile.with_untracked(|p| p.as_ref().and_then(|p| f(&p.discipline)))
}

fn super_cat(l: Lang, kind: Kind, id: &str) -> String {
    let c = category::find_or_other(kind, id);
    if l == Lang::Th { c.th.to_string() } else { c.en.to_string() }
}

/// แก้โปรไฟล์ (งบ เป้าหมาย ชื่อเล่น พักก่อนซื้อ ฯลฯ) แล้วบันทึกขึ้นเซิร์ฟเวอร์
async fn save_profile(st: AppState, change: impl FnOnce(&mut piggy_core::Profile)) -> Result<(), String> {
    let mut p = st.profile.get_untracked().unwrap_or_default();
    change(&mut p);
    let saved = api::save_profile(st, &p).await?;
    st.profile.set(Some(saved));
    st.persist_cache();
    Ok(())
}

fn sort_txs(v: &mut [Tx]) {
    v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
}

/// ทำงานหนึ่งชิ้น — คืนข้อความสั้นๆ ไว้โชว์บนการ์ดเมื่อสำเร็จ
pub async fn run(st: AppState, a: Action, ask_open: Option<crate::cast::AskOpen>, slip_payee: Option<String>) -> Result<String, String> {
    let l = st.lang.get_untracked();
    let today = st.clock.get_untracked().today;
    let done = tr(l, "เรียบร้อย", "Done").to_string();
    match a {
        Action::AddTx { kind, amount, category, note, date } => {
            let tx = NewTx { kind, amount, category, note, date: date.unwrap_or(today) };
            let (saved, queued) = api::add_tx_or_queue(st, &tx).await?;
            let saved_id = saved.id.clone();
            st.txs.update(|v| {
                v.insert(0, saved);
                sort_txs(v);
            });
            st.persist_cache();
            if !queued {
                if let Some(payee) = slip_payee {
                    crate::smart::remember_payees(st, vec![(payee, saved_id)]).await;
                }
            }
            Ok(if queued { tr(l, "เก็บไว้ในเครื่องก่อน จะส่งเมื่อมีเน็ต", "Saved offline, will sync").into() } else { tr(l, "จดแล้ว", "Recorded").into() })
        }
        Action::EditLastTx { amount, category, note } => {
            let t = st.txs.with_untracked(|t| last_manual(t)).ok_or_else(|| tr(l, "ยังไม่มีรายการให้แก้", "Nothing to edit").to_string())?;
            let cat = category.filter(|c| category::find(t.kind, c).is_some()).unwrap_or(t.category.clone());
            let new = NewTx { kind: t.kind, amount: amount.unwrap_or(t.amount), category: cat, note: note.or(t.note.clone()), date: t.date };
            let saved = api::update_tx(st, &t.id, &new).await?;
            st.txs.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == t.id) {
                    *x = saved;
                }
                sort_txs(v);
            });
            st.persist_cache();
            Ok(tr(l, "แก้แล้ว", "Updated").into())
        }
        Action::DeleteLastTx => {
            let t = st.txs.with_untracked(|t| last_manual(t)).ok_or_else(|| tr(l, "ยังไม่มีรายการให้ลบ", "Nothing to delete").to_string())?;
            api::delete_tx(st, &t.id).await?;
            st.txs.update(|v| v.retain(|x| x.id != t.id));
            st.persist_cache();
            Ok(tr(l, "ลบแล้ว", "Deleted").into())
        }
        Action::SetDailyBudget { amount } => save_profile(st, |p| p.daily_budget = amount).await.map(|_| done),
        Action::SetMonthlyBudget { month, amount } => st.save_preferences(move |d| {
            let month = piggy_core::discipline::month_start(month.unwrap_or(today));
            if let Some(amount) = amount {
                d.monthly_budgets.insert(month, amount);
            } else {
                d.monthly_budgets.remove(&month);
            }
        }).await.map(|_| done),
        Action::SetGoalDate { date } => save_profile(st, |p| p.goal_date = date).await.map(|_| done),
        Action::SetCategoryLimit { category, amount } => save_profile(st, |p| {
            match amount {
                Some(a) => { p.discipline.category_limits.insert(category, a); }
                None => { p.discipline.category_limits.remove(&category); }
            }
        }).await.map(|_| done),
        Action::SetNickname { name } => save_profile(st, |p| p.nickname = Some(name)).await.map(|_| done),
        Action::NoSpend { date } => save_profile(st, |p| p.discipline.toggle_no_spend(date, true)).await.map(|_| done),
        Action::AddPlanned { name, amount, date, category } => save_profile(st, |p| {
            p.discipline.planned.push(Planned { id: crate::pages::new_id(), name, amount, date, category: category.unwrap_or_else(|| "other".into()) });
            p.discipline.planned.sort_by_key(|x| x.date);
        }).await.map(|_| done),
        Action::AddWish { name, price } => save_profile(st, |p| {
            p.discipline.wishlist.push(Wish { id: crate::pages::new_id(), name, price, category: "shopping".into(), added_ms: js_sys::Date::now(), status: WishStatus::Waiting });
        }).await.map(|_| tr(l, "ใส่ไว้ในพักก่อนซื้อแล้ว", "Added to wishlist").into()),
        Action::AddSavingsGoal { name, target, deadline } => save_profile(st, |p| {
            p.discipline.goals.push(SavingsGoal { id: crate::pages::new_id(), name, target, saved: 0.0, deadline, icon: "star".into() });
        }).await.map(|_| done),
        Action::SetMonthlyIncome { amount } => save_profile(st, |p| p.discipline.about.monthly_income = Some(amount)).await.map(|_| done),
        Action::AddRecurring { kind, name, amount, day, category } => {
            let r = piggy_core::NewRecurring { kind, name, amount, day, category, start_date: today };
            let saved = api::add_recurring(st, &r).await?;
            st.recurring.update(|v| {
                v.push(saved);
                v.sort_by_key(|r| (r.kind == Kind::Expense, r.day));
            });
            st.persist_cache();
            // ถ้าวันนี้ตรงกับวันเงินเข้า/ออกพอดี ลงให้เลย (เหมือนตั้งจากหน้ารายการประจำ)
            if api::sync_recurring(st).await.unwrap_or(0) > 0 {
                api::reload(st).await;
            }
            Ok(done)
        }
        Action::AddLoan { direction, person, amount, due, paid_for } => {
            let n = piggy_core::NewLoan { direction, person, amount, date: today, due_date: due, note: paid_for.clone() };
            api::add_loan_full(st, &n, paid_for.as_deref()).await?;
            Ok(done)
        }
        Action::SetTheme { theme } => {
            st.set_theme(match theme.as_str() { "dark" => Theme::Dark, "light" => Theme::Light, _ => Theme::Auto });
            Ok(done)
        }
        Action::SetLang { lang } => {
            st.set_lang(if lang == "en" { Lang::En } else { Lang::Th });
            Ok(done)
        }
        Action::EditTx { target, kind, amount, category, note, date } => {
            let t = find_tx(st, &target).ok_or_else(|| tr(l, "หารายการนี้ไม่เจอ", "Entry not found").to_string())?;
            let k = kind.unwrap_or(t.kind);
            // หมวดต้องเข้ากับชนิด (รายรับ/รายจ่าย) — ไม่งั้นใช้ "อื่นๆ"
            let cat = match category {
                Some(c) => category::find_or_other(k, &c).id.to_string(),
                None if category::find(k, &t.category).is_some() => t.category.clone(),
                None => category::find_or_other(k, "other").id.to_string(),
            };
            let new = NewTx { kind: k, amount: amount.unwrap_or(t.amount), category: cat, note: note.or(t.note.clone()), date: date.unwrap_or(t.date) };
            let saved = api::update_tx(st, &t.id, &new).await?;
            st.txs.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == t.id) {
                    *x = saved;
                }
                sort_txs(v);
            });
            st.persist_cache();
            Ok(tr(l, "แก้แล้ว", "Updated").into())
        }
        Action::DeleteTx { target } => {
            let t = find_tx(st, &target).ok_or_else(|| tr(l, "หารายการนี้ไม่เจอ", "Entry not found").to_string())?;
            api::delete_tx(st, &t.id).await?;
            st.txs.update(|v| v.retain(|x| x.id != t.id));
            st.persist_cache();
            Ok(tr(l, "ลบแล้ว", "Deleted").into())
        }
        Action::RepayLoan { target, amount } => {
            let loan = st.loans.with_untracked(|v| resolve(v, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการยืมนี้ไม่เจอ", "Loan not found").to_string())?;
            let left = (loan.amount - loan.paid).max(0.0);
            if left <= 0.005 {
                return Err(tr(l, "รายการนี้คืนครบไปแล้ว", "Already fully repaid").into());
            }
            let paid = (loan.paid + amount.unwrap_or(left).min(left)).min(loan.amount);
            let u = piggy_core::model::LoanUpdate { paid, settled: paid >= loan.amount - 0.005 };
            let saved = api::update_loan(st, &loan.id, &u).await?;
            let closed = saved.settled;
            st.loans.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == saved.id) {
                    *x = saved;
                }
            });
            st.persist_cache();
            Ok(if closed { tr(l, "คืนครบแล้ว ปิดรายการ", "Fully repaid — closed").into() } else { tr(l, "บันทึกการคืนแล้ว", "Repayment saved").into() })
        }
        Action::DeleteLoan { target } => {
            let loan = st.loans.with_untracked(|v| resolve(v, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการยืมนี้ไม่เจอ", "Loan not found").to_string())?;
            api::delete_loan(st, &loan.id).await?;
            st.loans.update(|v| v.retain(|x| x.id != loan.id));
            st.persist_cache();
            Ok(tr(l, "ลบแล้ว", "Deleted").into())
        }
        Action::DeleteRecurring { target } => {
            let r = st.recurring.with_untracked(|v| resolve(v, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการประจำนี้ไม่เจอ", "Recurring item not found").to_string())?;
            api::delete_recurring(st, &r.id).await?;
            st.recurring.update(|v| v.retain(|x| x.id != r.id));
            st.persist_cache();
            Ok(tr(l, "เลิกแล้ว (รายการที่ลงไปแล้วยังอยู่)", "Stopped (past entries kept)").into())
        }
        Action::SavingsMove { target, amount } => {
            let g = profile_item(st, |d| resolve(&d.goals, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หาเป้าออมนี้ไม่เจอ", "Savings goal not found").to_string())?;
            if amount > 0.0 && amount > crate::pages::snapshot(st).balance + 0.005 {
                return Err(tr(l, "เงินในมือไม่พอหยอด", "Not enough money on hand").into());
            }
            if amount < 0.0 && -amount > g.saved + 0.005 {
                return Err(tr(l, "ถอนเกินที่ออมไว้", "That's more than you've saved").into());
            }
            save_profile(st, |p| {
                if let Some(x) = p.discipline.goals.iter_mut().find(|x| x.id == g.id) {
                    x.saved = (x.saved + amount).clamp(0.0, 100_000_000.0);
                }
            })
            .await?;
            Ok(if amount > 0.0 { tr(l, "หยอดกระปุกแล้ว", "Saved!").into() } else { tr(l, "ถอนคืนเข้าเงินในมือแล้ว", "Moved back to your balance").into() })
        }
        Action::DeleteSavingsGoal { target } => {
            let g = profile_item(st, |d| resolve(&d.goals, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หาเป้าออมนี้ไม่เจอ", "Savings goal not found").to_string())?;
            save_profile(st, |p| p.discipline.goals.retain(|x| x.id != g.id)).await.map(|_| done)
        }
        Action::DecideWish { target, buy } => {
            let w = profile_item(st, |d| resolve(&d.wishlist, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หาของชิ้นนี้ไม่เจอ", "Wishlist item not found").to_string())?;
            if w.status != WishStatus::Waiting {
                return Err(tr(l, "ของชิ้นนี้ตัดสินใจไปแล้ว", "Already decided").into());
            }
            if buy {
                let tx = NewTx { kind: Kind::Expense, amount: w.price, category: w.category.clone(), note: Some(w.name.clone()), date: today };
                let (saved, _) = api::add_tx_or_queue(st, &tx).await?;
                st.txs.update(|v| {
                    v.insert(0, saved);
                    sort_txs(v);
                });
                st.persist_cache();
            }
            save_profile(st, |p| {
                if let Some(x) = p.discipline.wishlist.iter_mut().find(|x| x.id == w.id) {
                    x.status = if buy { WishStatus::Bought } else { WishStatus::Skipped };
                }
            })
            .await?;
            Ok(if buy { tr(l, "บันทึกการซื้อแล้ว", "Purchase recorded").into() } else { format!("{} {}", tr(l, "เก่งมาก! ประหยัดไป", "Nice! You saved"), i18n::money(w.price)) })
        }
        Action::DeletePlanned { target } => {
            let x = profile_item(st, |d| resolve(&d.planned, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการนี้ไม่เจอ", "Not found").to_string())?;
            save_profile(st, |p| p.discipline.planned.retain(|y| y.id != x.id)).await.map(|_| done)
        }
        Action::SetBalance { amount } => {
            // เงินในมือ = ยอดตั้งต้น + รายรับ − รายจ่าย + ผลของยืม/ให้ยืม − เงินในเป้าออม → ย้อนหายอดตั้งต้นที่ทำให้ได้ยอดนี้พอดี
            let (txs, loans) = (st.txs.get_untracked(), st.loans.get_untracked());
            save_profile(st, |p| {
                p.start_balance = piggy_core::cash::start_balance_for(amount, &txs, &loans, piggy_core::discipline::savings_total(&p.discipline), today);
            })
            .await
            .map(|_| done)
        }
        Action::EditRecurring { target, kind, name, amount, day, category } => {
            let r = st.recurring.with_untracked(|v| resolve(v, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการประจำนี้ไม่เจอ", "Recurring item not found").to_string())?;
            let k = kind.unwrap_or(r.kind);
            let cat = match category {
                Some(c) => category::find_or_other(k, &c).id.to_string(),
                None if category::find(k, &r.category).is_some() => r.category.clone(),
                None => category::find_or_other(k, "other").id.to_string(),
            };
            let u = piggy_core::model::RecurringUpdate {
                kind: k,
                name: name.unwrap_or_else(|| r.name.clone()),
                amount: amount.unwrap_or(r.amount),
                day: day.unwrap_or(r.day),
                category: cat,
            };
            let saved = api::update_recurring(st, &r.id, &u).await?;
            st.recurring.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == r.id) {
                    *x = saved;
                }
                v.sort_by_key(|x| (x.kind == Kind::Expense, x.day));
            });
            st.persist_cache();
            Ok(tr(l, "แก้แล้ว", "Updated").into())
        }
        Action::EditSavingsGoal { goal_ref, name, target, deadline } => {
            let g = profile_item(st, |d| resolve(&d.goals, &goal_ref, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หาเป้าออมนี้ไม่เจอ", "Savings goal not found").to_string())?;
            save_profile(st, |p| {
                if let Some(x) = p.discipline.goals.iter_mut().find(|x| x.id == g.id) {
                    if let Some(n) = name { x.name = n; }
                    if let Some(t) = target { x.target = t; }
                    if let Some(d) = deadline { x.deadline = Some(d); }
                }
            })
            .await?;
            Ok(tr(l, "แก้แล้ว", "Updated").into())
        }
        Action::EditLoan { target, person, amount, due, note } => {
            let loan = st.loans.with_untracked(|v| resolve(v, &target, |x| &x.id).cloned()).ok_or_else(|| tr(l, "หารายการยืมนี้ไม่เจอ", "Loan not found").to_string())?;
            let new_amount = amount.unwrap_or(loan.amount);
            if new_amount + 0.005 < loan.paid {
                return Err(tr(l, "ยอดใหม่น้อยกว่ายอดที่คืนไปแล้ว", "New amount is less than already repaid").into());
            }
            let edit = piggy_core::model::LoanEdit {
                person: person.unwrap_or_else(|| loan.person.clone()),
                amount: new_amount,
                due_date: due.or(loan.due_date),
                note: note.or(loan.note.clone()),
            };
            let saved = api::edit_loan(st, &loan.id, &edit).await?;
            st.loans.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == saved.id) {
                    *x = saved;
                }
            });
            st.persist_cache();
            Ok(tr(l, "แก้แล้ว", "Updated").into())
        }
        Action::Open { screen } => {
            st.tab.set(match screen {
                Screen::Home => Tab::Home,
                Screen::Add => Tab::Add,
                Screen::Stats => Tab::Stats,
                Screen::History => Tab::History,
                Screen::Settings => Tab::Settings,
                Screen::Recurring => Tab::Recurring,
                Screen::Loans => Tab::Loans,
                Screen::Scan => Tab::Scan,
                Screen::Habits => Tab::Discipline,
                Screen::Savings => Tab::Savings,
                Screen::Wishlist => Tab::Wishlist,
            });
            // ปิดแผ่นแชตให้เห็นหน้าที่เปิด
            if let Some(open) = ask_open {
                leptos::prelude::Set::try_set(&open.0, false);
            }
            Ok(done)
        }
    }
}
