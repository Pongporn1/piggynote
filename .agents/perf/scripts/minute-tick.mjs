// Cost of the 60-second clock tick (app.rs interval -> st.clock -> brain Memo + lines watcher + re-render).
// Mobile profile (CPU 4x), animations paused via test-only CSS so the tick is the only main-thread work.
// Samples CDP ScriptDuration/TaskDuration every 250 ms for 130 s and records long tasks.
import { launch, newProxyContext, proxyBase, proxyCtl, VITALS_INIT, MOBILE, save, stamp } from './lib.mjs';
const browser = await launch();
const out = { at: stamp(), cpuThrottle: 4, runs: {} };
for (const n of [1000, 5000]) {
  const ctx = await newProxyContext(browser, { device: MOBILE });
  await ctx.addInitScript(VITALS_INIT);
  const page = await ctx.newPage();
  const cdp = await ctx.newCDPSession(page);
  await cdp.send('Performance.enable');
  await page.goto(proxyBase(n) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
  await cdp.send('Emulation.setCPUThrottlingRate', { rate: 4 });
  await page.goto(proxyBase(n) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(8000);
  await page.addStyleTag({ content: '*, *::before, *::after { animation-play-state: paused !important; }' });
  await page.waitForTimeout(1500);
  await page.evaluate(() => { window.__v.longTasks = []; });
  const api0 = await proxyCtl(n, 'stats');
  const samples = [];
  const t0 = Date.now();
  let prev = null;
  while (Date.now() - t0 < 130000) {
    const { metrics } = await cdp.send('Performance.getMetrics');
    const m = Object.fromEntries(metrics.map((x) => [x.name, x.value]));
    if (prev) samples.push({ t: +((Date.now() - t0) / 1000).toFixed(2), scriptMs: +((m.ScriptDuration - prev.ScriptDuration) * 1000).toFixed(1), taskMs: +((m.TaskDuration - prev.TaskDuration) * 1000).toFixed(1) });
    prev = m;
    await page.waitForTimeout(250);
  }
  const lt = await page.evaluate(() => window.__v.longTasks.slice());
  const api1 = await proxyCtl(n, 'stats');
  const api = {}; for (const [k, v] of Object.entries(api1.api)) { const d = v - (api0.api[k] || 0); if (d) api[k] = d; }
  // spikes: 250 ms buckets with > 40 ms of main-thread task time
  const spikes = samples.filter((s) => s.taskMs > 40);
  const baseline = samples.filter((s) => s.taskMs <= 40);
  const avgIdle = baseline.reduce((a, s) => a + s.taskMs, 0) / (baseline.length || 1);
  out.runs[n] = { spikes, longTasks: lt, apiCallsIn130s: api, idleBucketAvgTaskMs: +avgIdle.toFixed(2), samples };
  console.log(n, 'spikes (t, taskMs):', JSON.stringify(spikes.map((s) => [s.t, s.taskMs])), '| long tasks', JSON.stringify(lt), '| api', JSON.stringify(api));
  await ctx.close();
}
await browser.close();
save('minute-tick.json', out);
