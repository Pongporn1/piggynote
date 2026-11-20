// Smoke check: does the mocked app reach the home dashboard, and which /api calls does it make?
import { launch, newAppContext, makeData, VITALS_INIT, readVitals, BASE, RESULTS, save, stamp } from './lib.mjs';
import path from 'node:path';

const browser = await launch();
const out = { at: stamp(), runs: [] };
for (const n of [50, 5000]) {
  const { context, stats } = await newAppContext(browser, { data: makeData(n) });
  await context.addInitScript(VITALS_INIT);
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(String(e)));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
  const t0 = Date.now();
  await page.goto(BASE + '/', { waitUntil: 'load' });
  await page.waitForSelector('.balance-card', { timeout: 30000 });
  const readyMs = Date.now() - t0;
  await page.waitForTimeout(3000);
  await page.screenshot({ path: path.join(RESULTS, 'screens', `smoke-home-${n}.png`) });
  const navCount = await page.locator('.nav-btn').count();
  out.runs.push({ n, readyMs, navCount, api: stats.api, unmocked: stats.unmocked, supa: stats.supa, errors, vitals: await readVitals(page) });
  await context.close();
}
await browser.close();
console.log(JSON.stringify(out.runs.map((r) => ({ n: r.n, readyMs: r.readyMs, navCount: r.navCount, api: r.api, unmocked: r.unmocked, errors: r.errors.slice(0, 5) })), null, 1));
save('smoke.json', out);
