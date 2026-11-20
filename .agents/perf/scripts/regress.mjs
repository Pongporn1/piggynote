// Regression sweep for a new build: every tab + every sub-page from the shortcut menu + tx modal + chat open/close,
// in light and dark, 1,000 tx. Collects page errors / Rust panics, screenshots each screen,
// downloads the JSON backup and validates it, and checks that the RUM beacon arrives.
import { launch, newProxyContext, proxyBase, proxyCtl, MOBILE, RESULTS, save, stamp } from './lib.mjs';
import path from 'node:path';
import fs from 'node:fs';

const OUT = path.join(RESULTS, 'screens', 'regress');
fs.mkdirSync(OUT, { recursive: true });
const browser = await launch();
const report = { at: stamp(), themes: {} };
for (const theme of ['light', 'dark']) {
  const ctx = await newProxyContext(browser, { device: MOBILE });
  const page = await ctx.newPage();
  await page.emulateMedia({ colorScheme: theme });
  const errors = [];
  page.on('pageerror', (e) => errors.push('pageerror: ' + String(e).slice(0, 200)));
  page.on('console', (m) => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push('console: ' + m.text().slice(0, 200)); });
  await proxyCtl(1000, 'reset');
  for (let i = 0; i < 2; i++) { await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card', { timeout: 60000 }); }
  await page.waitForTimeout(2500);
  const visited = [];
  const shot = async (name) => { await page.waitForTimeout(900); await page.screenshot({ path: path.join(OUT, `${theme}-${name}.png`) }); visited.push(name); };
  const nav = async (i) => { await page.locator('.nav-btn').nth(i).click(); };
  await shot('home');
  for (const [i, n] of [[1, 'stats'], [2, 'add'], [3, 'history'], [4, 'settings']]) { await nav(i); await shot(n); }
  // sub pages from the shortcut grid on Home
  const subs = ['scan', 'loans', 'recurring', 'savings', 'wishlist', 'discipline'];
  for (let k = 0; k < subs.length; k++) {
    await nav(0); await page.waitForTimeout(500);
    await page.locator('.quick .quick-btn').nth(k).click();
    await shot(subs[k]);
  }
  // transaction detail modal
  await nav(3); await page.waitForTimeout(500);
  await page.locator('button.tx').first().click();
  await page.waitForSelector('.modal-back', { timeout: 5000 });
  await shot('tx-modal');
  await page.mouse.click(5, 5);
  // chat open / close
  await nav(0); await page.waitForTimeout(500);
  const fab = page.locator('.ask-fab');
  let chat = 'no fab';
  if (await fab.count()) {
    await fab.first().click();
    await page.waitForSelector('.chat-back', { timeout: 8000 });
    await shot('chat');
    await page.locator('.chat-back').first().click();
    chat = 'ok';
  }
  // JSON backup download (settings)
  await nav(4); await page.waitForTimeout(800);
  let backup = null;
  try {
    const [dl] = await Promise.all([
      page.waitForEvent('download', { timeout: 10000 }),
      page.getByText(/สำรองข้อมูลทั้งหมด|Back up everything/).click(),
    ]);
    const file = path.join(OUT, `${theme}-backup.json`);
    await dl.saveAs(file);
    const j = JSON.parse(fs.readFileSync(file, 'utf8'));
    backup = { app: j.app, format: j.format, txs: j.transactions?.length, recurring: j.recurring?.length, loans: j.loans?.length, hasProfile: !!j.profile, exported_at: j.exported_at };
  } catch (e) { backup = { error: String(e).slice(0, 200) }; }
  // RUM beacon: hide the page -> sendBeacon
  await page.evaluate(() => { Object.defineProperty(document, 'visibilityState', { value: 'hidden', configurable: true }); document.dispatchEvent(new Event('visibilitychange')); });
  await page.waitForTimeout(1500);
  const st = await proxyCtl(1000, 'stats');
  let rum = null;
  try { rum = JSON.parse(st.lastRum || 'null'); } catch (e) { rum = { parseError: true }; }
  report.themes[theme] = { visited, errors, chat, backup, rum, unmocked: st.unmocked };
  console.log(theme, 'screens', visited.length, 'errors', errors.length, 'chat', chat, 'backup', JSON.stringify(backup), 'rum', rum ? JSON.stringify({ page: rum.page, fcp: Math.round(rum.fcp), lcp: Math.round(rum.lcp), boot: Math.round(rum.boot), v: rum.v, errs: rum.errors?.length }) : 'none', 'unmocked', JSON.stringify(st.unmocked));
  await ctx.close();
}
await browser.close();
save('regress.json', report);
