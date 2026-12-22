//! โครงหลักของแอป: ตัดสินใจว่าจะแสดงหน้าไหน (ล็อกอิน / โหลด / แอปหลัก) + เมนูล่าง + ป๊อปอัป

use crate::api;
use crate::i18n::{tr, Lang};
use crate::icons;
use crate::pages::{
    self, add::AddPage, discipline::DisciplinePage, history::HistoryPage, home::HomePage, loans::LoansPage,
    recurring::RecurringPage, savings::SavingsPage, scan::ScanPage, settings::SettingsPage, shop::ShopPage,
    stats::StatsPage, wishlist::WishlistPage,
};
use crate::state::{use_app, AppState, Modal, Phase, Tab};
use leptos::prelude::*;
use leptos::task::spawn_local;
use piggy_core::{category, Kind};
use wasm_bindgen::prelude::*;

#[component]
pub fn App() -> impl IntoView {
    let st = AppState::new();
    provide_context(st);
    if let Ok(timer) = set_interval_with_handle(move || st.clock.set(crate::i18n::clock()), std::time::Duration::from_secs(60)) {
        on_cleanup(move || timer.clear());
    }
    st.set_lang(st.lang.get_untracked());
    // คำพูดประจำวันของทีม: แต่งใหม่เมื่อสภาพเปลี่ยน (เช่น เพิ่งจดรายการแรกของวัน)
    crate::lines::watch(st);

    // ขั้นตอนเปิดแอป (ทำครั้งเดียว)
    spawn_local(async move {
        let cfg = match api::load_config().await {
            Ok(c) => c,
            Err(e) => {
                st.phase.set(Phase::Error(e));
                return;
            }
        };
        st.config.set(Some(cfg.clone()));

        // เพิ่งกลับมาจากหน้า Google (PKCE)? หรือเคยล็อกอินไว้แล้ว?
        let session = match api::take_session_from_url(&cfg).await {
            Some(s) => {
                // ถ้าเปลี่ยนบัญชีหรือไม่มี session เดิม → ล้างแคชส่วนตัวในเครื่องก่อนเสมอ (กันข้อมูลข้ามบัญชี)
                let prev_sub = api::load_session().and_then(|old| piggy_core::jwt::claims(&old.access_token)).map(|c| c.sub);
                let new_sub = piggy_core::jwt::claims(&s.access_token).map(|c| c.sub);
                if prev_sub != new_sub {
                    api::clear_local();
                    st.feed.set(Vec::new());
                    st.weeks.set(Vec::new());
                    st.avatar.set(None);
                    st.set_pack(crate::pack::ThemePack::Classic);
                }
                api::save_session(&s);
                Some(s)
            }
            None => api::load_session(),
        };
        let Some(session) = session else {
            st.set_pack(crate::pack::ThemePack::Classic);
            st.phase.set(Phase::LoggedOut);
            return;
        };
        st.session.set(Some(session));

        // แสดงข้อมูลเก่าในเครื่องก่อน (เปิดแอปแล้วเห็นทันที) แล้วค่อยดึงของใหม่
        if let Some(c) = api::load_cache() {
            st.sync_pack_from_profile(&c.profile, &[]);
            st.profile.set(c.profile);
            st.txs.set(c.txs);
            st.recurring.set(c.recurring);
            st.loans.set(c.loans);
            st.phase.set(Phase::Ready);
        } else {
            st.phase.set(Phase::Loading);
        }
        // ลิงก์ด่วน เช่น /?add=food&amt=50 หรือ /?ask=... (จากปุ่ม "คุยต่อ" บนแจ้งเตือน)
        let quick = quick_link();
        match quick {
            Some(QuickLink::Open(p)) => {
                st.prefill.set(p);
                st.tab.set(Tab::Add);
            }
            Some(QuickLink::Tab(t)) => {
                st.tab.set(t);
            }
            Some(QuickLink::Ask(prompt)) => {
                st.ask_prefill.set(Some(prompt));
            }
            None => {}
        }
        api::reload(st).await;
    });

    // เน็ตกลับมา / กลับเข้ามาที่แอปอีกครั้ง → ส่งรายการที่ค้าง + ดึงข้อมูลล่าสุด
    // (แอปที่เปิดค้างไว้ข้ามคืน จะได้นับ "วันนี้" ใหม่ด้วย)
    listen_window("online", move || {
        if st.phase.get_untracked() == Phase::Ready {
            spawn_local(api::reload(st));
        }
    });
    let last_vis_reload = StoredValue::new(0.0f64);
    listen_document("visibilitychange", move || {
        let prev_day = st.clock.get_untracked().today;
        let now_clock = crate::i18n::clock();
        st.clock.set(now_clock);
        let visible = web_sys::window().and_then(|w| w.document()).is_some_and(|d| !d.hidden());
        if visible && st.phase.get_untracked() == Phase::Ready {
            let now_ms = js_sys::Date::now();
            let day_changed = now_clock.today != prev_day;
            let has_pending = st.pending.get_untracked() > 0;
            if day_changed || has_pending || now_ms - last_vis_reload.get_value() >= 30_000.0 {
                last_vis_reload.set_value(now_ms);
                spawn_local(api::reload(st));
            }
        }
    });

    // Memo: แจ้งเปลี่ยนเฉพาะตอนค่าเปลี่ยนจริง — ตั้ง Ready ซ้ำหลังโหลดเสร็จจะไม่ทำให้หน้าหลักถูกสร้างใหม่
    // (ไม่งั้นแอนิเมชันทักทายจะถูกตัดกลางคัน)
    let phase = Memo::new(move |_| st.phase.get());

    view! {
        <PokeAppBg/>
        <div class="app">
            {move || match phase.get() {
                Phase::Booting | Phase::Loading => view! { <Loading/> }.into_any(),
                Phase::LoggedOut => view! { <Login/> }.into_any(),
                Phase::Error(e) => view! { <ErrorView msg=e/> }.into_any(),
                Phase::Ready => view! { <Main/> }.into_any(),
            }}
            <ModalHost/>
            <Toast/>
        </div>
    }
}

/// พื้นหลังแอป 3 ฉาก 3D Parallax เคลื่อนไหวสำหรับธีม Pokémon — สุ่มเปลี่ยน 3 ช่วงเวลาต่อวัน (เช้า / บ่าย / ค่ำ)
/// ใช้ layer fixed แยกจาก body เพื่อให้ทำงานลื่นบน iPhone Safari (ไม่ใช้ background-attachment: fixed)
#[component]
fn PokeAppBg() -> impl IntoView {
    let st = use_app();
    let wp = Memo::new(move |_| {
        let c = st.clock.get();
        crate::pack::poke_wallpaper_for(c.today, c.minute)
    });
    let scene_key = Signal::derive(move || wp.get().2);
    view! {
        <Show when=move || st.pack.get().is_pokemon()>
            <div class=move || {
                let (_, slot, key, _) = wp.get();
                format!("poke-app-bg scene-{key} slot-{slot}")
            } aria-hidden="true">
                <crate::pack::PokeSceneVideo class="poke-app-bg-img" scene_key=scene_key/>
                <div class="poke-app-bg-scrim"></div>
            </div>
        </Show>
    }
}

#[component]
fn Loading() -> impl IntoView {
    let st = use_app();
    view! {
        <div class="center-screen">
            {move || if st.pack.get().is_pokemon() {
                let style = st.poke_style.get();
                let visual = match style {
                    crate::pack::PokeStyle::ActionPmd => {
                        let pw = st.active_pmd_who(crate::cast::Who::Pig);
                        let (frames, fw, fh, dur_ms) = crate::pack::poke_pmd_meta(pw, crate::pack::PokeAnim::Hop);
                        let (bw, bh) = crate::pack::poke_pmd_box(fw, fh, 76);
                        let src = crate::pack::poke_pmd_url(pw, crate::pack::PokeAnim::Hop);
                        view! {
                            <span class="poke-pmd poke-loader-pmd" style=format!("width:{bw}px;height:{bh}px")>
                                <img
                                    class=format!("poke-pmd-strip pf-{frames}")
                                    style=format!("animation-duration:{dur_ms}ms")
                                    src=src
                                    alt=""
                                />
                            </span>
                        }
                        .into_any()
                    }
                    _ => {
                        let id = st.active_poke_id(crate::cast::Who::Pig);
                        let (src, _) = crate::pokedex::sprite_url(id, style, false);
                        view! {
                            <img
                                class="poke-loader-img"
                                src=src
                                alt=""
                                width="76"
                                height="76"
                                on:error=move |ev| crate::pokedex::handle_sprite_error(ev, id, crate::cast::Who::Pig, style, false)
                            />
                        }
                        .into_any()
                    }
                };
                view! {
                    <span class="poke-loader">
                        <span class="poke-loader-ball" aria-hidden="true"></span>
                        {visual}
                    </span>
                    <p class="hand">{move || tr(st.lang.get(), "กำลังเปิด PokéWallet...", "Opening your PokéWallet...")}</p>
                }
                .into_any()
            } else {
                view! {
                    <span class="wiggle" inner_html=icons::svg("piggy", 96, "#ffc2d1")></span>
                    <p class="hand">{move || tr(st.lang.get(), "กำลังเปิดกระปุก...", "Opening your piggy bank...")}</p>
                }
                .into_any()
            }}
        </div>
    }
}

#[component]
fn ErrorView(msg: String) -> impl IntoView {
    let st = use_app();
    view! {
        <div class="center-screen">
            <span inner_html=icons::svg("warn", 72, "#ffe59a")></span>
            <p class="hand">{move || tr(st.lang.get(), "เชื่อมต่อไม่ได้", "Can't connect")}</p>
            <p class="muted small">{msg}</p>
            <button class="btn primary" on:click=|_| {
                if let Some(w) = web_sys::window() { let _ = w.location().reload(); }
            }>{move || tr(st.lang.get(), "ลองใหม่", "Try again")}</button>
        </div>
    }
}

#[component]
fn Login() -> impl IntoView {
    let st = use_app();
    let go = move |_| {
        if let Some(cfg) = st.config.get_untracked() {
            if let Some(w) = web_sys::window() {
                let _ = w.location().set_href(&api::login_url(&cfg));
            }
        }
    };
    // ล็อกการเลื่อนทั้งหน้าระหว่างอยู่หน้าล็อกอิน (ใส่คลาสที่ <html>) แล้วปลดเมื่อออกจากหน้านี้
    let root = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element());
    if let Some(r) = &root {
        let _ = r.class_list().add_1("lock-scroll");
    }
    on_cleanup(move || {
        if let Some(r) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element()) {
            let _ = r.class_list().remove_1("lock-scroll");
        }
    });
    view! {
        <div class="center-screen login">
            <div class="login-top"><LangSwitch/></div>
            // หนังสั้น "หนึ่งวันของกระปุก" (ดู film.rs) — ยืดเต็มที่ว่างที่เหลือ แล้วย่อให้พอดีจอเสมอ
            <div class="stage"><crate::film::Film/></div>
            <div class="login-panel">
                <h1 class="title login-title">{move || tr(st.lang.get(), "กระปุกจด", "PiggyNote")}</h1>
                <p class="lead">{move || tr(st.lang.get(),
                    "จดรายรับรายจ่าย แล้วรู้เลยว่าเงินจะพอใช้ถึงวันไหน",
                    "Track what you spend and see how long your money will last")}</p>
                <button class="btn primary big login-go" on:click=go>
                    <span inner_html=icons::svg("key", 28, "#ffe59a")></span>
                    {move || tr(st.lang.get(), "เข้าสู่ระบบด้วย Google", "Sign in with Google")}
                </button>
                <a class="login-privacy small muted" href="/privacy.html">{move || tr(st.lang.get(), "ความเป็นส่วนตัว", "Privacy")}</a>
            </div>
        </div>
    }
}

#[component]
pub fn LangSwitch() -> impl IntoView {
    let st = use_app();
    view! {
        <div class="lang-switch">
            <button class:on=move || st.lang.get() == Lang::Th on:click=move |_| st.set_lang(Lang::Th)>"ไทย"</button>
            <button class:on=move || st.lang.get() == Lang::En on:click=move |_| st.set_lang(Lang::En)>"EN"</button>
        </div>
    }
}

/// แอปหลัก: หัว + เนื้อหาตามแท็บ + เมนูล่าง
#[component]
fn Main() -> impl IntoView {
    let st = use_app();
    // แท็บก่อนหน้า (ไว้รู้ว่าหน้าใหม่ควรเลื่อนเข้ามาจากทางไหน)
    let prev_tab = StoredValue::new(None::<Tab>);
    let enter_gen = StoredValue::new(0u32);
    let ask_open = RwSignal::new(false);
    provide_context(crate::cast::AskOpen(ask_open));
    provide_context(crate::pages::ask::Chat::new());
    // เปิดหน้าต่างแชตอัตโนมัติเมื่อกด "💬 คุยต่อ" จากการ์ด Living AI หรือลิงก์ /?ask=... บนแจ้งเตือน
    Effect::new(move |_| {
        if st.ask_prefill.with(|p| p.is_some()) {
            ask_open.set(true);
        }
    });
    // พลังชีวิตของทีม: ทุกตัวอยู่ได้ด้วยเงินในกระปุก (ดู vital.rs)
    provide_context(crate::vital::Current(Memo::new(move |_| crate::vital::Vital::pick(&pages::snapshot(st)))));
    // สกินของทีม: คิดจากสภาพเงินตอนนี้ แล้วทุกตัวละครหยิบไปใส่ (ดู skin.rs)
    provide_context(crate::skin::Current(Memo::new(move |_| {
        let snap = pages::snapshot(st);
        let income = st.txs.with(|t| crate::skin::income_today(t, snap.today));
        crate::skin::Skin::pick(&snap, income)
    })));
    // จดของประจำให้เอง: เช็กทุกนาทีตามนาฬิกาแอป (ถึงเวลาแล้วยังไม่ได้จด → จดให้)
    Effect::new(move |_| {
        st.clock.track();
        crate::smart::run_autos(st);
    });
    // สมองตรวจตัวเอง: จำคำทาย 7 วันข้างหน้าไว้วันละครั้ง แล้วอีก 7 วันค่อยเทียบกับที่ใช้จริง (ดู smart.rs)
    Effect::new(move |_| {
        if let Some(m) = st.mind.get() {
            if m.as_of == st.clock.get_untracked().today {
                crate::smart::remember_forecast(m.as_of, m.next7.iter().map(|x| x.1).sum());
            }
        }
    });
    view! {
        <header class="top">
            {move || if st.pack.get().is_pokemon() {
                view! {
                    <span class="mood-pig poke-head-mascot">
                        {crate::cast::sticker(crate::cast::Who::Pig, st.lang.get(), 22)}
                    </span>
                }
                .into_any()
            } else {
                view! {
                    <span class="mood-pig" inner_html=move || icons::svg(pages::snapshot(st).mood_icon(), 26, "#ffc2d1")></span>
                }
                .into_any()
            }}
            <div class="top-text">
                <span class="top-title-row">
                    <b class="hand">{move || tr(st.lang.get(), "กระปุกจด", "PiggyNote")}</b>
                    <Show when=move || st.pack.get().is_pokemon()>
                        <span class="poke-ed-pill">"POKÉDEX"</span>
                    </Show>
                </span>
                <small>{move || {
                    let l = st.lang.get();
                    let name = st.profile.with(|p| p.as_ref().and_then(|p| p.nickname.clone())).unwrap_or_default();
                    let hi = tr(l, "สวัสดี", "Hi");
                    if name.is_empty() { crate::i18n::date_long(l, crate::i18n::today()) } else { format!("{hi} {name}!") }
                }}</small>
            </div>
            <Show when=move || { st.offline.get() || st.pending.get() > 0 }>
                <span class="chip warn">{move || {
                    let l = st.lang.get();
                    match (st.pending.get(), l) {
                        (0, _) => tr(l, "ออฟไลน์", "Offline").to_string(),
                        (n, Lang::Th) => format!("รอส่ง {n}"),
                        (n, Lang::En) => format!("{n} to sync"),
                    }
                }}</span>
            </Show>
            // รูปโปรไฟล์ (ถ้าตั้งไว้) — แตะเพื่อไปหน้าตั้งค่า
            // หน้าหลักโชว์รูปในการ์ดเงินคงเหลือแล้ว เลยซ่อนบนแถบหัวเฉพาะหน้านั้น
            {move || st.avatar.get().filter(|_| st.tab.get() != Tab::Home).map(|src| view! {
                <button class="avatar" aria-label=move || tr(st.lang.get(), "โปรไฟล์", "Profile") on:click=move |_| st.tab.set(Tab::Settings)>
                    <img src=src alt=""/>
                </button>
            })}
            <button class="icon-btn eye-btn" aria-label=move || tr(st.lang.get(), "ซ่อน/แสดงยอดเงิน", "Hide/show amounts")
                on:click=move |_| st.toggle_hide()
                inner_html=move || icons::svg(if st.hide.get() { "eye-off" } else { "eye" }, 17, "#fff")></button>
        </header>
        // ใส่ class ตามแท็บ เพื่อให้ CSS เล่นแอนิเมชันเลื่อนเข้าทุกครั้งที่เปลี่ยนหน้า
        <main class="view">
            {move || {
                let tab = st.tab.get();
                // เปลี่ยนหน้า → เลื่อนขึ้นบนสุด + เล่นแอนิเมชันเลื่อนเข้าตามทิศของปุ่ม
                // (กดซ่อนเงิน = หน้าเดิม ไม่ต้องเล่น)
                let enter = match prev_tab.get_value() {
                    Some(p) if p != tab => {
                        if let Some(w) = web_sys::window() {
                            w.scroll_to_with_x_and_y(0.0, 0.0);
                        }
                        // ใส่เลขรอบ (g1, g2, …) ใน class ด้วย เพราะ:
                        // 1) ข้อความ class จะไม่ซ้ำกับรอบก่อน → Leptos อัปเดต class ให้ทุกครั้ง
                        // 2) ตัวจับเวลาของรอบเก่าจะไม่ไปลบ class ของรอบใหม่ (กดเปลี่ยนหน้าเร็วๆ)
                        let n = enter_gen.get_value().wrapping_add(1);
                        enter_gen.set_value(n);
                        // เอา class "entering" ออกเมื่อเล่นจบ: ถ้าข้อมูลรีเฟรชทีหลัง การ์ดจะไม่เด้งซ้ำ
                        set_timeout(
                            move || {
                                let el = web_sys::window().and_then(|w| w.document()).and_then(|d| d.query_selector(&format!(".page-enter.g{n}")).ok().flatten());
                                if let Some(el) = el {
                                    let _ = el.class_list().remove_1("entering");
                                }
                            },
                            std::time::Duration::from_millis(900),
                        );
                        format!("page-enter entering {} g{n}", crate::fx::page_direction(p, tab))
                    }
                    _ => "page-enter".to_string(),
                };
                prev_tab.set_value(Some(tab));
                let page = match tab {
                    Tab::Home => view! { <HomePage/> }.into_any(),
                    Tab::Add => view! { <AddPage/> }.into_any(),
                    Tab::Stats => view! { <StatsPage/> }.into_any(),
                    Tab::History => view! { <HistoryPage/> }.into_any(),
                    Tab::Settings => view! { <SettingsPage/> }.into_any(),
                    Tab::Recurring => view! { <RecurringPage/> }.into_any(),
                    Tab::Loans => view! { <LoansPage/> }.into_any(),
                    Tab::Scan => view! { <ScanPage/> }.into_any(),
                    Tab::Discipline => view! { <DisciplinePage/> }.into_any(),
                    Tab::Savings => view! { <SavingsPage/> }.into_any(),
                    Tab::Wishlist => view! { <WishlistPage/> }.into_any(),
                    Tab::Shop => view! { <ShopPage/> }.into_any(),
                };
                view! { <div class=enter data-tab=format!("{tab:?}").to_lowercase()>{page}</div> }
            }}
        </main>
        <Nav/>
        // แม่หมอเหมียวเกาะขอบจอ: แตะเพื่อถามกระปุกได้ทุกหน้า
        <crate::cast::AskBuddy/>
        <crate::intro::Intro/>
    }
}

#[component]
fn Nav() -> impl IntoView {
    let st = use_app();
    let item = move |tab: Tab, icon: &'static str, th: &'static str, en: &'static str| {
        let is_add = tab == Tab::Add;
        view! {
            <button class="nav-btn" class:active=move || st.tab.get() == tab class:plus=is_add
                on:click=move |_| st.tab.set(tab)>
                {move || if is_add && st.pack.get().is_pokemon() {
                    view! { <span class="pokeball-plus" inner_html=crate::pack::pokeball_svg(26)></span> }.into_any()
                } else {
                    view! { <span inner_html=icons::for_pack(st.pack.get(), icon, if is_add { 20 } else { 18 }, "#fff")></span> }.into_any()
                }}
                <small>{move || tr(st.lang.get(), th, en)}</small>
            </button>
        }
    };
    view! {
        <nav class="bottom-nav">
            // จุดไฮไลต์ที่ "ไถล" ไปหาปุ่มที่เลือก (ซ่อนเมื่ออยู่หน้าจดหรือหน้าย่อย)
            <span class="nav-ind"
                class:off=move || !matches!(crate::fx::nav_index(st.tab.get()), Some(i) if i != 2)
                style=move || format!("--i:{}", crate::fx::nav_index(st.tab.get()).unwrap_or(0))></span>
            {item(Tab::Home, "nav-home", "หน้าหลัก", "Home")}
            {item(Tab::Stats, "nav-stats", "สถิติ", "Stats")}
            {item(Tab::Add, "nav-add", "จด", "Add")}
            {item(Tab::History, "nav-list", "ประวัติ", "History")}
            {item(Tab::Settings, "nav-gear", "ตั้งค่า", "Settings")}
        </nav>
    }
}

#[component]
fn Toast() -> impl IntoView {
    let st = use_app();
    view! {
        <div class="toast" class:show=move || st.toast.with(|t| t.is_some())>
            {move || st.toast.get().unwrap_or_default()}
        </div>
    }
}

/// ป๊อปอัป: รายละเอียดรายการ / ยืนยันลบทั้งหมด
#[component]
fn ModalHost() -> impl IntoView {
    let st = use_app();
    let close = move |_| st.modal.set(None);
    view! {
        {move || st.modal.get().map(|m| {
            let l = st.lang.get();
            let body = match m {
                Modal::TxDetail(tx) => pages::tx_detail(st, l, tx).into_any(),
                Modal::Overspend(advice) => pages::overspend_modal(st, l, advice).into_any(),
                Modal::Payday(split) => pages::payday_modal(st, l, split).into_any(),
                Modal::GoalReached(reached) => pages::goal_reached_modal(st, l, reached).into_any(),
                Modal::ConfirmWipe => view! {
                    <span inner_html=icons::svg("warn", 64, "#ffe59a")></span>
                    <h3>{tr(l, "ลบข้อมูลทั้งหมด?", "Delete everything?")}</h3>
                    <p class="muted">{tr(l, "รายการและการตั้งค่าทั้งหมดจะหายถาวร กู้คืนไม่ได้",
                        "All entries and settings will be permanently deleted.")}</p>
                    <div class="row">
                        <button class="btn" on:click=close>{tr(l, "ยกเลิก", "Cancel")}</button>
                        <button class="btn danger" on:click=move |_| {
                            spawn_local(async move {
                                match api::wipe_all(st).await {
                                    Ok(_) => {
                                        let _ = crate::bridge::push_disable().await;
                                        api::clear_user_data_keep_session();
                                        st.avatar.set(None);
                                        st.weeks.set(Vec::new());
                                        st.feed.set(Vec::new());
                                        st.pending.set(0);
                                        st.profile.set(None);
                                        st.txs.set(Vec::new());
                                        st.recurring.set(Vec::new());
                                        st.loans.set(Vec::new());
                                        st.set_pack(crate::pack::ThemePack::Classic);
                                        st.modal.set(None);
                                        st.tab.set(Tab::Home);
                                        st.notify(tr(st.lang.get_untracked(), "ล้างข้อมูลแล้ว", "All data deleted"));
                                    }
                                    Err(e) => st.notify(e),
                                }
                            });
                        }>{tr(l, "ลบเลย", "Delete")}</button>
                    </div>
                }.into_any(),
            };
            view! {
                <div class="modal-back" on:click=close>
                    <div class="card modal" on:click=|e| e.stop_propagation()>
                        <button class="icon-btn close" on:click=close inner_html=icons::svg("close", 22, "#fff")></button>
                        {body}
                    </div>
                </div>
            }
        })}
    }
}

// ───────────────────────── ลิงก์ด่วน ─────────────────────────
//
// ใช้กับ "คำสั่งลัด" ของ iPhone หรือบุ๊กมาร์ก:
//   /?add=drink&amt=45&note=ชาไข่มุก → เปิดหน้าจดพร้อมเติมค่าให้ กดบันทึกทีเดียว (ไม่บันทึกอัตโนมัติจาก GET เพื่อกัน CSRF)
//   /?add=food                       → เปิดหน้าจด เลือกหมวดอาหารไว้ให้
//   /?tab=add | stats | history      → เปิดหน้านั้น
//   /?ask=สรุปวันนี้ให้หน่อย          → เปิดหน้าต่างแชตพร้อมเติมคำถาม (จากปุ่ม "💬 คุยต่อ" บนแจ้งเตือน)
//   &kind=income                     → เป็นรายรับ (ค่าปกติคือรายจ่าย)

enum QuickLink {
    Open(Option<crate::state::Prefill>),
    Tab(Tab),
    Ask(String),
}

fn quick_link() -> Option<QuickLink> {
    let win = web_sys::window()?;
    let search = win.location().search().ok()?;
    let q = search.strip_prefix('?').filter(|q| !q.is_empty())?;
    let mut get = std::collections::HashMap::new();
    for pair in q.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v = js_sys::decode_uri_component(&v.replace('+', " ")).ok().and_then(|v| v.as_string()).unwrap_or_default();
        get.insert(k.to_string(), v);
    }
    // ลบ ?... ออก จะได้ไม่เปิดซ้ำตอนกดรีเฟรช
    if let Ok(h) = win.history() {
        let _ = h.replace_state_with_url(&JsValue::NULL, "", Some("/"));
    }
    if let Some(prompt) = get
        .get("ask")
        .map(|s| s.chars().filter(|c| !c.is_control()).collect::<String>())
        .map(|s| s.trim().chars().take(200).collect::<String>())
        .filter(|s| !s.is_empty())
    {
        return Some(QuickLink::Ask(prompt));
    }
    let kind = if get.get("kind").map(String::as_str) == Some("income") { Kind::Income } else { Kind::Expense };
    if let Some(cat) = get.get("add") {
        let category = category::find(kind, cat).map(|c| c.id).unwrap_or(category::list(kind)[0].id).to_string();
        let amount = get.get("amt").and_then(|a| a.replace(',', "").parse::<f64>().ok()).filter(|a| a.is_finite() && *a > 0.0 && *a <= 10_000_000.0);
        let note = get.get("note").map(|n| n.trim().chars().take(80).collect::<String>()).filter(|n| !n.is_empty());
        return Some(QuickLink::Open(Some(crate::state::Prefill { kind, category, amount, note, date: None })));
    }
    match get.get("tab").map(String::as_str) {
        Some("home") => Some(QuickLink::Tab(Tab::Home)),
        Some("add") => Some(QuickLink::Open(None)),
        Some("stats") => Some(QuickLink::Tab(Tab::Stats)),
        Some("history") => Some(QuickLink::Tab(Tab::History)),
        Some("recurring") => Some(QuickLink::Tab(Tab::Recurring)),
        Some("loans") => Some(QuickLink::Tab(Tab::Loans)),
        Some("discipline") => Some(QuickLink::Tab(Tab::Discipline)),
        Some("wishlist") => Some(QuickLink::Tab(Tab::Wishlist)),
        Some("scan") => Some(QuickLink::Tab(Tab::Scan)),
        Some("shop") => Some(QuickLink::Tab(Tab::Shop)),
        _ => None,
    }
}

/// ฟังเหตุการณ์ของหน้าต่าง/เอกสาร ตลอดอายุแอป (แอปมีหน้าเดียว ไม่ต้องถอดออก)
fn listen_window(name: &str, f: impl Fn() + 'static) {
    if let Some(w) = web_sys::window() {
        let cb = Closure::<dyn Fn()>::new(f);
        let _ = w.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
fn listen_document(name: &str, f: impl Fn() + 'static) {
    if let Some(d) = web_sys::window().and_then(|w| w.document()) {
        let cb = Closure::<dyn Fn()>::new(f);
        let _ = d.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
        cb.forget();
    }
}
