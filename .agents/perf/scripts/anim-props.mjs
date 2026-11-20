// What do the running infinite animations animate, and on what kind of element?
// transform/opacity on HTML elements can run on the compositor; on SVG children, or animating filter/box-shadow/etc,
// Chrome must repaint on the main thread every frame.
import { launch, newProxyContext, proxyBase, MOBILE, save, stamp } from './lib.mjs';
const browser = await launch({ headless: true });
const ctx = await newProxyContext(browser, { device: MOBILE });
const page = await ctx.newPage();
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(2000);
await page.goto(proxyBase(1000) + '/'); await page.waitForSelector('.balance-card'); await page.waitForTimeout(8000);
const r = await page.evaluate(() => {
  const res = { total: 0, onSvgChild: 0, onHtml: 0, props: {}, nonCompositable: 0, examples: [] };
  for (const a of document.getAnimations()) {
    if (a.playState !== 'running' || !a.effect || a.effect.getTiming().iterations !== Infinity) continue;
    res.total++;
    const el = a.effect.target;
    const svgChild = el instanceof SVGElement && !(el instanceof SVGSVGElement);
    svgChild ? res.onSvgChild++ : res.onHtml++;
    const props = new Set();
    for (const k of a.effect.getKeyframes()) for (const p of Object.keys(k)) if (!['offset', 'easing', 'composite', 'computedOffset'].includes(p)) props.add(p);
    const nonComp = svgChild || [...props].some((p) => !['transform', 'opacity', 'translate', 'rotate', 'scale'].includes(p));
    if (nonComp) res.nonCompositable++;
    for (const p of props) res.props[p] = (res.props[p] || 0) + 1;
    if (res.examples.length < 12 && nonComp) res.examples.push(`${a.animationName} on <${el.tagName.toLowerCase()} class="${(el.getAttribute('class') || '').slice(0, 30)}"> props=${[...props].join('+')}`);
  }
  return res;
});
console.log(JSON.stringify(r, null, 1));
save('anim-props.json', { at: stamp(), screen: 'Home 1,000 tx', ...r });
await browser.close();
