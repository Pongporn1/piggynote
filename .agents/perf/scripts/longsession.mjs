// PHASE 7 long-session stability: one tab open for MINUTES, scripted realistic use, 5,000 tx, mobile viewport, real speed.
// Each loop: visit all tabs, scroll History, open/close 3 detail modals, open Ask (fab) and come back.
// Also: reload every 5th loop, background/foreground every 7th loop, slow-3G window, offline window, API outage window.
// Every 60 s: forced-GC JS heap, wasm memory, DOM nodes, listeners, renderer private memory, CPU% per process,
//            a probe tab-switch latency (Event Timing), API calls, page errors.
import { launch, newProxyContext, proxyBase, proxyCtl, VITALS_INIT, MOBILE, RESULTS, save, stamp, cdpMetrics } from './lib.mjs';
import { procInfo, cpuDelta, memOf } from './reslib.mjs';
import path from 'node:path';

const MINUTES = Number(process.env.MINUTES || 60);
// CONTROL=1: same user loop but WITHOUT test instrumentation that can hold renderer memory
// (no CDP Network domain, no network/outage phases, no PerformanceObserver init script, no probe).
const CONTROL = process.env.CONTROL === '1';
const OUTFILE = CONTROL ? 'longsession-control.json' : 'longsession.json';
const N = 5000;
const NAV = { home: 0, stats: 1, add: 2, history: 3, settings: 4 };
const SLOW3G = { offline: false, latency: 400, downloadThroughput: (400 * 1024) / 8, uploadThroughput: (400 * 1024) / 8 };
const NORMAL = { offline: false, latency: 0, downloadThroughput: -1, uploadThroughput: -1 };
const OFFLINE = { offline: true, latency: 0, downloadThroughput: -1, uploadThroughput: -1 };

const browser = await launch();
const bcdp = await browser.newBrowserCDPSession();
const ctx = await newProxyContext(browser, { device: MOBILE });
if (!CONTROL) await ctx.addInitScript(VITALS_INIT);
const page = await ctx.newPage();
const errors = [];
page.on('pageerror', (e) => errors.push({ t: Date.now(), msg: String(e).slice(0, 300) }));
page.on('crash', () => errors.push({ t: Date.now(), msg: 'PAGE CRASH' }));
page.on('console', (m) => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push({ t: Date.now(), msg: m.text().slice(0, 300) }); });
let cdp = await ctx.newCDPSession(page);
await cdp.send('Performance.enable'); if (!CONTROL) await cdp.send('Network.enable');
await page.goto(proxyBase(N) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
await page.goto(proxyBase(N) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(6000);
await proxyCtl(N, 'reset');

const tab = async (t) => { await page.locator('.nav-btn').nth(NAV[t]).click({ timeout: 10000 }); await page.waitForTimeout(600); };
async function loop(i) {
  for (const t of ['stats', 'history', 'settings', 'add', 'home']) await tab(t);
  await tab('history');
  await page.mouse.move(195, 420);
  for (let k = 0; k < 25; k++) { await page.mouse.wheel(0, 160); await page.waitForTimeout(30); }
  for (let k = 0; k < 25; k++) { await page.mouse.wheel(0, -160); await page.waitForTimeout(30); }
  for (let k = 0; k < 3; k++) {
    await page.locator('button.tx').nth((i + k) % 8).click({ timeout: 10000 });
    await page.waitForSelector('.modal-back', { timeout: 5000 }).catch(() => {});
    await page.waitForTimeout(300); await page.mouse.click(5, 5);
    await page.waitForSelector('.modal-back', { state: 'detached', timeout: 5000 }).catch(() => {});
  }
  await tab('home');
  const fab = page.locator('.ask-fab');
  if (await fab.count()) {
    await fab.first().click({ timeout: 5000 }).catch(() => {});
    await page.waitForSelector('.chat-back', { timeout: 8000 }).catch(() => {});
    await page.waitForTimeout(1200);
    await page.locator('.chat-back').first().click({ timeout: 5000 }).catch(() => {});
    await page.waitForSelector('.chat-back', { state: 'detached', timeout: 5000 }).catch(() => {});
    await page.waitForTimeout(500);
  }
  await tab('home');
  if (i % 5 === 4) { await page.reload(); await page.waitForSelector('.balance-card', { timeout: 60000 }); await page.waitForTimeout(3000); }
  if (i % 7 === 6) {
    const other = await ctx.newPage(); await other.goto('about:blank'); await other.bringToFront();
    await page.waitForTimeout(4000); await page.bringToFront(); await other.close(); await page.waitForTimeout(2000);
  }
}
async function probe() {
  await tab('home');
  await page.evaluate(() => { window.__v.events = []; });
  await page.locator('.nav-btn').nth(NAV.stats).click(); await page.waitForTimeout(800);
  const ev = await page.evaluate(() => window.__v.events.slice());
  await tab('home');
  return ev.length ? Math.max(...ev.map((e) => e[1])) : null;
}

const samples = [];
const t0 = Date.now();
let lastProc = await procInfo(bcdp), lastT = Date.now(), nextSample = t0 + 60000, i = 0, net = 'normal', outage = false;
while (Date.now() - t0 < MINUTES * 60000) {
  const min = (Date.now() - t0) / 60000;
  // network / backend conditions schedule
  const want = CONTROL ? 'normal' : min >= 20 && min < 25 ? 'slow3g' : min >= 35 && min < 37 ? 'offline' : 'normal';
  if (want !== net) { await cdp.send('Network.emulateNetworkConditions', want === 'slow3g' ? SLOW3G : want === 'offline' ? OFFLINE : NORMAL); net = want; }
  const wantOutage = !CONTROL && min >= 45 && min < 47;
  if (wantOutage !== outage) { await proxyCtl(N, 'fail', `?on=${wantOutage ? 1 : 0}`); outage = wantOutage; }
  try { await loop(i++); } catch (e) { errors.push({ t: Date.now(), msg: 'LOOP ' + String(e).slice(0, 200) }); await page.goto(proxyBase(N) + '/').catch(() => {}); await page.waitForTimeout(3000); }
  if (Date.now() >= nextSample) {
    nextSample += 60000;
    const probeMs = CONTROL ? null : await probe().catch(() => null);
    await cdp.send('HeapProfiler.collectGarbage').catch(async () => { cdp = await ctx.newCDPSession(page); await cdp.send('Performance.enable'); });
    const m = await cdpMetrics(cdp);
    const p = await procInfo(bcdp); const now = Date.now();
    const cpu = cpuDelta(lastProc, p, (now - lastT) / 1000); lastProc = p; lastT = now;
    const rend = p.filter((x) => x.type === 'renderer').map((x) => x.id);
    const gpu = p.find((x) => x.type === 'GPU')?.id;
    const mem = memOf([...rend, gpu].filter(Boolean));
    const api = await proxyCtl(N, 'stats');
    const lt = CONTROL ? null : await page.evaluate(() => { const a = window.__v.longTasks.length; window.__v.longTasks = []; return a; }).catch(() => null);
    const s = {
      min: +((now - t0) / 60000).toFixed(1), loops: i, net, outage,
      jsHeapMB: +(m.JSHeapUsedSize / 1048576).toFixed(2), jsHeapTotalMB: +(m.JSHeapTotalSize / 1048576).toFixed(2),
      wasmMB: await page.evaluate(() => (window.__wasm ? +(window.__wasm.memory.buffer.byteLength / 1048576).toFixed(1) : null)).catch(() => null),
      domNodes: m.Nodes, listeners: m.JSEventListeners, documents: m.Documents,
      rendererPrivMB: Math.max(...rend.map((r) => mem[r]?.privMB || 0)), gpuPrivMB: mem[gpu]?.privMB,
      cpuRendererPct: cpu.renderer, cpuGpuPct: cpu.GPU, cpuChromePct: cpu.totalChrome,
      probeTabSwitchMs: probeMs, longTasksSinceLast: lt, apiTotal: Object.values(api.api).reduce((a, b) => a + b, 0), errorsSoFar: errors.length,
    };
    samples.push(s);
    console.log(JSON.stringify(s));
    save(OUTFILE, { at: stamp(), minutes: MINUTES, dataset: N, control: CONTROL, samples, errors, api: api.api, partial: true });
  }
}
// does the renderer give the memory back? critical memory-pressure signal + GC, then re-measure
const rendPids = (await procInfo(bcdp)).filter((x) => x.type === 'renderer').map((x) => x.id);
const before = memOf(rendPids);
await cdp.send('Memory.simulatePressureNotification', { level: 'critical' }).catch(() => {});
await cdp.send('HeapProfiler.collectGarbage').catch(() => {});
await page.waitForTimeout(5000);
const after = memOf(rendPids);
const pressure = { beforePrivMB: Math.max(...rendPids.map((p) => before[p]?.privMB || 0)), afterPrivMB: Math.max(...rendPids.map((p) => after[p]?.privMB || 0)) };
await page.reload(); await page.waitForSelector('.balance-card'); await page.waitForTimeout(5000);
const afterReload = memOf(rendPids);
pressure.afterReloadPrivMB = Math.max(...rendPids.map((p) => afterReload[p]?.privMB || 0));
console.log('pressure test', JSON.stringify(pressure));
const api = await proxyCtl(N, 'stats');
await page.screenshot({ path: path.join(RESULTS, 'screens', `${OUTFILE.replace('.json', '')}-end.png`) });
await browser.close();
save(OUTFILE, { at: stamp(), minutes: MINUTES, dataset: N, control: CONTROL, samples, errors, api: api.api, pressure, partial: false });
console.log('done loops', i, 'errors', errors.length);
