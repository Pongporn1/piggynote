// Quick cold-open measurement (same mobile profile as baseline.mjs): CPU 4x + Slow 4G, 1,000 tx, 5 runs.
import { launch, newProxyContext, proxyBase, VITALS_INIT, readVitals, MOBILE, save, stamp, stats } from './lib.mjs';
const RUNS = Number(process.env.RUNS || 5);
const NET = { offline: false, latency: 150, downloadThroughput: (1638.4 * 1024) / 8, uploadThroughput: (675 * 1024) / 8 };
const READY = () => { const t = () => { if (document.querySelector('.balance-card')) { window.__ready = performance.now(); return; } requestAnimationFrame(t); }; requestAnimationFrame(t); };
const browser = await launch();
const runs = [];
for (let i = 0; i < RUNS; i++) {
  const ctx = await newProxyContext(browser, { device: MOBILE });
  await ctx.addInitScript(VITALS_INIT); await ctx.addInitScript(READY);
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  await cdp.send('Network.enable'); await cdp.send('Network.emulateNetworkConditions', NET);
  await page.goto(proxyBase(1000) + '/', { waitUntil: 'load', timeout: 120000 });
  await page.waitForSelector('.balance-card', { timeout: 120000 });
  await page.waitForTimeout(4000);
  const v = await readVitals(page);
  const wasm = v.assets.find((a) => /wasm/.test(a.name));
  runs.push({ fcp: v.fcp, lcp: v.lcp, ready: Math.round(await page.evaluate(() => window.__ready)), tbt: v.tbt, wasmMs: wasm?.ms, wasmKb: wasm?.kb });
  await ctx.close();
}
await browser.close();
const s = (k) => stats(runs.map((r) => r[k]));
const out = { at: stamp(), runs, fcp: s('fcp'), lcp: s('lcp'), ready: s('ready'), tbt: s('tbt'), wasmMs: s('wasmMs'), wasmKb: s('wasmKb') };
save('cold-mobile.json', out);
console.log(JSON.stringify({ fcp: out.fcp.p50, lcp: out.lcp.p50, lcpP95: out.lcp.p95, ready: out.ready.p50, tbt: out.tbt.p50, wasmMs: out.wasmMs.p50, wasmKb: out.wasmKb.p50 }));
