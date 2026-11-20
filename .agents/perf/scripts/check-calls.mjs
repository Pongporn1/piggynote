// API call regression check: AI down (mock 503) -> how many /api/ai/lines and /api/brain/refresh calls
// over 3 app opens + 3 minutes idle + 6 Settings visits?  Before fix: ai/lines 1/min + 1/open, brain/refresh 1/open, push/key 1/visit.
import { launch, newProxyContext, proxyBase, proxyCtl, MOBILE, save, stamp } from './lib.mjs';
const browser = await launch({ headless: true });
const ctx = await newProxyContext(browser, { device: MOBILE });
const page = await ctx.newPage();
await proxyCtl(1000, 'reset');
for (let i = 0; i < 3; i++) { await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(3000); }
await page.waitForTimeout(180000);
for (let i = 0; i < 6; i++) { await page.locator('.nav-btn').nth(4).click(); await page.waitForTimeout(1500); await page.locator('.nav-btn').nth(0).click(); await page.waitForTimeout(800); }
const s = await proxyCtl(1000, 'stats');
console.log(JSON.stringify(s.api));
save('check-calls.json', { at: stamp(), scenario: '3 opens + 3 min idle + 6 settings visits, AI down', api: s.api });
await browser.close();
