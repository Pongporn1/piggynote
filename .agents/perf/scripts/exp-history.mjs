// Experiment (test browser only, no source change): which CSS change makes History cheaper on a slow CPU?
import { launch, newProxyContext, proxyBase, VITALS_INIT, MOBILE, save, stamp, stats } from './lib.mjs';
const FRAME_INIT = () => { window.__f = { on: false, d: [], last: 0 }; const loop = (t) => { const f = window.__f; if (f.on && f.last) f.d.push(t - f.last); f.last = t; requestAnimationFrame(loop); }; requestAnimationFrame(loop); };
const CASES = {
  A_baseline: '',
  B_no_wob_in_rows: 'button.tx [filter="url(#wob)"] { filter: none !important; }',
  C_content_visibility_rows: 'button.tx { content-visibility: auto; contain-intrinsic-size: auto 64px; }',
  D_pause_infinite_anims: '*, *::before, *::after { animation-play-state: paused !important; }',
  E_B_plus_C: 'button.tx [filter="url(#wob)"] { filter: none !important; } button.tx { content-visibility: auto; contain-intrinsic-size: auto 64px; }',
  F_all: 'button.tx [filter="url(#wob)"] { filter: none !important; } button.tx { content-visibility: auto; contain-intrinsic-size: auto 64px; } *, *::before, *::after { animation-play-state: paused !important; }',
};
const browser = await launch();
const out = { at: stamp(), cpu: 4, dataset: 5000, cases: {} };
for (const [name, css] of Object.entries(CASES)) {
  const ctx = await newProxyContext(browser, { device: MOBILE });
  await ctx.addInitScript(VITALS_INIT); await ctx.addInitScript(FRAME_INIT);
  await ctx.addInitScript((css) => { addEventListener('DOMContentLoaded', () => { const s = document.createElement('style'); s.textContent = css; document.head.appendChild(s); }); }, css);
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await page.goto(proxyBase(5000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  await page.goto(proxyBase(5000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(6000);
  const lat = [];
  for (let i = 0; i < 6; i++) {
    await page.locator('.nav-btn').nth(0).click(); await page.waitForTimeout(800);
    await page.evaluate(() => { window.__v.events = []; });
    await page.locator('.nav-btn').nth(3).click(); await page.waitForTimeout(1200);
    const ev = await page.evaluate(() => window.__v.events.slice());
    lat.push(ev.length ? Math.max(...ev.map((e) => e[1])) : 0);
  }
  await page.mouse.move(195, 420);
  await page.evaluate(() => { window.__f.d = []; window.__f.last = 0; window.__f.on = true; });
  for (let k = 0; k < 2; k++) { for (let i = 0; i < 30; i++) { await page.mouse.wheel(0, 120); await page.waitForTimeout(40); } for (let i = 0; i < 30; i++) { await page.mouse.wheel(0, -120); await page.waitForTimeout(40); } }
  const d = await page.evaluate(() => { window.__f.on = false; return window.__f.d.slice(); });
  const total = d.reduce((a, b) => a + b, 0);
  const s = stats(d);
  out.cases[name] = { scrollFps: +((d.length / total) * 1000).toFixed(1), frameP95: +s.p95.toFixed(1), jank33: d.filter((x) => x > 33.4).length, toHistoryMs: stats(lat) };
  console.log(name.padEnd(28), JSON.stringify(out.cases[name]));
  await ctx.close();
}
await browser.close();
save('exp-history.json', out);
