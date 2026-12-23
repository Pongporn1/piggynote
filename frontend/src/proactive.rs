//! การ์ดเตือนเชิงรุก (Proactive Agent Cards) บนหน้าแรก
//!
//! ตรวจจับ Cash-Cliff / Payday Autopilot / Watchdog จาก `piggy_core::proactive::scan`
//! แสดง Impact Preview (ก่อน → หลัง) และให้กดลงมือทำใน 1 แตะ พร้อมปุ่มย้อนกลับ (Undo) ทันที

use crate::agent_log::{self, AgentSource};
use crate::cast::sticker_anim;
use crate::i18n::{tr, Lang};
use crate::state::use_app;
use chrono::{Duration, NaiveDate};
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::proactive::{self, TriggerKind, Urgency};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const DISMISSED_KEY: &str = "piggynote.agent_dismissed";

#[derive(Clone, Serialize, Deserialize)]
struct DismissedItem {
    id: String,
    until: NaiveDate,
}

fn load_dismissed(today: NaiveDate) -> Vec<DismissedItem> {
    let list: Vec<DismissedItem> = LocalStorage::get(DISMISSED_KEY).unwrap_or_default();
    list.into_iter().filter(|d| d.until >= today).collect()
}

fn dismiss_id(id: &str, today: NaiveDate) {
    let mut list = load_dismissed(today);
    list.retain(|d| d.id != id);
    list.push(DismissedItem { id: id.to_string(), until: today + Duration::days(7) });
    let extra = list.len().saturating_sub(40);
    if extra > 0 {
        list.drain(..extra);
    }
    let _ = LocalStorage::set(DISMISSED_KEY, &list);
}

#[component]
pub fn ProactiveCards() -> impl IntoView {
    let st = use_app();
    let tick = RwSignal::new(0u32);
    let busy = RwSignal::new(HashMap::<String, bool>::new());
    // เก็บผลการ์ดที่เพิ่งกดยืนยันในรอบนี้ (id -> (ข้อความ, log_entry_id)) เพื่อให้กด Undo ได้ทันที
    let done_map = RwSignal::new(HashMap::<String, (String, Option<String>)>::new());

    view! {
        {move || {
            let _ = tick.get();
            agent_log::track_version();
            let l = st.lang.get();
            let today = st.today.get();
            let profile = st.profile.get().unwrap_or_default();
            if !profile.discipline.agent.proactive {
                return None;
            }
            let recs = st.recurring.get();
            let loans = st.loans.get();
            let pace = st.mind.get().map(|m| m.per_day);
            let triggers = st.txs.with(|txs| proactive::scan(&profile, txs, &recs, &loans, today, pace));
            let dismissed = load_dismissed(today);
            let uid = agent_log::account_id(st);
            let done_snapshot = done_map.get();

            let visible: Vec<_> = triggers
                .into_iter()
                .filter(|t| {
                    if dismissed.iter().any(|d| d.id == t.id) {
                        return false;
                    }
                    let ak = format!("proactive:{}", t.id);
                    // ถ้าเคยรันไปแล้วในเซสชันก่อน (ไม่ได้เพิ่งกดในหน้านี้) ให้ซ่อน
                    !(agent_log::is_executed(&uid, &ak) && !done_snapshot.contains_key(&t.id))
                })
                .take(1)
                .collect();

            if visible.is_empty() {
                return None;
            }

            Some(view! {
                <div class="proactive-stack pop" style="--i:1">
                    {visible.into_iter().map(|t| {
                        let tid = t.id.clone();
                        let tid_run = t.id.clone();
                        let tid_dismiss = t.id.clone();
                        let tid_busy = t.id.clone();
                        let ak = format!("proactive:{}", t.id);
                        let boss = crate::agent::owner(&t.action);
                        let urg_cls = match t.urgency {
                            Urgency::High => "high",
                            Urgency::Medium => "med",
                            Urgency::Low => "low",
                        };
                        let is_poke = st.pack.get().is_pokemon();
                        let boss_anim = match t.kind {
                            TriggerKind::CashCliff => crate::pack::PokeAnim::Hurt,
                            TriggerKind::PaydayAutopilot => crate::pack::PokeAnim::Hop,
                            TriggerKind::Watchdog => crate::pack::PokeAnim::Charge,
                        };
                        let badge = match (t.kind, is_poke) {
                            (TriggerKind::CashCliff, true) => tr(l, "⚡ Wild Alert · เงินขาดมือ", "⚡ Wild Alert · Cash-Cliff"),
                            (TriggerKind::PaydayAutopilot, true) => tr(l, "⚡ Pay Day · แบ่งเงินเข้า", "⚡ Pay Day · Autopilot"),
                            (TriggerKind::Watchdog, true) => tr(l, "🔍 PokéNav · จุดผิดปกติ", "🔍 PokéNav · Watchdog"),
                            (TriggerKind::CashCliff, false) => tr(l, "⚡ เตือนเงินขาดมือ", "⚡ Cash-Cliff Alert"),
                            (TriggerKind::PaydayAutopilot, false) => tr(l, "✨ แบ่งเงินวันเงินออก", "✨ Payday Autopilot"),
                            (TriggerKind::Watchdog, false) => tr(l, "🔍 ตรวจพบจุดผิดปกติ", "🔍 Watchdog"),
                        };
                        let title = if l == Lang::Th { t.title_th.clone() } else { t.title_en.clone() };
                        let body = if l == Lang::Th { t.body_th.clone() } else { t.body_en.clone() };
                        let btn_label = if l == Lang::Th { t.action_label_th.clone() } else { t.action_label_en.clone() };
                        let action_for_sim = t.action.clone();
                        let action_for_run = t.action.clone();
                        let done_info = done_snapshot.get(&tid).cloned();

                        view! {
                            <div class=format!("card proactive-card {urg_cls}")>
                                <div class="pc-head">
                                    <span class="pc-boss">{sticker_anim(boss, l, if is_poke { 44 } else { 32 }, Some(boss_anim))}</span>
                                    <div class="pc-titles">
                                        <span class="chip">{badge}</span>
                                        <b class="pc-title">{title}</b>
                                    </div>
                                    <button type="button" class="link small pc-close"
                                        aria-label=tr(l, "ซ่อนการเตือนนี้", "Dismiss")
                                        on:click=move |_| {
                                            dismiss_id(&tid_dismiss, today);
                                            tick.update(|n| *n += 1);
                                        }>"✕"</button>
                                </div>
                                <p class="small muted pc-body">{body}</p>
                                {done_info.is_none().then(|| {
                                    let imp = crate::agent::preview_actions(st, std::slice::from_ref(&action_for_sim));
                                    imp.and_then(|im| {
                                        let (txt, rcls) = crate::agent::format_impact(&im, l);
                                        (!txt.is_empty()).then(|| view! {
                                            <div class=format!("agent-impact {rcls}")>{txt}</div>
                                        })
                                    })
                                })}
                                <div class="pc-actions">
                                    {match done_info {
                                        Some((msg, maybe_eid)) => {
                                            let uid_now = uid.clone();
                                            let already_undone = maybe_eid
                                                .as_deref()
                                                .and_then(|eid| agent_log::find_entry(&uid_now, eid))
                                                .is_some_and(|e| e.undone);
                                            view! {
                                                <span class="agent-status ok">"✓ "{msg}</span>
                                                {(!already_undone).then_some(maybe_eid).flatten().map(|eid| {
                                                    let eid_run = eid.clone();
                                                    view! {
                                                        <button type="button" class="link small" on:click=move |_| {
                                                            let id = eid_run.clone();
                                                            spawn_local(async move {
                                                                match agent_log::undo_entry(st, &id).await {
                                                                    Ok(m) => st.notify(m),
                                                                    Err(e) => st.notify(e),
                                                                }
                                                            });
                                                        }>{tr(l, "↩ ย้อนกลับ", "↩ Undo")}</button>
                                                    }
                                                })}
                                                {already_undone.then(|| view! {
                                                    <span class="agent-status">"↩ "{tr(l, "ย้อนกลับแล้ว", "Undone")}</span>
                                                })}
                                            }.into_any()
                                        }
                                        None => {
                                            let is_busy = busy.with(|m| m.get(&tid_busy).copied().unwrap_or(false));
                                            view! {
                                                <button type="button" class="btn small" disabled=is_busy on:click=move |_| {
                                                    let tid = tid_run.clone();
                                                    let ak = ak.clone();
                                                    let act = action_for_run.clone();
                                                    busy.update(|m| { m.insert(tid.clone(), true); });
                                                    spawn_local(async move {
                                                        match crate::agent::run_tracked(st, &ak, AgentSource::Proactive, act, None, None).await {
                                                            Ok((msg, log_id)) => {
                                                                done_map.try_update(|m| { m.insert(tid.clone(), (msg.clone(), log_id)); });
                                                                st.notify(msg);
                                                            }
                                                            Err(e) => st.notify(e),
                                                        }
                                                        busy.try_update(|m| { m.insert(tid, false); });
                                                    });
                                                }>{if is_busy { tr(l, "กำลังทำ…", "Working…").to_string() } else { btn_label }}</button>
                                            }.into_any()
                                        }
                                    }}
                                </div>
                            </div>
                        }
                    }).collect_view()}
                </div>
            })
        }}
    }
}
