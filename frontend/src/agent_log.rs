//! Idempotency guard และ Agent Activity & Undo Log ฝั่งเครื่อง
//!
//! - กันกดซ้ำ/รีโหลดซ้ำด้วย `action_key` ต่อบัญชี (`piggynote.agent_done.<uid>`, สูงสุด 100 รายการ)
//! - บันทึกทุกงานที่ Agent ทำให้ (`piggynote.agent_log.<uid>`, สูงสุด 50 รายการ) พร้อม `UndoOp` เพื่อย้อนกลับได้ใน 1 แตะ
//! - ชื่อคีย์ขึ้นต้นด้วย `piggynote.` จึงถูกล้างอัตโนมัติเมื่อออกจากระบบ/สลับบัญชี (ดู `api::clear_user_data`)

use crate::api;
use crate::i18n::tr;
use crate::state::AppState;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use piggy_core::model::{Kind, LoanEdit, LoanUpdate, NewLoan, NewRecurring, NewTx, Profile, RecurringUpdate};
use serde::{Deserialize, Serialize};

const MAX_DONE_KEYS: usize = 100;
const MAX_LOG_ENTRIES: usize = 50;

thread_local! {
    /// สัญญาณแจ้ง UI (การ์ดแชต + หน้าตั้งค่า) ให้รีเฟรชเมื่อมีบันทึกใหม่หรือกดย้อนกลับ
    static LOG_VER: ArcRwSignal<u64> = ArcRwSignal::new(0);
}

pub fn track_version() {
    LOG_VER.with(|s| {
        let _ = s.get();
    });
}

fn bump_version() {
    LOG_VER.with(|s| {
        let next = s.get_untracked().wrapping_add(1);
        s.set(next);
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentSource {
    Chat,
    Proactive,
    Autopilot,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum UndoOp {
    DeleteTx { id: String },
    RestoreTx { id: String, prev: NewTx },
    RecreateTx { tx: NewTx },
    RestoreProfile { prev: Box<Profile> },
    DeleteRecurring { id: String },
    RestoreRecurring { id: String, prev: RecurringUpdate },
    RecreateRecurring { rec: NewRecurring },
    DeleteLoan { id: String },
    RestoreLoanPaid { id: String, paid: f64, settled: bool },
    RestoreLoanEdit { id: String, prev: LoanEdit },
    RecreateLoan { loan: NewLoan },
    Batch { ops: Vec<UndoOp> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentLogEntry {
    pub id: String,
    pub action_key: String,
    pub source: AgentSource,
    pub summary: String,
    pub ts_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo: Option<UndoOp>,
    #[serde(default)]
    pub undone: bool,
}

fn done_key(uid: &str) -> String {
    format!("piggynote.agent_done.{uid}")
}

fn log_key(uid: &str) -> String {
    format!("piggynote.agent_log.{uid}")
}

pub fn account_id(st: AppState) -> String {
    st.session
        .with_untracked(|s| {
            s.as_ref().and_then(|x| {
                piggy_core::jwt::claims(&x.access_token)
                    .map(|c| c.sub)
                    .or_else(|| x.email.clone())
            })
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "anon".into())
}

fn push_bounded_key(list: &mut Vec<String>, key: String) {
    if list.iter().any(|k| k == &key) {
        return;
    }
    list.push(key);
    let extra = list.len().saturating_sub(MAX_DONE_KEYS);
    if extra > 0 {
        list.drain(..extra);
    }
}

fn push_bounded_log(list: &mut Vec<AgentLogEntry>, entry: AgentLogEntry) {
    list.insert(0, entry);
    list.truncate(MAX_LOG_ENTRIES);
}

pub fn is_executed(uid: &str, action_key: &str) -> bool {
    if action_key.is_empty() {
        return false;
    }
    let keys: Vec<String> = LocalStorage::get(done_key(uid)).unwrap_or_default();
    keys.iter().any(|k| k == action_key)
}

pub fn mark_executed(uid: &str, action_key: &str) {
    if action_key.is_empty() {
        return;
    }
    let mut keys: Vec<String> = LocalStorage::get(done_key(uid)).unwrap_or_default();
    push_bounded_key(&mut keys, action_key.to_string());
    let _ = LocalStorage::set(done_key(uid), &keys);
}

pub fn record_log(uid: &str, action_key: &str, source: AgentSource, summary: String, undo: Option<UndoOp>) -> AgentLogEntry {
    let entry = AgentLogEntry {
        id: crate::pages::new_id(),
        action_key: action_key.to_string(),
        source,
        summary,
        ts_ms: js_sys::Date::now(),
        undo,
        undone: false,
    };
    let mut list: Vec<AgentLogEntry> = LocalStorage::get(log_key(uid)).unwrap_or_default();
    push_bounded_log(&mut list, entry.clone());
    let _ = LocalStorage::set(log_key(uid), &list);
    bump_version();
    entry
}

pub fn list_log(uid: &str) -> Vec<AgentLogEntry> {
    LocalStorage::get(log_key(uid)).unwrap_or_default()
}

pub fn find_entry(uid: &str, entry_id: &str) -> Option<AgentLogEntry> {
    list_log(uid).into_iter().find(|e| e.id == entry_id)
}

fn mark_undone(uid: &str, entry_id: &str) {
    let mut list: Vec<AgentLogEntry> = LocalStorage::get(log_key(uid)).unwrap_or_default();
    if let Some(e) = list.iter_mut().find(|e| e.id == entry_id) {
        e.undone = true;
    }
    let _ = LocalStorage::set(log_key(uid), &list);
    bump_version();
}

fn sort_txs(v: &mut [piggy_core::Tx]) {
    v.sort_by(|a, b| b.date.cmp(&a.date).then(b.created_at.cmp(&a.created_at)));
}

async fn apply_undo(st: AppState, op: UndoOp) -> Result<(), String> {
    match op {
        UndoOp::DeleteTx { id } => {
            if !id.starts_with("local-") {
                api::delete_tx(st, &id).await?;
            }
            st.txs.update(|v| v.retain(|x| x.id != id));
            st.persist_cache();
            Ok(())
        }
        UndoOp::RestoreTx { id, prev } => {
            let saved = api::update_tx(st, &id, &prev).await?;
            st.txs.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == id) {
                    *x = saved;
                }
                sort_txs(v);
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::RecreateTx { tx } => {
            let (saved, _) = api::add_tx_or_queue(st, &tx).await?;
            st.txs.update(|v| {
                v.insert(0, saved);
                sort_txs(v);
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::RestoreProfile { mut prev } => {
            prev.updated_at = st.profile.get_untracked().and_then(|p| p.updated_at);
            let saved = api::save_profile(st, &prev).await?;
            st.profile.set(Some(saved));
            st.persist_cache();
            Ok(())
        }
        UndoOp::DeleteRecurring { id } => {
            api::delete_recurring(st, &id).await?;
            st.recurring.update(|v| v.retain(|x| x.id != id));
            st.persist_cache();
            Ok(())
        }
        UndoOp::RestoreRecurring { id, prev } => {
            let saved = api::update_recurring(st, &id, &prev).await?;
            st.recurring.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == id) {
                    *x = saved;
                }
                v.sort_by_key(|x| (x.kind == Kind::Expense, x.day));
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::RecreateRecurring { rec } => {
            let saved = api::add_recurring(st, &rec).await?;
            st.recurring.update(|v| {
                v.push(saved);
                v.sort_by_key(|x| (x.kind == Kind::Expense, x.day));
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::DeleteLoan { id } => {
            api::delete_loan(st, &id).await?;
            st.loans.update(|v| v.retain(|x| x.id != id));
            st.persist_cache();
            Ok(())
        }
        UndoOp::RestoreLoanPaid { id, paid, settled } => {
            let saved = api::update_loan(st, &id, &LoanUpdate { paid, settled }).await?;
            st.loans.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == saved.id) {
                    *x = saved;
                }
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::RestoreLoanEdit { id, prev } => {
            let saved = api::edit_loan(st, &id, &prev).await?;
            st.loans.update(|v| {
                if let Some(x) = v.iter_mut().find(|x| x.id == saved.id) {
                    *x = saved;
                }
            });
            st.persist_cache();
            Ok(())
        }
        UndoOp::RecreateLoan { loan } => {
            let saved = api::add_loan(st, &loan).await?;
            st.loans.update(|v| v.insert(0, saved));
            st.persist_cache();
            Ok(())
        }
        UndoOp::Batch { ops } => {
            for step in ops.into_iter().rev() {
                Box::pin(apply_undo(st, step)).await?;
            }
            Ok(())
        }
    }
}

/// ย้อนกลับรายการใน Agent Activity Log ตาม `entry_id`
pub async fn undo_entry(st: AppState, entry_id: &str) -> Result<String, String> {
    let l = st.lang.get_untracked();
    let uid = account_id(st);
    let entry = find_entry(&uid, entry_id).ok_or_else(|| tr(l, "ไม่พบรายการนี้ในประวัติ", "Activity entry not found").to_string())?;
    if entry.undone {
        return Err(tr(l, "ย้อนกลับไปแล้ว", "Already undone").into());
    }
    let op = entry.undo.ok_or_else(|| tr(l, "รายการนี้ย้อนกลับไม่ได้", "This action cannot be undone").to_string())?;
    apply_undo(st, op).await?;
    mark_undone(&uid, entry_id);
    Ok(tr(l, "ย้อนกลับเรียบร้อย", "Undone").into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idempotency_and_log_caps_and_undo_serde_roundtrip() {
        let mut keys = Vec::new();
        for i in 0..120 {
            push_bounded_key(&mut keys, format!("chat:1:{i}"));
        }
        assert_eq!(keys.len(), MAX_DONE_KEYS);
        assert_eq!(keys[0], "chat:1:20");
        // Duplicate key ignored
        push_bounded_key(&mut keys, "chat:1:119".into());
        assert_eq!(keys.len(), MAX_DONE_KEYS);

        let entry = AgentLogEntry {
            id: "log1".into(),
            action_key: "chat:5:0".into(),
            source: AgentSource::Autopilot,
            summary: "จดรายจ่าย ฿45 กาแฟ".into(),
            ts_ms: 1700000000000.0,
            undo: Some(UndoOp::Batch {
                ops: vec![
                    UndoOp::DeleteTx { id: "tx-1".into() },
                    UndoOp::RestoreLoanPaid { id: "ln-1".into(), paid: 100.0, settled: false },
                ],
            }),
            undone: false,
        };
        let rt: AgentLogEntry = serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
        assert_eq!(rt, entry);

        let mut logs = Vec::new();
        for i in 0..65 {
            push_bounded_log(&mut logs, AgentLogEntry { id: format!("e{i}"), ..entry.clone() });
        }
        assert_eq!(logs.len(), MAX_LOG_ENTRIES);
        assert_eq!(logs[0].id, "e64");
    }
}
