// Shared helpers for the sky-card-upgrade measurements (test browser only; never touches app source or real services).
import { chromium } from '../tools/node_modules/playwright-core/index.mjs';
import { CHROME, newProxyContext, proxyBase, MOBILE, RESULTS } from './lib.mjs';
import fs from 'node:fs';
import path from 'node:path';

export const WEATHERS = ['clear', 'cloudy', 'rain', 'rainbow'];
export const TIMES = ['dawn', 'day', 'dusk', 'night'];
export const THEMES = ['light', 'dark'];
export const COMBOS = WEATHERS.flatMap((weather) => TIMES.flatMap((time) => THEMES.map((theme) => ({ weather, time, theme, key: `${weather}-${time}-${theme}` }))));
export const SKY = path.join(RESULTS, 'sky');
for (const d of [SKY, path.join(SKY, 'shots'), path.join(SKY, 'logs')]) fs.mkdirSync(d, { recursive: true });

export const LAUNCH_ARGS = ['--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding', '--disable-background-timer-throttling', '--disable-features=CalculateNativeWinOcclusion'];
export const launchSky = (headless = false) => chromium.launch({ executablePath: CHROME, headless, args: ['--no-first-run', '--no-default-browser-check', '--disable-extensions', '--disable-background-networking', ...LAUNCH_ARGS] });

/** Open the app (mock data, 50 tx) twice so the SW is warm; returns { ctx, page } on Home. */
export async function openHome(browser, { colorScheme = 'light' } = {}) {
  const ctx = await newProxyContext(browser, { device: MOBILE });
  const page = await ctx.newPage();
  await page.emulateMedia({ colorScheme });
  for (let i = 0; i < 2; i++) { await page.goto(proxyBase(50) + '/'); await page.waitForSelector('.balance-card .bal-sky', { timeout: 60000 }); }
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(3000);
  return { ctx, page };
}

/** Force weather/time/theme on the sky (re-applied if the app re-renders the class). */
export async function forceSky(page, { weather, time, theme }) {
  if (theme) await page.emulateMedia({ colorScheme: theme });
  await page.waitForSelector('.bal-sky', { timeout: 30000 });
  await page.evaluate(({ weather, time, theme }) => {
    if (theme) document.documentElement.setAttribute('data-theme', theme);
    const want = `bal-sky w-${weather} t-${time}`;
    const el = document.querySelector('.bal-sky');
    window.__skyWant = want;
    el.className = want;
    if (!window.__skyMo) {
      window.__skyMo = new MutationObserver(() => { const s = document.querySelector('.bal-sky'); if (s && s.className !== window.__skyWant) s.className = window.__skyWant; });
      window.__skyMo.observe(document.body, { subtree: true, attributes: true, attributeFilter: ['class'], childList: true });
    }
  }, { weather, time, theme });
}

/** Pause animations/transitions outside the sky (and the sky itself with pauseSky). */
export async function freezeOthers(page, { pauseSky = false } = {}) {
  await page.evaluate((pauseSky) => {
    let s = document.getElementById('__freeze');
    if (!s) { s = document.createElement('style'); s.id = '__freeze'; document.head.appendChild(s); }
    s.textContent = `*:not(.bal-sky):not(.bal-sky *), *:not(.bal-sky *)::before, *:not(.bal-sky *)::after { animation-play-state: paused !important; transition: none !important; }`
      + (pauseSky ? ` .bal-sky, .bal-sky *, .bal-sky *::before, .bal-sky *::after { animation-play-state: paused !important; }` : '');
    // the app's idle controller calls play() on wake, which overrides CSS play-state → re-pause outside the sky every 250 ms
    window.__pauseSky = pauseSky;
    if (!window.__freezeT) window.__freezeT = setInterval(() => {
      const sky = document.querySelector('.bal-sky');
      for (const a of document.getAnimations()) {
        const el = a.effect && a.effect.target;
        const inSky = el && sky && sky.contains(el);
        if (a.playState === 'running' && (!inSky || window.__pauseSky)) a.pause();
      }
    }, 250);
  }, pauseSky);
  // sky animations paused by a previous "static" window must run again
  if (!pauseSky) await page.evaluate(() => { const sky = document.querySelector('.bal-sky'); for (const a of document.getAnimations()) { const el = a.effect && a.effect.target; if (a.playState === 'paused' && el && sky.contains(el)) a.play(); } });
}

/** Keep the app's idle-pause (window.piggyCalm) awake: pointerdown on document every 5 s. */
export async function keepAwake(page) {
  await page.evaluate(() => { if (!window.__awake) window.__awake = setInterval(() => document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })), 5000); document.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); });
}

/** Freeze every animation at time t (ms) for deterministic screenshots. */
export async function freezeAt(page, t) {
  await page.evaluate((t) => { for (const a of document.getAnimations()) { try { a.pause(); a.currentTime = t; } catch (e) {} } }, t);
}

/** Running infinite animations inside the sky, with their target and keyframe props. */
export async function audit(page) {
  return page.evaluate(() => {
    const sky = document.querySelector('.bal-sky');
    const out = { sky: [], outsideRunning: 0 };
    for (const a of document.getAnimations()) {
      const e = a.effect; if (!e || a.playState !== 'running') continue;
      const tm = e.getTiming();
      const el = e.target;
      const inSky = el && sky && sky.contains(el);
      if (!inSky) { if (tm.iterations === Infinity) out.outsideRunning++; continue; }
      if (tm.iterations !== Infinity || !(a instanceof CSSAnimation)) continue;
      const props = new Set();
      for (const k of e.getKeyframes()) for (const p of Object.keys(k)) if (!['offset', 'easing', 'composite', 'computedOffset'].includes(p)) props.add(p);
      out.sky.push({ name: a.animationName, tag: el.tagName.toLowerCase(), cls: (el.getAttribute('class') || '').slice(0, 40), pseudo: e.pseudoElement || null,
        svgChild: el instanceof SVGElement && !(el instanceof SVGSVGElement), props: [...props],
        duration: tm.duration, delay: tm.delay, direction: tm.direction, easing: tm.easing });
    }
    return out;
  });
}

/** Main-thread paint stats from a Chrome trace. */
export function paintStats(traceFile, seconds) {
  const raw = JSON.parse(fs.readFileSync(traceFile));
  const ev = raw.traceEvents || raw;
  const names = {};
  for (const e of ev) if (e.ph === 'M' && e.name === 'thread_name') names[`${e.pid}:${e.tid}`] = e.args.name;
  let paintMs = 0, paintN = 0, rasterMs = 0, frames = 0;
  for (const e of ev) {
    const th = names[`${e.pid}:${e.tid}`] || '';
    if (e.ph === 'X' && e.dur && th === 'CrRendererMain' && e.name === 'Paint') { paintMs += e.dur / 1000; paintN++; }
    if (e.ph === 'X' && e.dur && /Raster|CompositorTileWorker/.test(th) && /RasterTask/.test(e.name)) rasterMs += e.dur / 1000;
    if ((e.name === 'DrawFrame' || e.name === 'Graphics.Pipeline.DrawFrame') && (e.ph === 'I' || e.ph === 'X' || e.ph === 'b' || e.ph === 'n')) frames++;
  }
  return { paintMs: +paintMs.toFixed(1), paintN, rasterMsPerS: +(rasterMs / seconds).toFixed(2), drawFramesPerS: +(frames / seconds).toFixed(1), paintMsPerFrame: frames ? +(paintMs / frames).toFixed(3) : +(paintMs / Math.max(1, paintN)).toFixed(3) };
}

/** Pixel diff of two PNG files inside a headless Chrome page (no npm deps). */
export async function diffPng(page, a, b, outFile, threshold = 8) {
  const A = fs.readFileSync(a).toString('base64'), B = fs.readFileSync(b).toString('base64');
  const r = await page.evaluate(async ({ A, B, threshold }) => {
    const load = async (s) => createImageBitmap(await (await fetch('data:image/png;base64,' + s)).blob());
    const [ia, ib] = await Promise.all([load(A), load(B)]);
    const w = Math.min(ia.width, ib.width), h = Math.min(ia.height, ib.height);
    const get = (img) => { const c = new OffscreenCanvas(w, h); const x = c.getContext('2d'); x.drawImage(img, 0, 0); return x.getImageData(0, 0, w, h); };
    const da = get(ia).data, db = get(ib).data;
    const oc = new OffscreenCanvas(w, h); const ox = oc.getContext('2d'); const od = ox.createImageData(w, h);
    let diff = 0, sum = 0, maxD = 0;
    for (let i = 0; i < da.length; i += 4) {
      let m = 0; for (let k = 0; k < 4; k++) { const d = Math.abs(da[i + k] - db[i + k]); sum += d; if (d > m) m = d; }
      if (m > maxD) maxD = m;
      const bad = m > threshold; if (bad) diff++;
      od.data[i] = bad ? 255 : da[i] * 0.3; od.data[i + 1] = bad ? 0 : da[i + 1] * 0.3; od.data[i + 2] = bad ? 0 : da[i + 2] * 0.3; od.data[i + 3] = 255;
    }
    ox.putImageData(od, 0, 0);
    const blob = await oc.convertToBlob({ type: 'image/png' });
    const buf = new Uint8Array(await blob.arrayBuffer()); let bin = ''; for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode(...buf.subarray(i, i + 0x8000));
    return { w, h, sizeMatch: ia.width === ib.width && ia.height === ib.height, diffPx: diff, diffPct: +((diff / (w * h)) * 100).toFixed(3), meanAbs: +(sum / da.length).toFixed(3), maxDelta: maxD, png: btoa(bin) };
  }, { A, B, threshold });
  if (outFile) fs.writeFileSync(outFile, Buffer.from(r.png, 'base64'));
  delete r.png;
  return r;
}
