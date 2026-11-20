// Functional check of the sky: calm idle pause/resume, reduced motion, rain opacity .35, non-interactive, compositor audit.
import { launchSky, openHome, forceSky, audit, WEATHERS } from './skylib.mjs';
import { save, stamp } from './lib.mjs';

const label = process.argv[2] || 'before';
const browser = await launchSky(false);
const { page } = await openHome(browser);
const r = { at: stamp(), label, calm: {}, reduced: {}, attrs: null, audit: {} };
const runningSky = () => page.evaluate(() => { const s = document.querySelector('.bal-sky'); return document.getAnimations().filter((a) => a instanceof CSSAnimation && a.playState === 'running' && a.effect.getTiming().iterations === Infinity && s.contains(a.effect.target)).length; });
for (const w of WEATHERS) {
  await forceSky(page, { weather: w, time: 'day', theme: 'light' });
  await page.evaluate(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await page.waitForTimeout(1500);
  const a = await audit(page);
  r.audit[w] = { animations: a.sky, compositorOnly: a.sky.every((x) => !x.svgChild && x.props.every((p) => p === 'transform' || p === 'opacity')) };
  const awake = await runningSky();
  await page.waitForTimeout(9000);
  const idle = await runningSky();
  await page.evaluate(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await page.waitForTimeout(300);
  const back = await runningSky();
  r.calm[w] = { awake, idle, back, pass: idle === 0 && back === awake };
}
r.attrs = await page.evaluate(() => { const s = document.querySelector('.bal-sky'); const cs = getComputedStyle(s); return { ariaHidden: s.getAttribute('aria-hidden'), pointerEvents: cs.pointerEvents, zIndex: cs.zIndex }; });
await page.emulateMedia({ reducedMotion: 'reduce' });
for (const w of WEATHERS) {
  await forceSky(page, { weather: w, time: 'day', theme: 'light' });
  await page.evaluate(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })));
  await page.waitForTimeout(1500);
  const n = await runningSky();
  const op = await page.evaluate(() => ['r-far', 'r-mid'].map((c) => { const el = document.querySelector(`.bal-sky .${c}`); return el ? +getComputedStyle(el).opacity : null; }));
  r.reduced[w] = { running: n, rainOpacity: op, pass: n === 0 && (w !== 'rain' || op.every((x) => Math.abs(x - 0.35) < 0.01)) };
}
r.pass = { calm: Object.values(r.calm).every((x) => x.pass), reduced: Object.values(r.reduced).every((x) => x.pass), attrs: r.attrs.ariaHidden === 'true' && r.attrs.pointerEvents === 'none' && r.attrs.zIndex === '0', compositorOnly: Object.values(r.audit).every((x) => x.compositorOnly) };
save(`sky/sky-check-${label}.json`, r);
console.log(label, JSON.stringify(r.pass), JSON.stringify(Object.fromEntries(Object.entries(r.calm).map(([k, v]) => [k, `${v.awake}/${v.idle}/${v.back}`]))));
await browser.close();
