//! ร้านค้า & คลังธีม (Theme Shop & Inventory)
//!
//! - คลังธีมของฉัน: ธีม Classic (ดีฟอลต์ของแอป อยู่ถาวร) + ธีมที่ปลดล็อกแล้ว (สลับใช้งานได้ทันที)
//! - ร้านค้าธีม: พรีวิว Pokémon Storybook Edition (3 ฉากสีเทียน + 10 คู่หู Official Artwork / Pixel GIF)
//!   และช่องกรอกโค้ดปลดล็อก (ตรวจสอบฝั่งเซิร์ฟเวอร์เท่านั้น ไม่เก็บโค้ดในแอป)

use crate::api;
use crate::cast::{Buddy, Who, TEAM};
use crate::i18n::{tr, Lang};
use crate::icons;
use crate::pack::{self, ThemePack};
use crate::state::{use_app, Tab};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::discipline::THEME_CLASSIC;

#[component]
pub fn ShopPage() -> impl IntoView {
    let st = use_app();
    let code = RwSignal::new(String::new());
    let redeeming = RwSignal::new(false);
    let switching = RwSignal::new(false);
    let feedback = RwSignal::new(None::<(bool, String)>);
    let just_unlocked = RwSignal::new(false);
    let initial_wp = {
        let c = st.clock.get_untracked();
        pack::poke_wallpaper_for(c.today, c.minute).0
    };
    let preview_scene = RwSignal::new(initial_wp);
    let preview_anim = RwSignal::new(pack::PokeAnim::Idle);
    let wild_tap = RwSignal::new(false);
    let wild_tap_gen = StoredValue::new(0u32);
    let show_details = RwSignal::new(!st.owns_pack(ThemePack::Pokemon));

    // ดึงสิทธิ์คลังธีมล่าสุดจากเซิร์ฟเวอร์ — ใช้ pack_gen กันคำขอค้างกลับมาทับธีมที่ผู้ใช้เพิ่งกดสลับ
    spawn_local(async move {
        let gen = api::session_gen();
        let pack_gen = crate::state::AppState::pack_gen();
        if let Ok(inv) = api::fetch_shop_inventory(st).await {
            if api::session_gen() != gen || st.session.get_untracked().is_none() {
                return;
            }
            let cur_prof = st.profile.get_untracked();
            st.sync_pack_if_fresh(pack_gen, &cur_prof, &inv.unlocked);
            if crate::state::AppState::pack_gen() == pack_gen
                && !crate::state::AppState::is_pack_saving()
                && ThemePack::load_pending().is_none()
                && !inv.active.is_empty()
                && st.owns_pack(ThemePack::from_id(&inv.active))
            {
                st.set_pack(ThemePack::from_id(&inv.active));
            }
        }
    });

    let equip = move |target: ThemePack| {
        if switching.get_untracked() {
            return;
        }
        let l = st.lang.get_untracked();
        if !st.owns_pack(target) {
            st.notify(tr(l, "กรอกโค้ดเพื่อปลดล็อกธีมนี้ก่อนนะ", "Redeem a code to unlock this theme first"));
            return;
        }
        if st.pack.get_untracked() == target {
            return;
        }
        let prev = st.pack.get_untracked();
        let target_id = (target != ThemePack::Classic).then(|| target.id().to_string());
        // สลับหน้าตาให้เห็นทันที + จด pending ไว้กันหายตอนรีเฟรช/ออฟไลน์ + อัปเดตแคชโปรไฟล์ในเครื่อง
        st.set_pack_user(target);
        target.set_pending();
        st.profile.update(|cur| {
            if let Some(p) = cur {
                p.discipline.active_theme = target_id.clone();
            }
        });
        st.persist_cache();
        switching.set(true);
        crate::state::AppState::set_pack_saving(true);
        let gen = api::session_gen();
        let my_pack_gen = crate::state::AppState::pack_gen();
        spawn_local(async move {
            struct SwitchGuard(RwSignal<bool>);
            impl Drop for SwitchGuard {
                fn drop(&mut self) {
                    self.0.try_set(false);
                    crate::state::AppState::set_pack_saving(false);
                }
            }
            let _guard = SwitchGuard(switching);
            let l = st.lang.get_untracked();
            let res = api::save_profile_merged(st, |p| {
                p.discipline.active_theme = target_id.clone();
            })
            .await;
            if api::session_gen() != gen
                || st.session.get_untracked().is_none()
                || crate::state::AppState::pack_gen() != my_pack_gen
            {
                return;
            }
            match res {
                Ok((_, saved)) => {
                    ThemePack::clear_pending();
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    let msg = match (target, l) {
                        (ThemePack::Pokemon, Lang::Th) => "สวมใส่ธีมโปเกม่อนแล้ว! ปิก้า⚡",
                        (ThemePack::Pokemon, Lang::En) => "Pokémon Pokédex theme equipped! ⚡",
                        (ThemePack::Classic, Lang::Th) => "กลับมาใช้ธีมกระปุกจด คลาสสิกแล้ว 🐷",
                        (ThemePack::Classic, Lang::En) => "Switched back to Classic PiggyNote 🐷",
                    };
                    st.notify(msg);
                }
                Err(e) => {
                    let lower = e.to_ascii_lowercase();
                    let denied = lower.contains("403") || lower.contains("forbidden") || lower.contains("not owned");
                    if denied {
                        ThemePack::clear_pending();
                        st.set_pack_user(prev);
                        st.notify(e);
                    } else {
                        // ออฟไลน์หรือเซิร์ฟเวอร์ยุ่งชั่วคราว → คงธีมที่เลือกไว้ (pending จะซิงค์อัตโนมัติเมื่อออนไลน์)
                        st.notify(tr(
                            l,
                            "เปลี่ยนธีมในเครื่องแล้ว (จะซิงค์ขึ้นบัญชีอัตโนมัติ)",
                            "Switched locally (will sync automatically)",
                        ));
                    }
                }
            }
        });
    };

    let on_redeem = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if redeeming.get_untracked() {
            return;
        }
        let l = st.lang.get_untracked();
        let raw = code.get_untracked();
        let trimmed = raw.trim().to_string();
        if trimmed.len() < 4 {
            feedback.set(Some((false, tr(l, "กรุณากรอกโค้ดให้ครบอย่างน้อย 4 ตัวอักษร", "Please enter a code with at least 4 characters").into())));
            return;
        }
        redeeming.set(true);
        feedback.set(None);
        let gen = api::session_gen();
        spawn_local(async move {
            let res = api::redeem_theme_code(st, &trimmed).await;
            redeeming.try_set(false);
            if api::session_gen() != gen || st.session.get_untracked().is_none() {
                return;
            }
            let l = st.lang.get_untracked();
            match res {
                Ok(r) if r.ok => {
                    let mut unlocked: Vec<String> = r
                        .owned
                        .into_iter()
                        .filter(|t| t != THEME_CLASSIC)
                        .collect();
                    if let Some(tid) = r.theme_id.filter(|t| t != THEME_CLASSIC) {
                        if !unlocked.iter().any(|x| x == &tid) {
                            unlocked.push(tid);
                        }
                    }
                    if let Some(p) = r.profile {
                        st.profile.set(Some(p.clone()));
                        st.persist_cache();
                        st.sync_pack_from_profile(&Some(p), &unlocked);
                    } else {
                        let cur = st.profile.get_untracked();
                        st.sync_pack_from_profile(&cur, &unlocked);
                    }
                    code.try_set(String::new());
                    just_unlocked.try_set(true);
                    let msg = if r.status == "already_owned" {
                        tr(l, "บัญชีนี้มีธีมโปเกม่อนอยู่ในคลังแล้ว! กดสวมใส่ได้เลย", "You already own the Pokémon theme — equip it anytime!").to_string()
                    } else {
                        tr(l, "ปลดล็อกธีม Pokémon Storybook สำเร็จแล้ว! 🎉", "Pokémon Storybook theme unlocked! 🎉").to_string()
                    };
                    feedback.try_set(Some((true, msg.clone())));
                    st.notify(msg);
                }
                Ok(r) => {
                    let msg = match r.status.as_str() {
                        "expired" => tr(l, "โค้ดนี้หมดอายุแล้ว", "This code has expired."),
                        "exhausted" => tr(l, "โค้ดนี้ถูกใช้งานครบจำนวนสิทธิ์แล้ว", "This code has reached its redemption limit."),
                        "rate_limited" => tr(l, "ลองกรอกโค้ดบ่อยเกินไป กรุณารอสักครู่แล้วลองใหม่", "Too many attempts — please wait a few minutes and try again."),
                        "unavailable" => tr(l, "ระบบโค้ดยังไม่ได้เปิดใช้งานบนเซิร์ฟเวอร์", "Code redemption is not configured on the server yet."),
                        _ => tr(l, "โค้ดไม่ถูกต้อง กรุณาตรวจสอบตัวอักษรแล้วลองใหม่", "Invalid code — please double-check and try again."),
                    };
                    feedback.try_set(Some((false, msg.into())));
                }
                Err(e) => {
                    feedback.try_set(Some((false, e)));
                }
            }
        });
    };

    let scenes = pack::WALLPAPER_SCENES;
    let trigger_wild_hop = move || {
        let n = wild_tap_gen.get_value().wrapping_add(1);
        wild_tap_gen.set_value(n);
        wild_tap.set(true);
        set_timeout(
            move || {
                if wild_tap_gen.try_get_value() == Some(n) {
                    wild_tap.try_set(false);
                }
            },
            std::time::Duration::from_millis(1100),
        );
    };

    view! {
        <div class="sub-head">
            <button class="back" on:click=move |_| st.tab.set(Tab::Home) aria-label=move || tr(st.lang.get(), "กลับหน้าหลัก", "Back to home")>
                <span inner_html=icons::svg("back", 24, "#fff")></span>
            </button>
            <h2 class="hand">{move || tr(st.lang.get(), "ร้านค้า & คลังธีม", "Theme Shop & Inventory")}</h2>
        </div>

        <Buddy who=Who::Pig say=(
            "มาเลือกธีมเปลี่ยนบรรยากาศแอปกัน! ธีมดั้งเดิมยังเก็บไว้ในคลังให้เสมอ",
            "Refresh your app's entire vibe! Classic PiggyNote always stays in your inventory."
        )/>

        // ── 1) คลังธีมของฉัน ──
        <div class="card tape shop-inv pop" style="--i:0">
            <div class="row between">
                <h3 class="hand">{move || tr(st.lang.get(), "คลังธีมของฉัน", "My Inventory")}</h3>
                <span class="chip ok">{move || {
                    let count = 1 + usize::from(st.owns_pack(ThemePack::Pokemon));
                    match st.lang.get() {
                        Lang::Th => format!("มี {count} ธีม"),
                        Lang::En => format!("{count} owned"),
                    }
                }}</span>
            </div>
            <p class="muted small shop-sub">{move || tr(st.lang.get(),
                "สลับธีมได้ตลอดเวลา ข้อมูลการเงินและฟีเจอร์ทุกอย่างยังอยู่ครบเหมือนเดิม",
                "Switch anytime — all your financial data and features stay identical.")}</p>

            <div class="inv-list">
                // ธีมดั้งเดิม (ดีฟอลต์ของแอป อยู่ในคลังเสมอ)
                {move || {
                    let l = st.lang.get();
                    let active = st.pack.get() == ThemePack::Classic;
                    view! {
                        <div class="inv-item" class:active=active>
                            <div class="inv-head">
                                <div class="inv-thumb classic">
                                    <span inner_html=icons::svg("piggy", 38, "#ffc2d1")></span>
                                </div>
                                <div class="inv-meta">
                                    <b>{ThemePack::Classic.name(l)}</b>
                                    <span class="shop-tag default">{tr(l, "ดีฟอลต์", "Default")}</span>
                                </div>
                                <button type="button" class="btn small inv-btn" class:primary=!active
                                    disabled=move || active || switching.get()
                                    on:click=move |_| equip(ThemePack::Classic)>
                                    {if active { tr(l, "กำลังใช้ ✓", "Active ✓") } else { tr(l, "สวมใส่", "Equip") }}
                                </button>
                            </div>
                            <small class="muted inv-desc">{ThemePack::Classic.tagline(l)}</small>
                        </div>
                    }
                }}

                // ธีมโปเกม่อน (แสดงในคลังเมื่อปลดล็อกแล้ว)
                <Show when=move || st.owns_pack(ThemePack::Pokemon)>
                    {move || {
                        let l = st.lang.get();
                        let active = st.pack.get() == ThemePack::Pokemon;
                        view! {
                            <div class="inv-item poke" class:active=active>
                                <div class="inv-head">
                                    <div class="inv-thumb poke">
                                        {move || match st.poke_style.get() {
                                            pack::PokeStyle::ActionPmd => {
                                                let pw = st.active_pmd_who(Who::Pig);
                                                let (frames, fw, fh, dur_ms) = pack::poke_pmd_meta(pw, pack::PokeAnim::Idle);
                                                let (bw, bh) = pack::poke_pmd_box(fw, fh, 40);
                                                view! {
                                                    <span class="poke-pmd" style=format!("width:{bw}px;height:{bh}px")>
                                                        <img
                                                            class=format!("poke-pmd-strip pf-{frames}")
                                                            style=format!("animation-duration:{dur_ms}ms")
                                                            src=pack::poke_pmd_url(pw, pack::PokeAnim::Idle)
                                                            alt=""
                                                        />
                                                    </span>
                                                }.into_any()
                                            }
                                            style => {
                                                let id = st.active_poke_id(Who::Pig);
                                                let (src, _) = crate::pokedex::sprite_url(id, style, false);
                                                view! {
                                                    <img
                                                        class="poke-art"
                                                        src=src
                                                        alt=""
                                                        width="40"
                                                        height="40"
                                                        on:error=move |ev| crate::pokedex::handle_sprite_error(ev, id, Who::Pig, style, false)
                                                    />
                                                }.into_any()
                                            }
                                        }}
                                    </div>
                                    <div class="inv-meta">
                                        <b>{ThemePack::Pokemon.name(l)}</b>
                                        <span class="shop-tag poke">{if piggy_core::discipline::POKEMON_FREE_ACCESS {
                                            tr(l, "เปิดใช้ฟรี ✨", "Free ✨")
                                        } else {
                                            tr(l, "ปลดล็อกแล้ว", "Unlocked")
                                        }}</span>
                                    </div>
                                    <button type="button" class="btn small inv-btn" class:primary=!active
                                        disabled=move || active || switching.get()
                                        on:click=move |_| equip(ThemePack::Pokemon)>
                                        {if active { tr(l, "กำลังใช้ ✓", "Active ✓") } else { tr(l, "สวมใส่", "Equip") }}
                                    </button>
                                </div>
                                <small class="muted inv-desc">{ThemePack::Pokemon.tagline(l)}</small>
                                <div class="inv-poke-controls">
                                    <div class="seg shop-mode-seg">
                                        <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::Live3D
                                            on:click=move |_| st.set_poke_style(pack::PokeStyle::Live3D)>
                                            "3D Live ✨"
                                        </button>
                                        <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::ActionPmd
                                            on:click=move |_| st.set_poke_style(pack::PokeStyle::ActionPmd)>
                                            {move || tr(st.lang.get(), "5 ท่า 🕹️", "5-Act 🕹️")}
                                        </button>
                                        <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::Art
                                            on:click=move |_| st.set_poke_style(pack::PokeStyle::Art)>
                                            "Artwork"
                                        </button>
                                    </div>
                                    <button type="button" class="btn small inv-roll-btn"
                                        on:click=move |_| { st.reroll_wild_pokemon(); trigger_wild_hop(); }>
                                        "🎲 "
                                        {tr(l, "สุ่มตัวใหม่", "New")}
                                    </button>
                                </div>
                            </div>
                        }
                    }}
                </Show>
            </div>
        </div>

        // ── 2) ร้านค้าธีม (Featured Pack — พับเก็บไว้โดยค่าเริ่มต้นเมื่อมีธีมแล้ว กดเปิดดูรายละเอียดได้) ──
        <div class="card shop-card pop" class:collapsed=move || !show_details.get() style="--i:1">
            <button type="button" class="shop-details-toggle"
                aria-expanded=move || show_details.get().to_string()
                on:click=move |_| show_details.update(|v| *v = !*v)>
                <span class="shop-ball" inner_html=pack::pokeball_svg(34)></span>
                <span class="shop-banner-title">
                    <span class="shop-banner-top">
                        <b class="hand">"Pokémon Pokédex Edition"</b>
                        {move || {
                            let l = st.lang.get();
                            if piggy_core::discipline::POKEMON_FREE_ACCESS {
                                view! { <span class="shop-pill owned">{tr(l, "✨ ใช้ฟรีทุกคน", "✨ Free for all")}</span> }.into_any()
                            } else if st.owns_pack(ThemePack::Pokemon) {
                                view! { <span class="shop-pill owned">{tr(l, "ในคลัง ✓", "Owned ✓")}</span> }.into_any()
                            } else {
                                view! { <span class="shop-pill locked">{tr(l, "🔒 ใช้โค้ดเท่านั้น", "🔒 Code only")}</span> }.into_any()
                            }
                        }}
                    </span>
                    <small class="muted">{move || tr(st.lang.get(),
                        "พรีวิว 3 ฉากพื้นหลัง · หญ้าสูงสุ่มตัว (#001–#1025) · 10 คู่หูในเครื่อง",
                        "Preview 3 wallpapers · Wild encounters (#001–#1025) · 10 local buddies")}</small>
                    <span class="shop-toggle-pill">
                        {move || {
                            let l = st.lang.get();
                            if show_details.get() {
                                tr(l, "ซ่อนรายละเอียด ▴", "Hide details ▴")
                            } else {
                                tr(l, "ดูรายละเอียดธีม ▾", "View theme details ▾")
                            }
                        }}
                    </span>
                </span>
            </button>

            <Show when=move || show_details.get()>
            // พรีวิวพื้นหลังแอป 3 ฉาก 3D Parallax เคลื่อนไหว (สุ่มสลับ 3 เวลาต่อวัน: เช้า / บ่าย / ค่ำ)
            <div class="shop-showcase">
                {move || {
                    let scene_sig = Signal::derive(move || {
                        let idx = preview_scene.get().min(scenes.len() - 1);
                        scenes[idx].0
                    });
                    view! {
                        <div class=move || {
                            let idx = preview_scene.get().min(scenes.len() - 1);
                            format!("shop-stage scene-{}", scenes[idx].0)
                        }>
                            <pack::PokeSceneVideo class="shop-stage-img" scene_key=scene_sig/>
                            <div class="shop-stage-scrim"></div>
                            {move || {
                                let idx = preview_scene.get().min(scenes.len() - 1);
                                let l = st.lang.get();
                                let clk = st.clock.get();
                                let (order, cur_slot) = pack::poke_wallpaper_schedule(clk.today, clk.minute);
                                let active_idx = order[cur_slot];
                                let assigned_slot = order.iter().position(|&x| x == idx).unwrap_or(0);
                                let (_, _, emoji, th, en) = scenes[idx];
                                let is_now = idx == active_idx;
                                let desc = if is_now {
                                    match l {
                                        Lang::Th => format!("✨ กำลังเป็นพื้นหลังแอปตอนนี้ · รอบ{}", crate::pokedex::slot_label(cur_slot, l)),
                                        Lang::En => format!("✨ Active app wallpaper now · {}", crate::pokedex::slot_label(cur_slot, l)),
                                    }
                                } else {
                                    match l {
                                        Lang::Th => format!("คิวพื้นหลังวันนี้: รอบ{} (สุ่มเรียงใหม่ทุกวัน 3 เวลา)", crate::pokedex::slot_label(assigned_slot, l)),
                                        Lang::En => format!("Scheduled today: {} (shuffled 3× daily)", crate::pokedex::slot_label(assigned_slot, l)),
                                    }
                                };
                                view! {
                                    {is_now.then(|| view! {
                                        <span class="shop-live-badge">{tr(l, "● ใช้อยู่ตอนนี้", "● Active now")}</span>
                                    })}
                                    <div class="shop-stage-cap">
                                        <b>{format!("{emoji} {}", tr(l, th, en))}</b>
                                        <small>{desc}</small>
                                    </div>
                                }
                            }}
                        </div>
                    }
                }}
                <div class="shop-scene-tabs" role="tablist">
                    {scenes.into_iter().enumerate().map(|(i, (_, _, emoji, th, en))| view! {
                        <button type="button" class="chip" class:on=move || preview_scene.get() == i
                            on:click=move |_| preview_scene.set(i)>
                            {move || format!("{emoji} {}", tr(st.lang.get(), th, en))}
                        </button>
                    }).collect_view()}
                </div>
                {move || {
                    let l = st.lang.get();
                    let clk = st.clock.get();
                    let (order, cur_slot) = pack::poke_wallpaper_schedule(clk.today, clk.minute);
                    let slots = [
                        (0usize, tr(l, "เช้า", "Morning")),
                        (1usize, tr(l, "บ่าย", "Afternoon")),
                        (2usize, tr(l, "ค่ำ", "Night")),
                    ];
                    view! {
                        <div class="shop-wp-sched">
                            {slots.into_iter().map(|(s, slbl)| {
                                let sc_idx = order[s];
                                let (_, _, em, ..) = scenes[sc_idx];
                                let short = match sc_idx {
                                    0 => tr(l, "วานิโนโกะ", "Totodile"),
                                    1 => tr(l, "คาบิกอน", "Snorlax"),
                                    _ => tr(l, "โกดัก", "Psyduck"),
                                };
                                let active = s == cur_slot;
                                view! {
                                    <button type="button" class="shop-wp-slot" class:now=active
                                        on:click=move |_| preview_scene.set(sc_idx)>
                                        <small>{slbl}</small>
                                        <b>{format!("{em} {short}")}</b>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    }
                }}
            </div>

            // กล่องสวมใส่ทันที (เมื่อเปิดให้ทุกคนใช้ฟรี) หรือกล่องกรอกโค้ดปลดล็อก
            <div class="shop-redeem-box">
                <Show
                    when=move || !st.owns_pack(ThemePack::Pokemon)
                    fallback=move || view! {
                        <div class="shop-owned-bar">
                            <p class="small">{move || if just_unlocked.get() {
                                tr(st.lang.get(), "🎉 ปลดล็อกเรียบร้อย! กดปุ่มด้านล่างเพื่อเปลี่ยนโฉมแอปได้เลย", "🎉 Unlocked! Tap below to transform your app now.")
                            } else if piggy_core::discipline::POKEMON_FREE_ACCESS {
                                if st.pack.get() == ThemePack::Pokemon {
                                    tr(st.lang.get(), "⚡ กำลังใช้ธีม Pokémon Pokédex Edition อยู่ — พื้นหลังจะสุ่มเปลี่ยน 3 เวลาต่อวันอัตโนมัติ", "⚡ Pokémon Pokédex Edition is active — wallpapers & wild Pokémon rotate 3× daily.")
                                } else {
                                    tr(st.lang.get(), "✨ เปิดให้ทุกคนใช้ฟรีตอนนี้ ไม่ต้องกรอกโค้ด! กดสวมใส่เพื่อเปลี่ยนโฉมทั้งแอปได้เลย", "✨ Free for everyone right now — no code needed! Tap below to equip.")
                                }
                            } else {
                                tr(st.lang.get(), "คุณปลดล็อกธีมนี้แล้ว สลับใช้งานได้ตลอดจากคลังธีมด้านบน", "You already own this theme — switch anytime from your inventory.")
                            }}</p>
                            <Show when=move || st.pack.get() != ThemePack::Pokemon>
                                <button type="button" class="btn primary big" disabled=move || switching.get()
                                    on:click=move |_| equip(ThemePack::Pokemon)>
                                    {move || tr(st.lang.get(), "⚡ สวมใส่ธีมโปเกม่อนเลย!", "⚡ Equip Pokémon Theme!")}
                                </button>
                            </Show>
                        </div>
                    }
                >
                    <label class="shop-redeem-label" for="redeem-code-input">
                        {move || tr(st.lang.get(), "🔑 กรอกโค้ดเพื่อปลดล็อกธีมนี้", "🔑 Enter redeem code to unlock")}
                    </label>
                    <form class="shop-redeem-form" on:submit=on_redeem>
                        <input
                            id="redeem-code-input"
                            type="text"
                            maxlength="48"
                            autocomplete="off"
                            autocapitalize="characters"
                            spellcheck="false"
                            placeholder=move || tr(st.lang.get(), "กรอกโค้ด เช่น POKE-XXXX", "Enter code e.g. POKE-XXXX")
                            prop:value=move || code.get()
                            on:input=move |ev| code.set(event_target_value(&ev))
                        />
                        <button type="submit" class="btn primary shop-redeem-btn" disabled=move || redeeming.get() || code.with(|c| c.trim().is_empty())>
                            {move || if redeeming.get() {
                                tr(st.lang.get(), "ตรวจ…", "Wait…")
                            } else {
                                tr(st.lang.get(), "ปลดล็อก", "Redeem")
                            }}
                        </button>
                    </form>
                    <p class="muted small shop-redeem-hint">
                        {move || tr(st.lang.get(),
                            "ธีมนี้ปลดล็อกได้ด้วยโค้ดเท่านั้น — หลังปลดล็อกจะผูกกับบัญชีคุณถาวรและใช้ได้ทุกเครื่อง",
                            "Unlockable by code only — once redeemed, it's permanently linked to your account across devices.")}
                    </p>
                </Show>

                {move || feedback.get().map(|(ok, msg)| view! {
                    <p class=if ok { "shop-msg ok" } else { "shop-msg bad" } role="status">{msg}</p>
                })}
            </div>

            // หญ้าสูงสุ่มเจอโปเกม่อนครบทั้ง 1,025 ตัว (#001–#1025)
            <div class="shop-wild-box">
                <div class="shop-wild-head">
                    <div>
                        <b class="hand">{move || tr(st.lang.get(), "🌿 สุ่มเจอโปเกม่อนได้ทุกตัว (#001–#1025)", "🌿 Wild Encounters (#001–#1025)")}</b>
                        <small class="muted">{move || tr(st.lang.get(),
                            "สุ่มเปลี่ยนอัตโนมัติ 3 เวลาต่อวันทั่วทั้งแอป หรือกดสุ่มตัวใหม่ได้ตลอด (ออฟไลน์ตกกลับมาใช้ 10 ตัวในเครื่อง)",
                            "Rotates 3× daily across all 1,025 Pokémon, or re-roll anytime (auto-falls back to 10 local buddies offline)")}</small>
                    </div>
                </div>
                {move || {
                    let l = st.lang.get();
                    let style = st.poke_style.get();
                    let clk = st.clock.get();
                    let seed = st.poke_seed.get();
                    let is_tapped = wild_tap.get();
                    let (dex, name, type_lbl, type_hex, shiny, pic) = match style {
                        pack::PokeStyle::ActionPmd => {
                            let pw = st.active_pmd_who(Who::Pig);
                            let anim = if is_tapped { pack::PokeAnim::Hop } else { preview_anim.get() };
                            let (frames, fw, fh, dur_ms) = pack::poke_pmd_meta(pw, anim);
                            let (bw, bh) = pack::poke_pmd_box(fw, fh, 72);
                            let (_, tl, hx) = pack::poke_type(pw, l);
                            let v = view! {
                                <span class="poke-pmd" style=format!("width:{bw}px;height:{bh}px")>
                                    <img
                                        class=format!("poke-pmd-strip pf-{frames}")
                                        style=format!("animation-duration:{dur_ms}ms")
                                        src=pack::poke_pmd_url(pw, anim)
                                        alt=""
                                    />
                                </span>
                            }.into_any();
                            (pack::poke_dex(pw).to_string(), pack::poke_name(pw, l).to_string(), tl, hx, false, v)
                        }
                        _ => {
                            let id = st.active_poke_id(Who::Pig);
                            let sp = crate::pokedex::species(id);
                            let (_, tl, hx) = crate::pokedex::type_meta(sp.type_id, l);
                            let sh = crate::pokedex::encounter_is_wild_shiny(id, clk.today, clk.minute, seed);
                            let (src, _) = crate::pokedex::sprite_url(id, style, sh);
                            let v = view! {
                                <img
                                    class="poke-art shop-wild-img"
                                    src=src
                                    alt=""
                                    decoding="async"
                                    on:error=move |ev| crate::pokedex::handle_sprite_error(ev, id, Who::Pig, style, sh)
                                />
                            }.into_any();
                            (crate::pokedex::dex_code(id), crate::pokedex::display_name(id, l).to_string(), tl, hx, sh, v)
                        }
                    };
                    view! {
                        <div class="shop-wild-card" style=format!("--ptype:{type_hex}")>
                            <div class="shop-wild-pic" class:poke-tapped=is_tapped>{pic}</div>
                            <div class="shop-wild-meta">
                                <div class="poke-dlg-head">
                                    <span class="poke-dex-pill">{dex}</span>
                                    <b>{name}</b>
                                    <span class="poke-type-tag" style=format!("--ptype:{type_hex}")>{type_lbl}</span>
                                    {shiny.then(|| view! { <span class="shop-shiny-pill">"✨ SHINY"</span> })}
                                </div>
                                <small class="muted">{if style == pack::PokeStyle::ActionPmd {
                                    tr(l, "โหมด 5 ท่าสุ่มสลับจาก 10 ตัวในเครื่อง · สลับเป็น 3D Live หรือ Artwork เพื่อสุ่มครบทั้ง 1,025 ตัว", "5-Act mode shuffles all 10 animated buddies · Switch to 3D Live or Artwork for all 1,025 Pokémon")
                                } else {
                                    tr(l, "โปเกม่อนคู่หูบนหน้าหลักตอนนี้ (ทุกหน้าจะได้ตัวสุ่มไม่ซ้ำกัน!)", "Your current lead wild encounter (each screen meets a different Pokémon!)")
                                }}</small>
                                <button type="button" class="btn small primary shop-wild-roll"
                                    on:click=move |_| { st.reroll_wild_pokemon(); trigger_wild_hop(); }>
                                    "🎲 "
                                    {tr(l, "สุ่มตัวใหม่!", "Re-roll!")}
                                </button>
                            </div>
                        </div>
                    }
                }}
            </div>

            // เลือกสไตล์อนิเมชั่น (มีผลทั้งแอปทันที) + คู่หูประจำเครื่อง 10 ตัว (โหมด 5 ท่า & สำรองออฟไลน์)
            <div class="shop-roster-head">
                <b class="hand">{move || tr(st.lang.get(), "สไตล์ตัวละคร & 10 คู่หูในเครื่อง", "Sprite Style & 10 Local Buddies")}</b>
                <div class="seg shop-mode-seg">
                    <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::Live3D
                        on:click=move |_| st.set_poke_style(pack::PokeStyle::Live3D)>
                        "3D Live ✨"
                    </button>
                    <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::ActionPmd
                        on:click=move |_| st.set_poke_style(pack::PokeStyle::ActionPmd)>
                        {move || tr(st.lang.get(), "5 ท่า 🕹️", "5-Act 🕹️")}
                    </button>
                    <button type="button" class:on=move || st.poke_style.get() == pack::PokeStyle::Art
                        on:click=move |_| st.set_poke_style(pack::PokeStyle::Art)>
                        "Artwork"
                    </button>
                </div>
            </div>
            <Show when=move || st.poke_style.get() == pack::PokeStyle::ActionPmd>
                <div class="shop-anim-tabs" role="tablist">
                    {pack::PokeAnim::ALL.into_iter().map(|a| view! {
                        <button type="button" class="chip" class:on=move || preview_anim.get() == a
                            on:click=move |_| preview_anim.set(a)>
                            {move || a.label(st.lang.get())}
                        </button>
                    }).collect_view()}
                </div>
            </Show>
            <div class="shop-roster">
                {TEAM.into_iter().map(|w| {
                    let mon_tap = RwSignal::new(false);
                    let mon_gen = StoredValue::new(0u32);
                    let on_mon_tap = move |_| {
                        let n = mon_gen.get_value().wrapping_add(1);
                        mon_gen.set_value(n);
                        mon_tap.set(true);
                        set_timeout(move || { if mon_gen.try_get_value() == Some(n) { mon_tap.try_set(false); } }, std::time::Duration::from_millis(1200));
                    };
                    view! {
                        <button type="button" class="shop-mon" class:poke-tapped=move || mon_tap.get() on:click=on_mon_tap>
                            <div class="shop-mon-pic">
                                {move || match st.poke_style.get() {
                                    pack::PokeStyle::Live3D => {
                                        let shiny = mon_tap.get();
                                        view! { <img class="poke-art" src=pack::poke_3d_url(w, shiny) alt="" loading="lazy" decoding="async"/> }.into_any()
                                    }
                                    pack::PokeStyle::ActionPmd => {
                                        let a = if mon_tap.get() { pack::PokeAnim::Hop } else { preview_anim.get() };
                                        let (frames, fw, fh, dur_ms) = pack::poke_pmd_meta(w, a);
                                        let (bw, bh) = pack::poke_pmd_box(fw, fh, 60);
                                        let src = pack::poke_pmd_url(w, a);
                                        view! {
                                            <span class="poke-pmd" style=format!("width:{bw}px;height:{bh}px")>
                                                <img
                                                    class=format!("poke-pmd-strip pf-{frames}")
                                                    style=format!("animation-duration:{dur_ms}ms")
                                                    src=src
                                                    alt=""
                                                    loading="lazy"
                                                    decoding="async"
                                                />
                                            </span>
                                        }.into_any()
                                    }
                                    pack::PokeStyle::Art => {
                                        view! { <img class="poke-art" src=pack::poke_art_url(w) alt="" loading="lazy" decoding="async"/> }.into_any()
                                    }
                                }}
                            </div>
                            <small class="shop-dex">{pack::poke_dex(w)}</small>
                            <b>{move || pack::poke_name(w, st.lang.get())}</b>
                            <small class="muted">{move || pack::poke_role(w, st.lang.get())}</small>
                        </button>
                    }
                }).collect_view()}
            </div>

            // ไฮไลต์สิ่งที่จะเปลี่ยนในแอป
            <ul class="shop-perks">
                <li>{move || tr(st.lang.get(), "🖼️ พื้นหลังแอป 3 ฉากสีเทียน (วานิโนโกะ · คาบิกอน · โกดัก) สุ่มเปลี่ยนครบ 3 เวลาต่อวัน เช้า/บ่าย/ค่ำ", "🖼️ 3 hand-painted full-app wallpapers (Totodile · Snorlax · Psyduck) shuffled 3× daily")}</li>
                <li>{move || tr(st.lang.get(), "🌿 สุ่มเจอโปเกม่อนครบทั้ง 1,025 ตัว (#001–#1025) พร้อมลุ้น Shiny ✨ และกดสุ่มตัวใหม่ได้ทุกหน้า", "🌿 Wild encounters across all 1,025 Pokémon (#001–#1025) with Shiny ✨ chances & instant re-roll")}</li>
                <li>{move || tr(st.lang.get(), "🕹️ โหมด 5 ท่า (PMDCollab) แก้ให้ขยับลื่นบน iPhone Safari ครบทั้ง Idle · Hop · Charge · Sleep · Hurt", "🕹️ Safari-safe 5-Action PMD sprites (Idle · Hop · Charge · Sleep · Hurt) + offline 10-buddy fallback")}</li>
                <li>{move || tr(st.lang.get(), "📱 Rotom Phone / Pokédex OS ครบทุกหน้า: หลอด HP/EXP, กราฟ Pokédex, กล่องเข็มกลัดยิม และ 3 ฉากแชต", "📱 Full Rotom Phone / Pokédex OS: HP/EXP bars, stat charts, Gym Badge Case & 3 chat scenes")}</li>
            </ul>
            </Show>
        </div>
    }
}
