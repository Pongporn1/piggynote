// Screenshot of the HTML boot screen only (wasm request blocked so the app never replaces it), light + dark.
import { chromium } from '../tools/node_modules/playwright-core/index.mjs';
import { CHROME, MOBILE, RESULTS } from './lib.mjs';
import path from 'node:path';
import fs from 'node:fs';
const html = fs.readFileSync(path.resolve(RESULTS, '../../../frontend/dist/index.html'), 'utf8');
const css = fs.readdirSync(path.resolve(RESULTS, '../../../frontend/dist')).find((f) => /^style-.*\.css$/.test(f));
const cssText = fs.readFileSync(path.resolve(RESULTS, '../../../frontend/dist', css), 'utf8');
const browser = await chromium.launch({ executablePath: CHROME, headless: true });
for (const theme of ['dark', 'light']) {
  const ctx = await browser.newContext({ ...MOBILE, colorScheme: theme });
  await ctx.route('**/*', (r) => {
    const u = r.request().url();
    if (u.endsWith('/')) return r.fulfill({ contentType: 'text/html', body: html });
    if (u.includes(css)) return r.fulfill({ contentType: 'text/css', body: cssText });
    return r.abort(); // wasm/js/fonts blocked -> boot screen stays
  });
  const page = await ctx.newPage();
  await page.goto('http://boot.test/');
  await page.waitForTimeout(800);
  await page.screenshot({ path: path.join(RESULTS, 'screens', `boot-${theme}.png`) });
  await ctx.close();
}
await browser.close();
console.log('ok');
