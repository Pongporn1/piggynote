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
    let preview_scene = RwSignal::new(0usize); // 0 = totodile, 1 = snorlax, 2 = psyduck
    let preview_anim = RwSignal::new(pack::PokeAnim::Idle);

    // ดึงสิทธิ์คลังธีมล่าสุดจากเซิร์ฟเวอร์ (กรณีเพิ่งปลดล็อกอีกเครื่อง)
    spawn_local(async move {
        let gen = api::session_gen();
        if let Ok(inv) = api::fetch_shop_inventory(st).await {
            if api::session_gen() != gen || st.session.get_untracked().is_none() {
                return;
            }
            let cur_prof = st.profile.get_untracked();
            st.sync_pack_from_profile(&cur_prof, &inv.unlocked);
            if !inv.active.is_empty() && st.owns_pack(ThemePack::from_id(&inv.active)) {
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
        // สลับหน้าตาให้เห็นทันที แล้วบันทึกขึ้นโปรไฟล์ (ซิงค์ข้ามเครื่อง)
        st.set_pack(target);
        switching.set(true);
        let target_id = (target != ThemePack::Classic).then(|| target.id().to_string());
        let gen = api::session_gen();
        spawn_local(async move {
            let l = st.lang.get_untracked();
            let res = api::save_profile_merged(st, |p| {
                p.discipline.active_theme = target_id.clone();
            })
            .await;
            switching.try_set(false);
            if api::session_gen() != gen || st.session.get_untracked().is_none() {
                return;
            }
            match res {
                Ok((_, saved)) => {
                    st.profile.set(Some(saved));
                    st.persist_cache();
                    let msg = match (target, l) {
                        (ThemePack::Pokemon, Lang::Th) => "สวมใส่ธีมโปเกม่อนแล้ว! ปิก้า⚡",
                        (ThemePack::Pokemon, Lang::En) => "Pokémon Storybook theme equipped! ⚡",
                        (ThemePack::Classic, Lang::Th) => "กลับมาใช้ธีมกระปุกจด คลาสสิกแล้ว 🐷",
                        (ThemePack::Classic, Lang::En) => "Switched back to Classic PiggyNote 🐷",
                    };
                    st.notify(msg);
                }
                Err(e) => {
                    // ออฟไลน์ยังสลับให้ลองดูได้ แต่ถ้าเซิร์ฟเวอร์ปฏิเสธสิทธิ์ให้ย้อนกลับ
                    if e != "offline" {
                        st.set_pack(prev);
                        st.notify(e);
                    } else {
                        st.notify(tr(l, "เปลี่ยนธีมในเครื่องแล้ว (จะซิงค์เมื่อมีเน็ต)", "Switched locally (will sync when online)"));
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

    let scenes = [
        (
            "totodile",
            pack::SCENE_TOTODILE,
            "🐊",
            "ลำธารวานิโนโกะ",
            "Totodile River",
            "ขึ้นอัตโนมัติในวันสบายใจ / วันเงินเข้า",
            "Shown on sunny & payday states",
        ),
        (
            "snorlax",
            pack::SCENE_SNORLAX,
            "🌿",
            "ทุ่งหิ่งห้อยคาบิกอน",
            "Snorlax Meadow",
            "ขึ้นอัตโนมัติช่วงเย็น-กลางคืน / วันปกติ",
            "Shown on calm twilight & night states",
        ),
        (
            "psyduck",
            pack::SCENE_PSYDUCK,
            "🌠",
            "คืนดาวตกโกดัก",
            "Psyduck Starfall",
            "ขึ้นอัตโนมัติเมื่อเงินตึง / ฝนตก",
            "Shown when budget is tight or stormy",
        ),
    ];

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
                                            pack::PokeStyle::Art => view! { <img class="poke-art" src=pack::poke_art_url(Who::Pig) alt="" width="40" height="40"/> }.into_any(),
                                            pack::PokeStyle::Live3D | pack::PokeStyle::ActionPmd => view! { <img class="poke-art" src=pack::poke_3d_url(Who::Pig, false) alt="" width="40" height="40"/> }.into_any(),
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
                            </div>
                        }
                    }}
                </Show>
            </div>
        </div>

        // ── 2) ร้านค้าธีม (Featured Pack) ──
        <div class="card shop-card pop" style="--i:1">
            <div class="shop-banner-head">
                <span class="shop-ball" inner_html=pack::pokeball_svg(36)></span>
                <div class="shop-banner-title">
                    <div class="shop-banner-top">
                        <h3 class="hand">"Pokémon Pokédex Edition"</h3>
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
                    </div>
                    <small class="muted">{move || tr(st.lang.get(), "ชุดเปลี่ยนโฉมทั้งแอปเป็น Rotom Phone / Pokédex OS", "Full-app Rotom Phone / Pokédex OS collab overhaul")}</small>
                </div>
            </div>

            // พรีวิวฉากหลังสีเทียนทั้ง 3 ฉาก
            <div class="shop-showcase">
                {move || {
                    let idx = preview_scene.get().min(scenes.len() - 1);
                    let l = st.lang.get();
                    let (scene_key, src, emoji, th, en, d_th, d_en) = scenes[idx];
                    view! {
                        <div class=format!("shop-stage scene-{scene_key}")>
                            <img class="shop-stage-img" src=src alt="" decoding="async"/>
                            <div class="shop-stage-scrim"></div>
                            <div class="shop-stage-cap">
                                <b>{format!("{emoji} {}", tr(l, th, en))}</b>
                                <small>{tr(l, d_th, d_en)}</small>
                            </div>
                        </div>
                    }
                }}
                <div class="shop-scene-tabs" role="tablist">
                    {scenes.into_iter().enumerate().map(|(i, (_, _, emoji, th, en, ..))| view! {
                        <button type="button" class="chip" class:on=move || preview_scene.get() == i
                            on:click=move |_| preview_scene.set(i)>
                            {move || format!("{emoji} {}", tr(st.lang.get(), th, en))}
                        </button>
                    }).collect_view()}
                </div>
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
                                    tr(st.lang.get(), "⚡ กำลังใช้ธีม Pokémon Pokédex Edition อยู่ — สลับกลับธีมดั้งเดิมได้ตลอดจากคลังธีมด้านบน", "⚡ Pokémon Pokédex Edition is active — switch back to Classic anytime above.")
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

            // รายชื่อคู่หูโปเกม่อนทั้ง 10 ตัว (สลับสไตล์ 3D Live / 5-Action PMD / Artwork มีผลทั้งแอปทันที)
            <div class="shop-roster-head">
                <b class="hand">{move || tr(st.lang.get(), "ทีมคู่หู 10 โปเกม่อน", "10 Pokémon Companions")}</b>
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
                                        let src = pack::poke_pmd_url(w, a);
                                        view! {
                                            <span class="poke-pmd" style=format!("--pf:{frames};--pw:{fw};--ph:{fh};--pd:{dur_ms}ms")>
                                                <img class="poke-pmd-strip" src=src alt="" loading="lazy" decoding="async"/>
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
                <li>{move || tr(st.lang.get(), "✨ โมเดล 3D ขยับได้ทั้ง 10 ตัว (Showdown) + แปลงร่าง Shiny อัตโนมัติเมื่อเงินเข้า/สตรีคแรง", "✨ Smooth 3D animated sprites for all 10 companions + auto-Shiny on Payday/Streak")}</li>
                <li>{move || tr(st.lang.get(), "🕹️ โหมด 5 ท่า (PMDCollab): Idle · Hop · Charge · Sleep · Hurt เปลี่ยนตามสภาพเงินและอารมณ์แชต", "🕹️ 5-Action PMD sprites (Idle · Hop · Charge · Sleep · Hurt) driven by cash & chat mood")}</li>
                <li>{move || tr(st.lang.get(), "👆 แตะตัวละครหน้าหลัก/หน้าย่อย/ร้านค้า เพื่อให้กระโดดตอบโต้พร้อมประกายสีธาตุ", "👆 Tap buddies on Home, subpages & Shop for hop reactions and type bursts")}</li>
                <li>{move || tr(st.lang.get(), "📱 Rotom Phone / Pokédex OS ครบทุกหน้า: หลอด HP/EXP, กราฟ Pokédex, กล่องเข็มกลัดยิม และ 3 ฉากแชต", "📱 Full Rotom Phone / Pokédex OS: HP/EXP bars, stat charts, Gym Badge Case & 3 chat scenes")}</li>
            </ul>
        </div>
    }
}
