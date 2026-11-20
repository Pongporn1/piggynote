// Per-tab inventory of things that cost GPU/compositor time while idle:
// running Web Animations (CSS animations), infinite ones, SVG #wob filter instances, backdrop-filter elements, compositor layers.
import { launch, newProxyContext, proxyBase, DESKTOP, RESULTS, save, stamp } from './lib.mjs';
import path from 'node:path';

const browser = await launch();
const context = await newProxyContext(browser, { device: DESKTOP });
const page = await context.newPage();
const cdp = await context.newCDPSession(page);
let layers = 0;
cdp.on('LayerTree.layerTreeDidChange', (e) => { if (e.layers) layers = e.layers.length; });
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(7000);
await cdp.send('LayerTree.enable');
const NAV = { home: 0, stats: 1, add: 2, history: 3, settings: 4 };
const out = { at: stamp(), tabs: {} };
for (const [tab, i] of Object.entries(NAV)) {
  await page.locator('.nav-btn').nth(i).click();
  await page.waitForTimeout(3000);
  await page.mouse.wheel(0, 10); await page.waitForTimeout(500); await page.mouse.wheel(0, -10); await page.waitForTimeout(800);
  const inv = await page.evaluate(() => {
    const anims = document.getAnimations();
    const running = anims.filter((a) => a.playState === 'running');
    const infinite = running.filter((a) => a.effect && a.effect.getTiming().iterations === Infinity);
    const byName = {};
    for (const a of infinite) { const n = a.animationName || a.id || 'anim'; byName[n] = (byName[n] || 0) + 1; }
    const all = [...document.querySelectorAll('*')];
    const backdrop = all.filter((el) => { const s = getComputedStyle(el); return s.backdropFilter && s.backdropFilter !== 'none'; }).length;
    const cssFilter = all.filter((el) => { const s = getComputedStyle(el); return s.filter && s.filter !== 'none'; }).length;
    return {
      domNodes: all.length,
      runningAnimations: running.length, infiniteAnimations: infinite.length,
      topInfinite: Object.entries(byName).sort((a, b) => b[1] - a[1]).slice(0, 8),
      wobFilteredIcons: document.querySelectorAll('[filter="url(#wob)"]').length,
      backdropFilterEls: backdrop, cssFilterEls: cssFilter,
      svgCount: document.querySelectorAll('svg').length,
    };
  });
  inv.compositorLayers = layers;
  out.tabs[tab] = inv;
  await page.screenshot({ path: path.join(RESULTS, 'screens', `tab-${tab}-desktop.png`) });
  console.log(tab, JSON.stringify(inv));
}
await browser.close();
save('inventory.json', out);
