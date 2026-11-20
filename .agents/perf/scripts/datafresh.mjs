// How long after opening the app until fresh server data has fully arrived (api::reload_inner)?
// The dashboard paints from the localStorage cache first; this measures the background sync that follows.
// Mobile network emulation (RTT 150 ms) + extra server time per API call (simulates Worker->Supabase hop).
// Records each /api request's start and end so the waterfall (sequential vs parallel) is visible.
import { launch, newProxyContext, proxyBase, proxyCtl, MOBILE, save, stamp, stats } from './lib.mjs';
const NET = { offline: false, latency: 150, downloadThroughput: (1638.4 * 1024) / 8, uploadThroughput: (675 * 1024) / 8 };
const browser = await launch({ headless: true });
const out = { at: stamp(), net: 'RTT 150 ms, 1.6 Mbps', runs: {} };
for (const serverMs of [0, 150]) {
  await proxyCtl(1000, 'delay', `?ms=${serverMs}`);
  const res = [];
  for (let i = 0; i < 5; i++) {
    const ctx = await newProxyContext(browser, { device: MOBILE });
    const page = await ctx.newPage();
    const cdp = await ctx.newCDPSession(page);
    await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(3000); // warm caches
    await cdp.send('Network.enable'); await cdp.send('Network.emulateNetworkConditions', NET);
    await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(8000);
    const w = await page.evaluate(() => {
      const nav = performance.getEntriesByType('navigation')[0];
      const api = performance.getEntriesByType('resource').filter((r) => r.name.includes('/api/'))
        .map((r) => ({ path: new URL(r.name).pathname, start: Math.round(r.startTime), end: Math.round(r.responseEnd) }));
      return { api, domInteractive: Math.round(nav.domInteractive) };
    });
    const data = w.api.filter((a) => /\/api\/(recurring\/sync|profile|transactions|recurring|loans)$/.test(a.path));
    const first = Math.min(...data.map((a) => a.start)), last = Math.max(...data.map((a) => a.end));
    const longest = Math.max(...data.map((a) => a.end - a.start));
    const overlapping = data.filter((a, k) => data.some((b, j) => j !== k && b.start < a.end && a.start < b.end)).length;
    res.push({ dataSyncMs: last - first, longestSingleMs: longest, dataCalls: data.length, overlappingCalls: overlapping, allApiDoneAt: Math.max(...w.api.map((a) => a.end)), waterfall: w.api });
    await ctx.close();
  }
  out.runs[`server+${serverMs}ms`] = { dataSyncMs: stats(res.map((r) => r.dataSyncMs)), longestSingleMs: stats(res.map((r) => r.longestSingleMs)), overlappingCalls: res.map((r) => r.overlappingCalls), allApiDoneAt: stats(res.map((r) => r.allApiDoneAt)), sample: res[0].waterfall };
  console.log(`server+${serverMs}ms`, 'data sync p50', out.runs[`server+${serverMs}ms`].dataSyncMs.p50, 'ms | longest single call p50', out.runs[`server+${serverMs}ms`].longestSingleMs.p50, '| overlapping calls', res.map((r) => r.overlappingCalls).join(','));
}
await proxyCtl(1000, 'delay', '?ms=0');
await browser.close();
save('datafresh.json', out);
