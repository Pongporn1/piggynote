// Shared harness for PiggyNote perf tests.
// - Launches the locally installed Chrome via playwright-core (no browser download).
// - Serves the real frontend build from the local perf Worker (wrangler.perf.toml, :8790).
// - Intercepts every /api/* call (and the fake Supabase host) with deterministic MOCK data.
//   Nothing here can reach real Supabase, Workers AI, or any user account.
import { chromium } from '../tools/node_modules/playwright-core/index.mjs';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const RESULTS = path.join(ROOT, 'results');
export const BASE = process.env.PERF_BASE || 'http://127.0.0.1:8790';
export const CHROME = 'C:/Program Files/Google/Chrome/Application/chrome.exe';
export const FAKE_SUPA = 'https://supabase.perf.invalid';

// ---------- deterministic mock data ----------
function rng(seed) { let s = seed >>> 0; return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 4294967296); }
const EXP = [
  ['food', ['ข้าวมันไก่', 'ก๋วยเตี๋ยว', 'ข้าวกะเพรา', 'ส้มตำ', 'Lunch']], ['drink', ['ชานม', 'กาแฟ', 'Coffee', 'น้ำเปล่า']],
  ['snack', ['ขนม', 'เซเว่น']], ['travel', ['BTS', 'วิน', 'Grab', 'น้ำมัน']], ['shopping', ['เสื้อ', 'Shopee']],
  ['bills', ['ค่าไฟ', 'ค่าน้ำ']], ['phone', ['ค่าเน็ต']], ['health', ['ยา']], ['fun', ['หนัง', 'เกม']],
  ['household', ['ผงซักฟอก']], ['other', [null]],
];
const iso = (d) => d.toISOString().slice(0, 10);

/** n transactions spread backwards from today (~6 entries/day), newest first — same order as the API. */
export function makeData(n, seed = 42) {
  const r = rng(seed + n);
  const today = new Date(); today.setUTCHours(0, 0, 0, 0);
  const txs = [];
  const perDay = 6;
  for (let i = 0; i < n; i++) {
    const day = new Date(today.getTime() - Math.floor(i / perDay) * 86400000);
    const income = i % 45 === 0;
    let t;
    if (income) {
      t = { kind: 'income', amount: 15000 + Math.round(r() * 5000), category: 'salary', note: 'เงินเดือน' };
    } else {
      const [cat, notes] = EXP[Math.floor(r() * EXP.length)];
      t = { kind: 'expense', amount: Math.round(20 + r() * 380), category: cat, note: notes[Math.floor(r() * notes.length)] };
    }
    const id = `00000000-0000-4000-8000-${String(i + 1).padStart(12, '0')}`;
    txs.push({ id, ...t, date: iso(day), created_at: new Date(day.getTime() + (23 - (i % perDay)) * 3600000).toISOString() });
  }
  const profile = {
    start_balance: 5000, goal_date: iso(new Date(today.getTime() + 20 * 86400000)), daily_budget: 300,
    nickname: 'Perf', lang: 'th',
  };
  const recurring = [
    { id: 'aaaaaaaa-0000-4000-8000-000000000001', kind: 'income', name: 'เงินเดือน', amount: 18000, day: 25, category: 'salary', start_date: '2025-01-01', active: true, last_posted: null },
    { id: 'aaaaaaaa-0000-4000-8000-000000000002', kind: 'expense', name: 'ค่าหอ', amount: 4500, day: 5, category: 'housing', start_date: '2025-01-01', active: true, last_posted: null },
  ];
  const loans = [
    { id: 'bbbbbbbb-0000-4000-8000-000000000001', direction: 'lend', person: 'ต้น', amount: 500, paid: 300, date: iso(new Date(today.getTime() - 10 * 86400000)), due_date: iso(new Date(today.getTime() + 5 * 86400000)), note: null, settled: false },
  ];
  return { profile, txs, recurring, loans };
}

// ---------- browser / context ----------
export async function launch({ headless = false, args = [] } = {}) {
  return chromium.launch({
    executablePath: CHROME, headless,
    args: ['--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-background-networking', ...args],
  });
}

export const MOBILE = { viewport: { width: 390, height: 844 }, deviceScaleFactor: 3, isMobile: true, hasTouch: true,
  userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1' };
export const DESKTOP = { viewport: { width: 1280, height: 860 }, deviceScaleFactor: 1 };

/**
 * New context with mocked API. opts.data = makeData(n); opts.loggedIn; opts.introSeen; opts.apiDelay (ms)
 * Returns { context, stats } where stats.unmocked lists any /api path we did not explicitly mock.
 */
// Proxy mode (preferred): mock API lives in mockserver.mjs, NO Playwright routing, so HTTP cache + Service Worker are real.
export const PROXY_PORT = { 50: 8791, 1000: 8792, 5000: 8793 };
export const proxyBase = (n) => `http://127.0.0.1:${PROXY_PORT[n]}`;
export async function proxyCtl(n, action, qs = '') {
  const r = await fetch(`${proxyBase(n)}/__perf/${action}${qs}`, { method: action === 'stats' ? 'GET' : 'POST' });
  return r.json();
}
export async function newProxyContext(browser, opts = {}) {
  const { loggedIn = true, introSeen = true, filmSeen = true, device = MOBILE, serviceWorkers = 'allow' } = opts;
  const context = await browser.newContext({ ...device, serviceWorkers, locale: 'th-TH', timezoneId: 'Asia/Bangkok' });
  const today = new Date().toLocaleDateString('en-CA', { timeZone: 'Asia/Bangkok' });
  await context.addInitScript(INIT_STORAGE, { loggedIn, introSeen, filmSeen, today });
  return context;
}
const INIT_STORAGE = ({ loggedIn, introSeen, filmSeen, today }) => {
  try {
    if (!localStorage.getItem('__perf_init')) {
      localStorage.setItem('__perf_init', '1');
      localStorage.setItem('piggynote.lang', JSON.stringify('th'));
      if (filmSeen) localStorage.setItem('piggynote.film_seen', JSON.stringify(true));
      if (introSeen) localStorage.setItem('piggynote.intro', JSON.stringify(today));
      if (loggedIn) localStorage.setItem('piggynote.session', JSON.stringify({
        access_token: 'perf.mock.token', refresh_token: 'perf-refresh', expires_at: Date.now() + 86400000 * 7, email: 'perf@example.invalid' }));
    }
  } catch (e) {}
  addEventListener('TrunkApplicationStarted', (e) => { window.__wasm = e.detail && e.detail.wasm; });
};

/** Route mode (used only by smoke.mjs). NOTE: Playwright disables the HTTP cache when routing is on. */
export async function newAppContext(browser, opts = {}) {
  const { data, loggedIn = true, introSeen = true, filmSeen = true, apiDelay = 0, device = MOBILE, serviceWorkers = 'block' } = opts;
  const context = await browser.newContext({ ...device, serviceWorkers, locale: 'th-TH', timezoneId: 'Asia/Bangkok' });
  const stats = { api: {}, unmocked: [], supa: 0 };
  const today = new Date().toLocaleDateString('en-CA', { timeZone: 'Asia/Bangkok' });
  await context.addInitScript(({ loggedIn, introSeen, filmSeen, today }) => {
    try {
      if (!localStorage.getItem('__perf_init')) {
        localStorage.setItem('__perf_init', '1');
        localStorage.setItem('piggynote.lang', JSON.stringify('th'));
        if (filmSeen) localStorage.setItem('piggynote.film_seen', JSON.stringify(true));
        if (introSeen) localStorage.setItem('piggynote.intro', JSON.stringify(today));
        if (loggedIn) localStorage.setItem('piggynote.session', JSON.stringify({
          access_token: 'perf.mock.token', refresh_token: 'perf-refresh', expires_at: Date.now() + 86400000 * 7, email: 'perf@example.invalid' }));
      }
    } catch (e) {}
    // capture the wasm instance (Trunk dispatches this event after init) to read linear-memory size
    addEventListener('TrunkApplicationStarted', (e) => { window.__wasm = e.detail && e.detail.wasm; });
  }, { loggedIn, introSeen, filmSeen, today });

  const json = (body, status = 200) => ({ status, contentType: 'application/json', body: typeof body === 'string' ? body : JSON.stringify(body) });
  const wait = (ms) => (ms ? new Promise((r) => setTimeout(r, ms)) : null);
  await context.route(`${FAKE_SUPA}/**`, async (route) => { stats.supa++; await route.fulfill(json({})); });
  await context.route(/\/api\//, async (route) => {
    const req = route.request();
    const u = new URL(req.url());
    if (u.origin !== new URL(BASE).origin) return route.continue();
    const key = `${req.method()} ${u.pathname}`;
    stats.api[key] = (stats.api[key] || 0) + 1;
    await wait(apiDelay);
    const d = data || makeData(50);
    switch (key) {
      case 'GET /api/config': return route.fulfill(json({ supabase_url: FAKE_SUPA, supabase_anon_key: 'perf' }));
      case 'GET /api/profile': return route.fulfill(json(d.profile));
      case 'PUT /api/profile': return route.fulfill(json(JSON.parse(req.postData() || '{}')));
      case 'GET /api/transactions': return route.fulfill(json(d.txs));
      case 'GET /api/recurring': return route.fulfill(json(d.recurring));
      case 'POST /api/recurring/sync': return route.fulfill(json({ added: 0 }));
      case 'GET /api/loans': return route.fulfill(json(d.loans));
      case 'GET /api/brain': return route.fulfill(json([]));
      case 'GET /api/avatar': return route.fulfill(json({ none: true }));
      case 'GET /api/ask/quota': return route.fulfill(json({ used: null, limit: 10000, backup: false }));
      // AI endpoints: never call real AI — answer "unavailable" like an outage
      case 'POST /api/brain/refresh': case 'POST /api/ai/lines': case 'POST /api/ai/month':
        return route.fulfill(json({ error: 'perf mock: AI disabled' }, 503));
      default:
        stats.unmocked.push(key);
        return route.fulfill(json({ error: 'perf mock: not mocked' }, 404));
    }
  });
  return { context, stats };
}

// Collects web-vitals style metrics inside the page (installed before any app code runs).
export const VITALS_INIT = () => {
  const v = (window.__v = { lcp: 0, cls: 0, longTasks: [], events: [], fcp: 0 });
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) v.lcp = e.startTime; }).observe({ type: 'largest-contentful-paint', buffered: true }); } catch (e) {}
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) if (!e.hadRecentInput) v.cls += e.value; }).observe({ type: 'layout-shift', buffered: true }); } catch (e) {}
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) v.longTasks.push([Math.round(e.startTime), Math.round(e.duration)]); }).observe({ type: 'longtask', buffered: true }); } catch (e) {}
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) if (e.name === 'first-contentful-paint') v.fcp = e.startTime; }).observe({ type: 'paint', buffered: true }); } catch (e) {}
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) if (e.interactionId) v.events.push([e.name, Math.round(e.duration), Math.round(e.processingEnd - e.processingStart), Math.round(e.processingStart - e.startTime)]); }).observe({ type: 'event', buffered: true, durationThreshold: 16 }); } catch (e) {}
};

export async function readVitals(page) {
  return page.evaluate(() => {
    const nav = performance.getEntriesByType('navigation')[0] || {};
    const v = window.__v || {};
    const fcp = v.fcp || 0;
    // TBT (lab definition): blocking part (>50ms) of long tasks after FCP; window ends 10s after FCP
    const tbt = (v.longTasks || []).filter(([s]) => s >= fcp && s <= fcp + 10000).reduce((a, [, d]) => a + Math.max(0, d - 50), 0);
    const res = performance.getEntriesByType('resource');
    const pick = (re) => res.filter((r) => re.test(r.name)).map((r) => ({ name: r.name.split('/').pop().slice(0, 60), ms: Math.round(r.duration), kb: Math.round((r.transferSize || 0) / 1024), decodedKb: Math.round((r.decodedBodySize || 0) / 1024) }));
    return {
      ttfb: Math.round(nav.responseStart || 0), domContentLoaded: Math.round(nav.domContentLoadedEventEnd || 0), load: Math.round(nav.loadEventEnd || 0),
      fcp: Math.round(fcp), lcp: Math.round(v.lcp || 0), cls: +(v.cls || 0).toFixed(4), tbt: Math.round(tbt),
      longTasks: v.longTasks || [], events: v.events || [],
      assets: pick(/\.(wasm|js|css)(\?|$)/), fonts: pick(/fonts\.(googleapis|gstatic)/), apiCalls: pick(/\/api\//),
      wasmMemMB: window.__wasm && window.__wasm.memory ? +(window.__wasm.memory.buffer.byteLength / 1048576).toFixed(1) : null,
    };
  });
}

export async function cdpMetrics(cdp) {
  const { metrics } = await cdp.send('Performance.getMetrics');
  return Object.fromEntries(metrics.map((m) => [m.name, m.value]));
}

export const stats = (arr) => {
  const a = [...arr].filter((x) => Number.isFinite(x)).sort((x, y) => x - y);
  if (!a.length) return null;
  const q = (p) => a[Math.min(a.length - 1, Math.max(0, Math.ceil((p / 100) * a.length) - 1))];
  const mean = a.reduce((s, x) => s + x, 0) / a.length;
  return { n: a.length, min: a[0], p50: q(50), p95: q(95), p99: q(99), max: a[a.length - 1], mean: +mean.toFixed(1) };
};

export function save(name, obj) {
  const f = path.join(RESULTS, name);
  fs.writeFileSync(f, JSON.stringify(obj, null, 2));
  return f;
}
export const stamp = () => new Date().toISOString();
