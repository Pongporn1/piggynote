// Which part of the Home screen costs the idle CPU/GPU? Test-browser-only CSS overrides (no source change):
// pause animations inside one subtree at a time and re-measure 30 s idle.
import { launch, newProxyContext, proxyBase, MOBILE, RESULTS, save, stamp } from './lib.mjs';
import { procInfo, cpuDelta, startSampler, avg } from './reslib.mjs';
import path from 'node:path';

const WIN = 30;
const pause = (sel) => `${sel}, ${sel} * { animation-play-state: paused !important; }`;
const CASES = {
  all_running: '',
  pause_sky: pause('.sky-svg') + pause('.sky-art'),
  pause_home_pig: pause('.home-pig'),
  pause_buddies_and_fab: pause('.buddy') + pause('.ask-fab'),
  no_wob_filter_only: '[filter="url(#wob)"] { filter: none !important; }',
  pause_everything: '*, *::before, *::after { animation-play-state: paused !important; }',
};
const browser = await launch();
const bcdp = await browser.newBrowserCDPSession();
const ctx = await newProxyContext(browser, { device: MOBILE });
const page = await ctx.newPage();
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(8000);
const out = { at: stamp(), windowS: WIN, screen: 'Home, 1,000 tx, mobile viewport, no throttle', cases: {} };
for (const [name, css] of Object.entries(CASES)) {
  await page.evaluate((css) => { let s = document.getElementById('__perf_css'); if (!s) { s = document.createElement('style'); s.id = '__perf_css'; document.head.appendChild(s); } s.textContent = css; }, css);
  await page.waitForTimeout(2000);
  const procs = await procInfo(bcdp);
  const gpuPid = procs.find((p) => p.type === 'GPU')?.id;
  const csv = path.join(RESULTS, 'logs', `counters-attr-${name}.csv`);
  const sampler = startSampler([gpuPid], WIN, csv);
  const a = await procInfo(bcdp); const t0 = Date.now();
  await page.waitForTimeout(WIN * 1000);
  const b = await procInfo(bcdp);
  const rows = await sampler;
  const cpu = cpuDelta(a, b, (Date.now() - t0) / 1000);
  out.cases[name] = { rendererCpuPct: cpu.renderer, gpuProcCpuPct: cpu.GPU, chromeTotalCpuPct: cpu.totalChrome, gpu3dAvgPct: avg(rows, 'gpu3d_all'), countersCsv: path.relative(RESULTS, csv) };
  console.log(name.padEnd(24), JSON.stringify(out.cases[name]));
}
await browser.close();
save('attribution.json', out);
