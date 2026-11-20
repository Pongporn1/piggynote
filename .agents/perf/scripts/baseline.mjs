// PHASE 2 baseline: cold/warm page load, web vitals, time-to-dashboard, tab navigation latency, data-size scaling.
// Uses mockserver.mjs (proxy mode) so the HTTP cache and Service Worker behave like a real browser.
// Profiles:
//   mobile  = iPhone-sized viewport + CPU 4x slowdown + Lighthouse "Slow 4G" network (150ms RTT, 1.6 Mbps down)
//   desktop = 1280x860, no throttling
// Loads per context: cold (empty cache) -> warm1 (2nd open: HTTP cache, SW just installed) -> warm2 (3rd open: SW cache)
import { launch, newProxyContext, proxyBase, proxyCtl, VITALS_INIT, readVitals, cdpMetrics, RESULTS, MOBILE, DESKTOP, save, stamp, stats } from './lib.mjs';
import path from 'node:path';

const RUNS = Number(process.env.RUNS || 5);
const PROFILES = {
  mobile: { device: MOBILE, cpu: 4, net: { offline: false, latency: 150, downloadThroughput: (1638.4 * 1024) / 8, uploadThroughput: (675 * 1024) / 8 } },
  desktop: { device: DESKTOP, cpu: 1, net: null },
};
const READY_INIT = () => {
  const tick = () => { if (document.querySelector('.balance-card')) { window.__ready = performance.now(); return; } requestAnimationFrame(tick); };
  requestAnimationFrame(tick);
};

async function prep(context, page, prof) {
  const cdp = await context.newCDPSession(page);
  await cdp.send('Performance.enable');
  if (prof.cpu > 1) await cdp.send('Emulation.setCPUThrottlingRate', { rate: prof.cpu });
  if (prof.net) { await cdp.send('Network.enable'); await cdp.send('Network.emulateNetworkConditions', prof.net); }
  return cdp;
}

async function measureLoad(page, cdp, base, waitSel) {
  const t0 = Date.now();
  await page.goto(base + '/', { waitUntil: 'load', timeout: 120000 });
  await page.waitForSelector(waitSel, { timeout: 120000 });
  await page.waitForTimeout(4000);
  const v = await readVitals(page);
  const ready = await page.evaluate(() => window.__ready || null);
  const sw = await page.evaluate(() => !!(navigator.serviceWorker && navigator.serviceWorker.controller));
  const m = await cdpMetrics(cdp);
  return { wallMs: Date.now() - t0, readyMs: ready && Math.round(ready), swControlled: sw, ...v, jsHeapMB: +(m.JSHeapUsedSize / 1048576).toFixed(1), domNodes: m.Nodes, scriptS: +m.ScriptDuration.toFixed(3), taskS: +m.TaskDuration.toFixed(3) };
}

const NAV = [['stats', 1], ['history', 3], ['settings', 4], ['add', 2], ['home', 0]];
async function measureNav(page) {
  const out = [];
  for (let round = 0; round < 3; round++) {
    for (const [name, idx] of NAV) {
      await page.evaluate(() => { window.__v.events = []; });
      await page.locator('.nav-btn').nth(idx).click();
      await page.waitForTimeout(1200);
      const ev = await page.evaluate(() => window.__v.events.slice());
      out.push({ tab: name, round, inpMs: ev.length ? Math.max(...ev.map((e) => e[1])) : 0, events: ev });
    }
  }
  return out;
}

const browser = await launch();
const result = { at: stamp(), runs: RUNS, mode: 'proxy (real HTTP cache + Service Worker)', profiles: Object.keys(PROFILES), app: {}, login: {}, apiCalls: {} };

for (const [pname, prof] of Object.entries(PROFILES)) {
  const login = [];
  for (let i = 0; i < RUNS; i++) {
    const context = await newProxyContext(browser, { loggedIn: false, device: prof.device, filmSeen: false });
    await context.addInitScript(VITALS_INIT);
    const page = await context.newPage();
    const cdp = await prep(context, page, prof);
    login.push(await measureLoad(page, cdp, proxyBase(50), '.login-panel'));
    if (i === 0) await page.screenshot({ path: path.join(RESULTS, 'screens', `login-${pname}.png`) });
    await context.close();
  }
  result.login[pname] = login;
  console.log(pname, 'login done');

  for (const n of [50, 1000, 5000]) {
    const base = proxyBase(n);
    await proxyCtl(n, 'reset');
    const cold = [], warm1 = [], warm2 = [];
    let nav = null;
    for (let i = 0; i < RUNS; i++) {
      const context = await newProxyContext(browser, { device: prof.device });
      await context.addInitScript(VITALS_INIT);
      await context.addInitScript(READY_INIT);
      const page = await context.newPage();
      const errors = [];
      page.on('pageerror', (e) => errors.push(String(e)));
      const cdp = await prep(context, page, prof);
      const c = await measureLoad(page, cdp, base, '.balance-card');
      c.errors = errors.slice();
      cold.push(c);
      warm1.push(await measureLoad(page, cdp, base, '.balance-card'));
      warm2.push(await measureLoad(page, cdp, base, '.balance-card'));
      if (i === 0) {
        await page.screenshot({ path: path.join(RESULTS, 'screens', `home-${pname}-${n}.png`) });
        nav = await measureNav(page);
      }
      await context.close();
    }
    result.apiCalls[`${pname}-${n}`] = await proxyCtl(n, 'stats');
    result.app[`${pname}-${n}`] = { cold, warm1, warm2, nav };
    const p50 = (arr, k) => stats(arr.map((x) => x[k]))?.p50;
    console.log(pname, n, 'ready p50 cold/warm1/warm2', p50(cold, 'readyMs'), p50(warm1, 'readyMs'), p50(warm2, 'readyMs'), '| lcp cold', p50(cold, 'lcp'), '| nav max', nav && Math.max(...nav.map((x) => x.inpMs)));
  }
}
await browser.close();

const sum = {};
const keys = ['ttfb', 'fcp', 'lcp', 'cls', 'tbt', 'readyMs', 'load', 'jsHeapMB', 'wasmMemMB', 'domNodes'];
for (const [k, v] of Object.entries(result.login)) sum[`login-${k}`] = Object.fromEntries(keys.map((x) => [x, stats(v.map((r) => r[x]))]));
for (const [k, v] of Object.entries(result.app)) {
  for (const phase of ['cold', 'warm1', 'warm2']) sum[`${k}-${phase}`] = Object.fromEntries(keys.map((x) => [x, stats(v[phase].map((r) => r[x]))]));
  const byTab = {};
  for (const r of v.nav || []) (byTab[r.tab] ||= []).push(r.inpMs);
  sum[`${k}-nav`] = Object.fromEntries(Object.entries(byTab).map(([t, a]) => [t, stats(a)]));
}
result.summary = sum;
console.log('saved', save('baseline.json', result));
