// PHASE 4 resource consumption (headed Chrome, real speed, no CPU throttling, 144 Hz panel).
// Each scenario = 60 s window. Per window: CPU% per Chrome process type (100% = 1 core), GPU 3D % (GPU process + renderer),
// GPU memory, renderer private memory, JS heap after forced GC, wasm linear memory, long tasks, API calls made while "idle".
import { launch, newProxyContext, proxyBase, proxyCtl, VITALS_INIT, MOBILE, RESULTS, save, stamp, cdpMetrics } from './lib.mjs';
import { procInfo, cpuDelta, memOf, startSampler, avg, max } from './reslib.mjs';
import path from 'node:path';

const WIN = Number(process.env.WIN || 60);
const N = 1000;
const browser = await launch();
const bcdp = await browser.newBrowserCDPSession();
const out = { at: stamp(), windowS: WIN, dataset: N, device: 'MOBILE viewport 390x844 DPR3, no CPU throttle', scenarios: {} };

async function measure(name, page, cdp, action) {
  await cdp.send('HeapProfiler.collectGarbage');
  await page.evaluate(() => { if (window.__v) window.__v.longTasks = []; });
  const apiBefore = await proxyCtl(N, 'stats');
  const procs = await procInfo(bcdp);
  const pids = procs.filter((p) => ['GPU', 'renderer', 'browser'].includes(p.type)).map((p) => p.id);
  const csv = path.join(RESULTS, 'logs', `counters-${name}.csv`);
  const sampler = startSampler(pids, WIN, csv);
  const a = await procInfo(bcdp); const t0 = Date.now();
  await action();
  const b = await procInfo(bcdp); const wall = (Date.now() - t0) / 1000;
  const rows = await sampler;
  await cdp.send('HeapProfiler.collectGarbage');
  const m = await cdpMetrics(cdp);
  const apiAfter = await proxyCtl(N, 'stats');
  const gpuPid = procs.find((p) => p.type === 'GPU')?.id;
  const rendPids = procs.filter((p) => p.type === 'renderer').map((p) => p.id);
  const mem = memOf([gpuPid, ...rendPids].filter(Boolean));
  const apiDiff = {};
  for (const [k, v] of Object.entries(apiAfter.api)) { const d = v - (apiBefore.api[k] || 0); if (d) apiDiff[k] = d; }
  const lt = await page.evaluate(() => (window.__v ? window.__v.longTasks.slice() : []));
  const r = {
    wallS: +wall.toFixed(1), cpuPct: cpuDelta(a, b, wall),
    gpu3dPct_gpuProc: { avg: avg(rows, `gpu3d_${gpuPid}`), max: max(rows, `gpu3d_${gpuPid}`) },
    gpu3dPct_allProcs: { avg: avg(rows, 'gpu3d_all'), max: max(rows, 'gpu3d_all') },
    gpuDedicatedMB_gpuProc: max(rows, `gpuDedMB_${gpuPid}`), gpuSharedMB_gpuProc: max(rows, `gpuShrMB_${gpuPid}`),
    systemCpuPct: { avg: avg(rows, 'cpuTotalPct'), max: max(rows, 'cpuTotalPct') }, cpuPerfPct: { avg: avg(rows, 'cpuPerfPct'), min: rows.length ? Math.min(...rows.map((x) => x.cpuPerfPct).filter(Number.isFinite)) : null },
    rendererPrivMB: rendPids.map((p) => mem[p]?.privMB).filter(Boolean), gpuProcPrivMB: mem[gpuPid]?.privMB,
    jsHeapAfterGcMB: +(m.JSHeapUsedSize / 1048576).toFixed(2), domNodes: m.Nodes, listeners: m.JSEventListeners,
    wasmMB: await page.evaluate(() => (window.__wasm ? +(window.__wasm.memory.buffer.byteLength / 1048576).toFixed(1) : null)),
    longTasks: lt, apiCallsDuringWindow: apiDiff, samples: rows.length, countersCsv: path.relative(RESULTS, csv),
  };
  out.scenarios[name] = r;
  console.log(name.padEnd(26), 'CPU', JSON.stringify(r.cpuPct), '| GPU3D avg', r.gpu3dPct_allProcs.avg, '| heap', r.jsHeapAfterGcMB, '| api', JSON.stringify(apiDiff), '| LT', lt.length);
  return r;
}
const idle = (page) => () => page.waitForTimeout(WIN * 1000);

// 0) control: Chrome with a blank page
{
  const ctx = await browser.newContext(MOBILE);
  const page = await ctx.newPage();
  await page.goto('about:blank');
  const cdp = await ctx.newCDPSession(page); await cdp.send('Performance.enable');
  await page.waitForTimeout(3000);
  await measure('control_blank_page', page, cdp, idle(page));
  await ctx.close();
}

const ctx = await newProxyContext(browser, { device: MOBILE });
await ctx.addInitScript(VITALS_INIT);
const page = await ctx.newPage();
const cdp = await ctx.newCDPSession(page); await cdp.send('Performance.enable');
await page.goto(proxyBase(N) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
await page.goto(proxyBase(N) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(8000);
const NAV = { home: 0, stats: 1, add: 2, history: 3, settings: 4 };
const go = async (t) => { await page.locator('.nav-btn').nth(NAV[t]).click(); await page.waitForTimeout(3000); };

for (const t of ['home', 'stats', 'history', 'settings']) { await go(t); await measure(`idle_${t}`, page, cdp, idle(page)); }

// same Home screen with OS "reduce motion" on (app has prefers-reduced-motion CSS) -> isolates animation cost
await go('home');
await page.emulateMedia({ reducedMotion: 'reduce' }); await page.waitForTimeout(2000);
await measure('idle_home_reduced_motion', page, cdp, idle(page));
await page.emulateMedia({ reducedMotion: 'no-preference' }); await page.waitForTimeout(2000);

// app in a background tab (user switched to another tab)
const other = await ctx.newPage(); await other.goto('about:blank'); await other.bringToFront(); await page.waitForTimeout(2000);
await measure('background_tab', page, cdp, idle(page));
await page.bringToFront(); await other.close(); await page.waitForTimeout(3000);

// normal use: tab switching every 1.5 s
await measure('active_tab_switching', page, cdp, async () => {
  const seq = ['stats', 'history', 'settings', 'home', 'add']; const end = Date.now() + WIN * 1000; let i = 0;
  while (Date.now() < end) { await page.locator('.nav-btn').nth(NAV[seq[i++ % seq.length]]).click(); await page.waitForTimeout(1500); }
});
// heavy: continuous scrolling of History
await go('history');
await measure('heavy_scroll_history', page, cdp, async () => {
  const end = Date.now() + WIN * 1000; await page.mouse.move(195, 420);
  while (Date.now() < end) { for (let i = 0; i < 20; i++) { await page.mouse.wheel(0, 150); await page.waitForTimeout(30); } for (let i = 0; i < 20; i++) { await page.mouse.wheel(0, -150); await page.waitForTimeout(30); } }
});
await page.screenshot({ path: path.join(RESULTS, 'screens', 'resource-end.png') });
await browser.close();
console.log('saved', save('resource.json', out));
