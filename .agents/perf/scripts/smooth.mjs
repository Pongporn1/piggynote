// PHASE 3 UI smoothness (headed Chrome, real GPU compositing).
// For each profile (desktop real speed, mobile = CPU 4x) and dataset (1,000 / 5,000):
//   idle animation FPS on Home, scroll Home/History/Stats, 50 tab switches, 20 modal open/close, typing in Add.
// Frame times come from requestAnimationFrame deltas inside the page; long tasks from PerformanceObserver;
// interaction latency from Event Timing. One Chrome trace per profile (scroll on History) is saved for DevTools.
import { launch, newProxyContext, proxyBase, VITALS_INIT, MOBILE, DESKTOP, RESULTS, save, stamp, stats, cdpMetrics } from './lib.mjs';
import fs from 'node:fs';
import path from 'node:path';

const FRAME_INIT = () => {
  window.__f = { on: false, d: [], last: 0 };
  const loop = (t) => { const f = window.__f; if (f.on && f.last) f.d.push(t - f.last); f.last = t; requestAnimationFrame(loop); };
  requestAnimationFrame(loop);
};
const startFrames = (page) => page.evaluate(() => { window.__f.d = []; window.__f.last = 0; window.__f.on = true; window.__v.longTasks = []; window.__v.events = []; });
const stopFrames = (page) => page.evaluate(() => { const f = window.__f; f.on = false; return { d: f.d.slice(), lt: window.__v.longTasks.slice(), ev: window.__v.events.slice() }; });

function frameStats({ d, lt, ev }, ms) {
  const total = d.reduce((a, b) => a + b, 0) || 1;
  const s = stats(d) || {};
  return {
    fps: +((d.length / total) * 1000).toFixed(1), frames: d.length, windowMs: ms,
    frameMs: { p50: +(s.p50 || 0).toFixed(1), p95: +(s.p95 || 0).toFixed(1), p99: +(s.p99 || 0).toFixed(1), max: +(s.max || 0).toFixed(1) },
    jank33: d.filter((x) => x > 33.4).length, // frames that took >2 vsync (visible stutter)
    jank50: d.filter((x) => x > 50).length,
    longTasks: lt.length, longTaskMaxMs: lt.length ? Math.max(...lt.map((x) => x[1])) : 0, longTaskSumMs: lt.reduce((a, x) => a + x[1], 0),
    inputMaxMs: ev.length ? Math.max(...ev.map((e) => e[1])) : null,
  };
}

const NAVIDX = { home: 0, stats: 1, add: 2, history: 3, settings: 4 };
async function gotoTab(page, t) { await page.locator('.nav-btn').nth(NAVIDX[t]).click(); await page.waitForTimeout(700); }

async function scrollTest(page, tab) {
  await gotoTab(page, tab);
  await page.evaluate(() => window.scrollTo(0, 0));
  await page.waitForTimeout(500);
  const box = page.viewportSize();
  await page.mouse.move(box.width / 2, box.height / 2);
  await startFrames(page);
  const t0 = Date.now();
  for (let k = 0; k < 2; k++) {
    for (let i = 0; i < 30; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(40); }
    for (let i = 0; i < 30; i++) { await page.mouse.wheel(0, -120); await page.waitForTimeout(40); }
  }
  const r = frameStats(await stopFrames(page), Date.now() - t0);
  r.scrollHeight = await page.evaluate(() => document.documentElement.scrollHeight);
  return r;
}

const PROFILES = { desktop: { device: DESKTOP, cpu: 1 }, mobile: { device: MOBILE, cpu: 4 } };
const browser = await launch();
const out = { at: stamp(), note: 'headed Chrome; mobile = CPU 4x throttle (no network throttle: assets come from SW/HTTP cache after first open)', runs: {} };

for (const [pname, prof] of Object.entries(PROFILES)) {
  for (const n of [1000, 5000]) {
    const context = await newProxyContext(browser, { device: prof.device });
    await context.addInitScript(VITALS_INIT);
    await context.addInitScript(FRAME_INIT);
    const page = await context.newPage();
    const errors = [];
    page.on('pageerror', (e) => errors.push(String(e)));
    const cdp = await context.newCDPSession(page);
    await cdp.send('Performance.enable');
    // first open warms SW/HTTP cache (not measured), then reopen = normal daily open
    await page.goto(proxyBase(n) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2500);
    if (prof.cpu > 1) await cdp.send('Emulation.setCPUThrottlingRate', { rate: prof.cpu });
    await page.goto(proxyBase(n) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(6000); // let entrance animation finish
    const r = {};

    // 1) idle FPS on Home for 10s (only CSS/SVG animations running)
    await startFrames(page); await page.waitForTimeout(10000); r.idleHome = frameStats(await stopFrames(page), 10000);

    // 2) scrolling
    for (const t of ['home', 'history', 'stats']) r[`scroll_${t}`] = await scrollTest(page, t);
    if (n === 5000) {
      // Chrome trace of History scroll (open in DevTools > Performance)
      const traceFile = path.join(RESULTS, 'traces', `scroll-history-${pname}-${n}.json`);
      await browser.startTracing(page, { path: traceFile, screenshots: false, categories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'disabled-by-default-devtools.timeline.frame', 'blink.user_timing', 'v8.execute', 'toplevel'] });
      r.traceScrollHistory = await scrollTest(page, 'history');
      await browser.stopTracing();
      r.traceFile = path.relative(RESULTS, traceFile);
    }

    // 3) 50 tab switches
    await gotoTab(page, 'home');
    await startFrames(page);
    const seq = ['stats', 'history', 'settings', 'home', 'add'];
    const perTab = {};
    let t0 = Date.now();
    for (let i = 0; i < 50; i++) {
      const t = seq[i % seq.length];
      await page.evaluate(() => { window.__v.events = []; });
      await page.locator('.nav-btn').nth(NAVIDX[t]).click();
      await page.waitForTimeout(400);
      const ev = await page.evaluate(() => window.__v.events.slice());
      (perTab[t] ||= []).push(ev.length ? Math.max(...ev.map((e) => e[1])) : 0);
    }
    r.tabSwitch50 = frameStats(await stopFrames(page), Date.now() - t0);
    r.tabSwitch50.latencyByTab = Object.fromEntries(Object.entries(perTab).map(([k, v]) => [k, stats(v)]));
    r.tabSwitch50.latencyAll = stats(Object.values(perTab).flat());

    // 4) open/close transaction detail modal 20x (History)
    await gotoTab(page, 'history');
    const lat = [];
    await startFrames(page); t0 = Date.now();
    for (let i = 0; i < 20; i++) {
      await page.evaluate(() => { window.__v.events = []; });
      await page.locator('button.tx').nth(i % 5).click();
      await page.waitForSelector('.modal-back', { timeout: 5000 });
      await page.waitForTimeout(350);
      await page.mouse.click(5, 5); // tap backdrop to close
      await page.waitForSelector('.modal-back', { state: 'detached', timeout: 5000 }).catch(() => {});
      await page.waitForTimeout(250);
      const ev = await page.evaluate(() => window.__v.events.slice());
      lat.push(ev.length ? Math.max(...ev.map((e) => e[1])) : 0);
    }
    r.modal20 = frameStats(await stopFrames(page), Date.now() - t0);
    r.modal20.latency = stats(lat);

    // 5) typing in Add page (amount + note)
    await gotoTab(page, 'add');
    await startFrames(page); t0 = Date.now();
    const amt = page.locator('input[type="number"]').first();
    await amt.click(); await page.keyboard.type('1234.50', { delay: 80 });
    const note = page.locator('input[type="text"]').first();
    await note.click(); await page.keyboard.type('ข้าวมันไก่ coffee test', { delay: 60 });
    const typed = await stopFrames(page);
    r.typing = frameStats(typed, Date.now() - t0);
    r.typing.keyLatency = stats(typed.ev.filter((e) => /key|input|beforeinput/.test(e[0])).map((e) => e[1]));
    r.typing.allEventLatency = stats(typed.ev.map((e) => e[1]));
    await page.screenshot({ path: path.join(RESULTS, 'screens', `typing-${pname}-${n}.png`) });

    const m = await cdpMetrics(cdp);
    r.after = { jsHeapMB: +(m.JSHeapUsedSize / 1048576).toFixed(1), nodes: m.Nodes, listeners: m.JSEventListeners, wasmMB: await page.evaluate(() => window.__wasm ? +(window.__wasm.memory.buffer.byteLength / 1048576).toFixed(1) : null) };
    r.errors = errors;
    out.runs[`${pname}-${n}`] = r;
    console.log(pname, n, 'idleFPS', r.idleHome.fps, 'jank33', r.idleHome.jank33, '| scroll history fps', r.scroll_history.fps, 'p95', r.scroll_history.frameMs.p95, '| tab p95', r.tabSwitch50.latencyAll.p95, '| modal p95', r.modal20.latency.p95, '| key max', r.typing.keyLatency?.max);
    await context.close();
  }
}
await browser.close();
console.log('saved', save('smooth.json', out));
