// Screenshot matrix of the balance card sky: 4 weather x 4 time x 2 theme, frozen at t=2300ms.
// usage: node sky-shots.mjs before|after   (after also diffs every pair against before)
import { launchSky, openHome, forceSky, freezeAt, freezeOthers, diffPng, COMBOS, SKY } from './skylib.mjs';
import { save, stamp } from './lib.mjs';
import fs from 'node:fs';
import path from 'node:path';

const label = process.argv[2] || 'before';
const SHOTS = path.join(SKY, 'shots');
const browser = await launchSky(false);
const { page } = await openHome(browser);
await freezeOthers(page);
const rects = () => page.evaluate(() => {
  const sky = document.querySelector('.bal-sky').getBoundingClientRect();
  const rel = (el) => { if (!el) return null; const r = el.getBoundingClientRect(); return { x: +(r.x - sky.x).toFixed(1), y: +(r.y - sky.y).toFixed(1), w: +r.width.toFixed(1), h: +r.height.toFixed(1) }; };
  const cloud = (n) => { const el = document.querySelector(`.bal-sky .clouds.${n}`); if (!el) return null; return rel(el instanceof SVGGElement ? el : el.querySelector('g[filter]')); };
  return { orb: rel(document.querySelector('.sky-orb')), bow: rel(document.querySelector('.sky-bow')), stars: rel(document.querySelector('.sky-stars')), far: cloud('far'), bank: cloud('bank'), near: cloud('near') };
});
const out = { at: stamp(), label, day: new Date().toISOString().slice(0, 10), shots: {} };
async function shoot(c, file) {
  await forceSky(page, c);
  await page.waitForTimeout(1500);
  await freezeAt(page, 2300);
  await page.waitForTimeout(200);
  await page.locator('.balance-card').screenshot({ path: file, animations: 'allow', caret: 'hide' });
  const r = await rects();
  await page.evaluate(() => { for (const a of document.getAnimations()) try { a.play(); } catch (e) {} });
  await freezeOthers(page);
  return r;
}
for (const c of COMBOS) {
  const file = path.join(SHOTS, `sky-${label}-${c.key}.png`);
  out.shots[c.key] = { file: path.relative(SKY, file), rects: await shoot(c, file) };
}
// noise floor: shoot the first combo again
const nf = path.join(SHOTS, `sky-${label}-noise.png`);
await shoot(COMBOS[0], nf);
const dpage = await browser.newPage();
out.noiseFloor = await diffPng(dpage, path.join(SHOTS, `sky-${label}-${COMBOS[0].key}.png`), nf, null);
save(`sky/sky-shots-${label}.json`, out);
console.log(label, 'shots', Object.keys(out.shots).length, 'noise', JSON.stringify(out.noiseFloor));

if (label === 'after') {
  const before = JSON.parse(fs.readFileSync(path.join(SKY, 'sky-shots-before.json')));
  const res = { at: stamp(), sameDay: before.day === out.day, noiseFloorBefore: before.noiseFloor, noiseFloorAfter: out.noiseFloor, pairs: {} };
  for (const c of COMBOS) {
    const d = await diffPng(dpage, path.join(SHOTS, `sky-before-${c.key}.png`), path.join(SHOTS, `sky-after-${c.key}.png`), path.join(SHOTS, `sky-diff-${c.key}.png`));
    let rectMax = 0; const rectBad = [];
    for (const k of ['orb', 'bow', 'stars', 'far', 'bank', 'near']) {
      const a = before.shots[c.key].rects[k], b = out.shots[c.key].rects[k];
      if (!a || !b) continue;
      const m = Math.max(...['x', 'y', 'w', 'h'].map((p) => Math.abs(a[p] - b[p])));
      if (m > rectMax) rectMax = m;
      if (m > 4) rectBad.push(`${k}:${m.toFixed(1)}`);
    }
    res.pairs[c.key] = { ...d, rectMaxDeltaPx: +rectMax.toFixed(1), rectOver4: rectBad };
  }
  save('sky/sky-shots-diff.json', res);
  const worst = Object.entries(res.pairs).sort((a, b) => b[1].diffPct - a[1].diffPct).slice(0, 6).map(([k, v]) => `${k}=${v.diffPct}%/rect${v.rectMaxDeltaPx}`);
  console.log('worst diffs:', worst.join('  '));
}
await browser.close();
