//! สถานะกลางของแอป — ทุกหน้าดึงไปใช้ด้วย `use_context::<AppState>()`
//!
//! RwSignal = กล่องเก็บค่าที่ "อ่าน/เขียนได้ และหน้าจอที่อ่านค่าอยู่จะอัปเดตเองเมื่อค่าเปลี่ยน"
//! (คล้าย useState ของ React แต่ละเอียดกว่า: อัปเดตเฉพาะจุดที่ใช้ค่านั้น)

use crate::api::{Config, Session};
use crate::i18n::Lang;
use gloo_storage::{LocalStorage, Storage};
use leptos::prelude::*;
use piggy_core::brain::{self, Mind};
use piggy_core::coach::Plan as Advice;
use piggy_core::{discipline, Loan, Profile, Recurring, Tx};

#[derive(Debug, Clone, PartialEq)]
pub enum Phase {
    /// กำลังเปิดแอป
    Booting,
    LoggedOut,
    /// ล็อกอินแล้ว กำลังโหลดข้อมูลครั้งแรก
    Loading,
    Ready,
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Home,
    Add,
    Stats,
    History,
    Settings,
    // หน้าย่อย (เปิดจากปุ่มลัดในหน้าหลัก)
    Recurring,
    Loans,
    Scan,
    Discipline,
    Savings,
    Wishlist,
    Shop,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Modal {
    TxDetail(Tx),
    ConfirmWipe,
    /// เด้งเตือนเมื่อใช้เกินงบ พร้อมคำแนะนำ
    Overspend(Option<Advice>),
    /// วันเงินเข้า: เสนอแบ่งเงิน (หยอดเป้า + งบต่อวันถึงรอบหน้า)
    Payday(piggy_core::payday::Split),
    /// วันเป้าหมายครบวันนี้ (หรือเลยมาแล้ว) — ชวนตั้งวันเป้าหมายใหม่
    GoalReached(chrono::NaiveDate),
}

/// `Copy` ได้เพราะข้างในเป็น signal (ตัวชี้ไปยังค่า) — ส่งต่อให้ closure ได้สบาย
#[derive(Clone, Copy)]
pub struct AppState {
    pub lang: RwSignal<Lang>,
    pub phase: RwSignal<Phase>,
    pub config: RwSignal<Option<Config>>,
    pub session: RwSignal<Option<Session>>,
    pub profile: RwSignal<Option<Profile>>,
    pub preferences_saving: RwSignal<bool>,
    pub txs: RwSignal<Vec<Tx>>,
    pub recurring: RwSignal<Vec<Recurring>>,
    pub loans: RwSignal<Vec<Loan>>,
    pub tab: RwSignal<Tab>,
    pub toast: RwSignal<Option<String>>,
    pub modal: RwSignal<Option<Modal>>,
    pub offline: RwSignal<bool>,
    /// ซ่อนตัวเลขเงิน (จำไว้ในเครื่องนี้)
    pub hide: RwSignal<bool>,
    pub theme: RwSignal<Theme>,
    /// แพ็กธีม UI/UX ที่กำลังสวมใส่อยู่ (Classic ดีฟอลต์ หรือ Pokémon ที่ปลดล็อกด้วยโค้ด)
    pub pack: RwSignal<crate::pack::ThemePack>,
    /// สไตล์ตัวละครโปเกม่อนทั้งแอป (Live3D / ActionPmd / Art)
    pub poke_style: RwSignal<crate::pack::PokeStyle>,
    /// รายการธีมพรีเมียมที่บัญชีนี้ปลดล็อกแล้ว (ซิงค์จากเซิร์ฟเวอร์ — Classic มีในคลังเสมอ)
    pub owned_themes: RwSignal<Vec<String>>,
    /// ท้องฟ้าหลังการ์ดเงินคงเหลือ เปิดอยู่ไหม (จำไว้ในเครื่องนี้ ค่าเริ่มต้น = เปิด)
    pub sky: RwSignal<bool>,
    /// ชุดตัวอักษร (key ใน fonts::SETS)
    pub font: RwSignal<&'static str>,
    /// ตัวอักษรภาษาอังกฤษ (key ใน fonts::EN_SETS, "auto" = ตามชุดภาษาไทย)
    pub font_en: RwSignal<&'static str>,
    /// สมองหมู: สิ่งที่เรียนรู้จากรายการทั้งหมด — Memo = คิดใหม่เองเฉพาะตอนข้อมูลเปลี่ยน แล้วจำผลไว้
    /// (None = ข้อมูลยังไม่ถึง 3 วัน)
    pub mind: Memo<Option<Mind>>,
    pub today: Memo<chrono::NaiveDate>,
    pub clock: RwSignal<brain::Clock>,
    /// สรุปรายสัปดาห์ที่เซิร์ฟเวอร์เก็บไว้ (ใหม่สุดก่อน)
    pub weeks: RwSignal<Vec<crate::api::BrainWeek>>,
    /// รูปโปรไฟล์ (data URL) — None = ยังไม่ได้ตั้ง
    pub avatar: RwSignal<Option<String>>,
    /// จำนวนรายการที่จดตอนไม่มีเน็ต รอส่งอยู่
    pub pending: RwSignal<usize>,
    /// ค่าที่เติมไว้ให้หน้าจด (จากลิงก์ด่วน/แจ้งเตือน)
    pub prefill: RwSignal<Option<Prefill>>,
    /// เดือนที่หน้าสถิติจะเปิดสรุปให้ (ปี, เดือน)
    pub stats_month: RwSignal<Option<(i32, u32)>>,
}

/// ค่าเริ่มต้นของหน้าจด เช่น เปิดจากลิงก์ /?add=drink&amt=45
#[derive(Debug, Clone, PartialEq)]
pub struct Prefill {
    pub kind: piggy_core::Kind,
    pub category: String,
    pub amount: Option<f64>,
    pub note: Option<String>,
    /// วันที่ของรายการ (None = วันนี้) — เช่นกด "ลืมจด" ของเมื่อวาน
    pub date: Option<chrono::NaiveDate>,
}

const LANG_KEY: &str = "piggynote.lang";
const HIDE_KEY: &str = "piggynote.hide";
const THEME_KEY: &str = "piggynote.theme";
const SKY_KEY: &str = "piggynote.sky";

/// ธีมสี: ตามระบบ / สว่าง / มืด
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Auto,
    Light,
    Dark,
}

impl AppState {
    pub fn new() -> Self {
        let lang = LocalStorage::get::<String>(LANG_KEY).map(|s| Lang::from_code(&s)).unwrap_or(Lang::Th);
        let hide = LocalStorage::get::<bool>(HIDE_KEY).unwrap_or(false);
        crate::i18n::set_hidden(hide);
        let profile = RwSignal::new(None::<Profile>);
        let txs = RwSignal::new(Vec::<Tx>::new());
        let recurring = RwSignal::new(Vec::<Recurring>::new());
        let loans = RwSignal::new(Vec::<Loan>::new());
        let clock = RwSignal::new(crate::i18n::clock());
        let today = Memo::new(move |_| clock.get().today);
        #[derive(Clone, Copy, PartialEq, Eq)]
        struct ClockBucket {
            today: chrono::NaiveDate,
            half_hour: u32,
            tz_offset_min: i32,
        }
        let mind_clock = Memo::new(move |_| {
            let c = clock.get();
            ClockBucket { today: c.today, half_hour: c.minute / 30, tz_offset_min: c.tz_offset_min }
        });
        // สมองคิดใหม่เมื่อ รายการ / โปรไฟล์ / รายการประจำ / หนี้ เปลี่ยน (ปัดเวลาทุก 30 นาทีกันวาดใหม่ทุกนาที)
        let mind = Memo::new(move |_| {
            let p = profile.get().unwrap_or_default();
            let (recs, loans) = (recurring.get(), loans.get());
            let bucket = mind_clock.get();
            let now = brain::Clock {
                today: bucket.today,
                minute: bucket.half_hour * 30,
                tz_offset_min: bucket.tz_offset_min,
            };
            txs.with(|t| {
                let balance = piggy_core::cash::balance_as_of(&p, t, &loans, discipline::savings_total(&p.discipline), now.today);
                let horizon_end = now.today + chrono::Duration::days(365);
                let planned = piggy_core::utilities::effective_planned(t, &recs, &p.discipline, now.today, horizon_end);
                let reserved = piggy_core::utilities::reserved_kinds(t, &recs, &p.discipline, now.today);
                let forecast_txs = piggy_core::utilities::txs_for_forecast(t, &reserved, now.today);
                brain::think(brain::World {
                    txs: &forecast_txs,
                    clock: now,
                    balance,
                    recs: &recs,
                    loans: &loans,
                    planned: &planned,
                    about: &p.discipline.about,
                    no_spend: &p.discipline.no_spend,
                    horizon_days: 365,
                })
            })
        });
        Self {
            lang: RwSignal::new(lang),
            phase: RwSignal::new(Phase::Booting),
            config: RwSignal::new(None),
            session: RwSignal::new(None),
            profile,
            preferences_saving: RwSignal::new(false),
            txs,
            recurring,
            loans,
            mind,
            today,
            clock,
            weeks: RwSignal::new(crate::api::load_weeks()),
            avatar: RwSignal::new(crate::api::load_avatar()),
            tab: RwSignal::new(Tab::Home),
            toast: RwSignal::new(None),
            modal: RwSignal::new(None),
            offline: RwSignal::new(false),
            hide: RwSignal::new(hide),
            pending: RwSignal::new(crate::api::load_queue().len()),
            prefill: RwSignal::new(None),
            stats_month: RwSignal::new(None),
            theme: RwSignal::new(match LocalStorage::get::<String>(THEME_KEY).as_deref() {
                Ok("dark") => Theme::Dark,
                Ok("light") => Theme::Light,
                _ => Theme::Auto,
            }),
            pack: RwSignal::new(crate::pack::ThemePack::load_local()),
            poke_style: RwSignal::new(crate::pack::PokeStyle::load_local()),
            owned_themes: RwSignal::new(Vec::new()),
            sky: RwSignal::new(LocalStorage::get::<bool>(SKY_KEY).unwrap_or(true)),
            font: RwSignal::new(crate::fonts::saved()),
            font_en: RwSignal::new(crate::fonts::saved_en()),
        }
    }

    /// เปลี่ยนแพ็กธีม UI/UX ที่กำลังใช้อยู่ (อัปเดต data-pack บน <html> + จำไว้ในเครื่องสำหรับหน้าโหลด)
    pub fn set_pack(&self, pack: crate::pack::ThemePack) {
        pack.apply_dom();
        self.pack.set(pack);
    }

    /// เปลี่ยนสไตล์อนิเมชั่นตัวละครโปเกม่อนทั้งแอป (3D Live / 5-Action PMD / Artwork) และจำไว้ในเครื่อง
    pub fn set_poke_style(&self, style: crate::pack::PokeStyle) {
        style.save_local();
        self.poke_style.set(style);
    }

    /// ตรวจว่าบัญชีนี้มีแพ็กธีมนี้ในคลังไหม (Classic มีให้เสมอ และธีมที่เปิดฟรีใช้ได้ทุกคน)
    pub fn owns_pack(&self, pack: crate::pack::ThemePack) -> bool {
        let id = pack.id();
        if piggy_core::discipline::is_free_theme(id) {
            return true;
        }
        self.owned_themes.with(|v| v.iter().any(|t| t == id))
            || self
                .profile
                .with(|p| p.as_ref().is_some_and(|p| p.discipline.owns_theme(id)))
    }

    /// ซิงค์สิทธิ์และธีมที่กำลังใส่จากโปรไฟล์ + รายการธีมที่เซิร์ฟเวอร์ยืนยัน
    pub fn sync_pack_from_profile(&self, profile: &Option<Profile>, server_owned: &[String]) {
        let mut owned: Vec<String> = server_owned
            .iter()
            .filter(|t| *t != piggy_core::discipline::THEME_CLASSIC && piggy_core::discipline::valid_theme_pack(t))
            .cloned()
            .collect();
        if let Some(p) = profile {
            for t in &p.discipline.unlocked_themes {
                if t != piggy_core::discipline::THEME_CLASSIC
                    && piggy_core::discipline::valid_theme_pack(t)
                    && !owned.iter().any(|x| x == t)
                {
                    owned.push(t.clone());
                }
            }
        }
        owned.sort();
        owned.dedup();
        self.owned_themes.set(owned.clone());
        let active_id = profile
            .as_ref()
            .and_then(|p| p.discipline.active_theme.as_deref())
            .filter(|t| piggy_core::discipline::is_free_theme(t) || owned.iter().any(|x| x == t))
            .unwrap_or(piggy_core::discipline::THEME_CLASSIC);
        self.set_pack(crate::pack::ThemePack::from_id(active_id));
    }

    /// เปิด/ปิดท้องฟ้าหลังการ์ดเงินคงเหลือ (จำไว้ในเครื่องนี้)
    /// เปลี่ยนชุดตัวอักษรทั้งแอป (โหลดฟอนต์ที่เลือก + จำไว้ในเครื่อง)
    pub fn set_font(&self, key: &'static str) {
        crate::fonts::apply(key);
        self.font.set(crate::fonts::get(key).key);
    }

    /// เปลี่ยนตัวอักษรภาษาอังกฤษทั้งแอป (แยกจากชุดภาษาไทย)
    pub fn set_font_en(&self, key: &'static str) {
        crate::fonts::apply_en(key);
        self.font_en.set(crate::fonts::get_en(key).key);
    }

    pub fn set_sky(&self, on: bool) {
        let _ = LocalStorage::set(SKY_KEY, on);
        self.sky.set(on);
    }

    /// เปลี่ยนธีม: ใส่ data-theme ที่ <html> (CSS ใช้ตัวนี้เลือกสี) และจำไว้ในเครื่อง
    pub fn set_theme(&self, t: Theme) {
        let root = web_sys::window().and_then(|w| w.document()).and_then(|d| d.document_element());
        match t {
            Theme::Auto => {
                LocalStorage::delete(THEME_KEY);
                if let Some(r) = &root {
                    let _ = r.remove_attribute("data-theme");
                }
            }
            Theme::Light | Theme::Dark => {
                let v = if t == Theme::Dark { "dark" } else { "light" };
                let _ = LocalStorage::set(THEME_KEY, v);
                if let Some(r) = &root {
                    let _ = r.set_attribute("data-theme", v);
                }
            }
        }
        self.theme.set(t);
    }

    /// สลับซ่อน/แสดงตัวเลขเงิน
    pub fn toggle_hide(&self) {
        let v = !self.hide.get_untracked();
        let _ = LocalStorage::set(HIDE_KEY, v);
        crate::i18n::set_hidden(v); // ตั้งก่อน แล้วหน้าจอที่วาดใหม่จะใช้ค่านี้
        self.hide.set(v);
    }

    /// แก้ข้อมูลวินัย (สตรีค เป้าออม ฯลฯ) แล้วบันทึกขึ้นเซิร์ฟเวอร์แบบเรียงคิว (กัน race condition เมื่อกดติดกัน)
    /// เปลี่ยนในหน้าจอทันที ถ้าบันทึกไม่สำเร็จจะย้อนกลับเป็นค่าล่าสุดที่เซิร์ฟเวอร์ยืนยัน
    pub fn update_discipline(&self, f: impl FnOnce(&mut piggy_core::discipline::Discipline)) {
        let Some(before) = self.profile.get_untracked() else { return };
        let gen = crate::api::session_gen();
        DISCIPLINE_ROLLBACK.with(|rb| {
            let mut slot = rb.borrow_mut();
            if slot.as_ref().is_none_or(|(g, _)| *g != gen) {
                *slot = Some((gen, before.clone()));
            }
        });
        let mut after = before;
        f(&mut after.discipline);
        self.profile.set(Some(after));
        self.persist_cache();
        DISCIPLINE_DIRTY.with(|d| d.set(true));
        if DISCIPLINE_SAVING.with(|s| s.replace(true)) {
            return;
        }
        let st = *self;
        leptos::task::spawn_local(async move {
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    DISCIPLINE_SAVING.with(|s| s.set(false));
                    DISCIPLINE_DIRTY.with(|d| d.set(false));
                    DISCIPLINE_ROLLBACK.with(|rb| *rb.borrow_mut() = None);
                }
            }
            let _guard = Guard;
            while DISCIPLINE_DIRTY.with(|d| d.replace(false)) {
                let run_gen = crate::api::session_gen();
                let Some(snapshot) = st.profile.get_untracked() else { break };
                match crate::api::save_profile(st, &snapshot).await {
                    Ok(saved) => {
                        if crate::api::session_gen() != run_gen || st.session.get_untracked().is_none() {
                            break;
                        }
                        DISCIPLINE_ROLLBACK.with(|rb| *rb.borrow_mut() = Some((run_gen, saved.clone())));
                        if !DISCIPLINE_DIRTY.with(|d| d.get()) {
                            st.profile.set(Some(saved));
                            st.persist_cache();
                        } else {
                            // มีคำขอถัดไปคิวอยู่แล้ว: อัปเดต updated_at ล่าสุดไว้กันรอบถัดไปยิง If-Match ตัวเก่าแล้วชน 409 ตัวเอง
                            st.profile.update(|cur| {
                                if let Some(p) = cur {
                                    p.updated_at = saved.updated_at.clone();
                                }
                            });
                            st.persist_cache();
                        }
                    }
                    Err(e) => {
                        if crate::api::session_gen() != run_gen || st.session.get_untracked().is_none() {
                            break;
                        }
                        if !DISCIPLINE_DIRTY.with(|d| d.get()) {
                            let server_updated = st.profile.get_untracked().and_then(|p| p.updated_at);
                            if server_updated == snapshot.updated_at {
                                let prev = DISCIPLINE_ROLLBACK.with(|rb| rb.borrow().clone());
                                if let Some((g, p)) = prev.filter(|(g, _)| *g == run_gen) {
                                    let _ = g;
                                    st.profile.set(Some(p));
                                    st.persist_cache();
                                }
                            }
                            st.notify(e);
                            break;
                        }
                    }
                }
            }
        });
    }

    pub async fn save_preferences(self, mut change: impl FnMut(&mut discipline::Discipline)) -> Result<(), String> {
        if self.preferences_saving.get_untracked() {
            return Err(crate::i18n::tr(self.lang.get_untracked(), "กำลังบันทึกอยู่", "A save is in progress").into());
        }
        let account = || self.session.get_untracked().and_then(|s| piggy_core::jwt::claims(&s.access_token).map(|c| c.sub));
        let owner = account().ok_or("not signed in")?;
        struct PrefGuard(RwSignal<bool>);
        impl Drop for PrefGuard {
            fn drop(&mut self) {
                self.0.try_set(false);
            }
        }
        self.preferences_saving.set(true);
        let _guard = PrefGuard(self.preferences_saving);
        let result = crate::api::save_profile_merged(self, |p| change(&mut p.discipline)).await;
        drop(_guard);
        let (_, saved) = result?;
        if account().as_deref() != Some(owner.as_str()) {
            return Err("account changed".into());
        }
        self.profile.set(Some(saved));
        self.persist_cache();
        Ok(())
    }

    pub fn set_lang(&self, l: Lang) {
        let _ = LocalStorage::set(LANG_KEY, l.code());
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            if let Some(el) = doc.document_element() {
                let _ = el.set_attribute("lang", l.code());
            }
        }
        self.lang.set(l);
    }

    /// ข้อความเด้งด้านล่าง หายเองใน 2.2 วินาที
    pub fn notify(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.toast.set(Some(msg.clone()));
        let toast = self.toast;
        set_timeout(
            move || {
                // ลบเฉพาะถ้ายังเป็นข้อความเดิม (กันลบข้อความใหม่ที่เพิ่งเด้ง)
                if toast.get_untracked().as_deref() == Some(msg.as_str()) {
                    toast.set(None);
                }
            },
            std::time::Duration::from_millis(2200),
        );
    }

    /// บันทึกรายการลงแคชในเครื่องหลังมีการเปลี่ยนแปลง
    pub fn persist_cache(&self) {
        crate::api::save_cache(
            &self.profile.get_untracked(),
            &self.txs.get_untracked(),
            &self.recurring.get_untracked(),
            &self.loans.get_untracked(),
        );
    }
}

pub fn use_app() -> AppState {
    use_context::<AppState>().expect("AppState missing")
}

thread_local! {
    static DISCIPLINE_SAVING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DISCIPLINE_DIRTY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static DISCIPLINE_ROLLBACK: std::cell::RefCell<Option<(u64, Profile)>> = const { std::cell::RefCell::new(None) };
}
