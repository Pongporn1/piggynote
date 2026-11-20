# Design Document: sky-card-upgrade

## Overview

The balance-card sky repaints on the main thread every frame because three animations run on things the compositor cannot move by itself:

| Animation | Today | Why it repaints |
|---|---|---|
| Sun glow `sky-glow` | `box-shadow` keyframes on `span.sky-orb` | `box-shadow` is a paint property |
| Cloud sway `cloud-sway` / `cloud-sway-s` | `transform` on `<g class="clouds …">` inside one inline SVG, each `<g>` under `filter="url(#sky-soft)"` | SVG children are not composited; the blurred group is re-filtered and re-rastered each frame |
| Rain fall `rain-fall` | `transform` on `<g class="fall">` inside the same SVG, under `mask="url(#sky-rainmask)"` and `rotate(12 200 100)` | Same: SVG children, whole SVG re-rasters |

The design moves every moving part onto an HTML element that animates only `transform` or `opacity`. Each blurred cloud layer and each rain layer gets its own small SVG inside an HTML wrapper. The blur filter stays inside the SVG, so Chrome rasterizes each layer once and the compositor moves the wrapper. The SVG rain mask becomes a CSS `mask-image` on a static wrapper. The sun glow moves to a `::before` layer that animates `transform: scale()`.

Nothing else changes: same colours (all CSS custom properties untouched, including the duplicated `prefers-color-scheme: dark` block), same geometry (same `viewBox="0 0 400 200"` and `preserveAspectRatio="xMidYMin slice"` per layer), same motion distances in viewBox units, same durations, delays, easings and directions, same Calm_Controller (`window.piggyCalm` in `frontend/index.html`) and same reduced-motion media query.

One unit detail matters for "same motion". Today `cloud-sway` (`±16px`), `cloud-sway-s` (`±8px`) and `rain-fall` (`200px`) run on SVG `<g>` elements, where CSS `px` in a transform means SVG user units (viewBox units). On an HTML wrapper the same keyframes would mean CSS px, which differs whenever one viewBox unit is not exactly 1 CSS px (the card is rarely exactly 400 × 200). So the new keyframes are written in `%` of a wrapper whose size is a known number of viewBox units (see "Viewbox units under `xMidYMin slice`").

The design also adds four measurement scripts under `.agents/perf/scripts` (screenshot matrix with pixel diff, sky-only cost recording, functional check, summary), so the before/after look and cost can be shown to the User before any deployment.

### Verified facts the design relies on

- `frontend/src/sky.rs`: `scene()` builds one SVG string (rain group first, then far, bank, near clouds) that `Sky` injects with `inner_html` into `span.sky-art`. `scene()` is cached in a `thread_local!`.
- `frontend/style.css` lines ~3059–3190 hold all sky rules. `.bal-sky > span { position: absolute; display: block; }` positions the direct children.
- Every `--orb-glow` value has the same RGB as its `--orb` (day `#ffd65c` / `rgba(255,214,92,.55)`, dawn `#ffb27a` / `rgba(255,178,122,.5)`, dusk `#ff9e6b` / `rgba(255,158,107,.5)`, night `#fff4c9` / `rgba(255,244,201,.45)`). Dark theme does not override either.
- `window.piggyCalm` pauses `document.getAnimations()` entries with `iterations === Infinity` whose target is not inside `KEEP`. Pseudo-element animations report the originating element (`span.sky-orb`) as target, so the new `::before` glow and the new wrappers are covered with no change.
- The harness (`lib.mjs`, `reslib.mjs`, `mockserver.mjs` on 8791–8793, perf Worker `wrangler.perf.toml` on 8790 serving `frontend/dist`) already provides `newProxyContext`, `proxyBase`, `procInfo`, `cpuDelta`, `startSampler` (per-PID GPU 3D %, GPU memory, CPU performance %), and `playwright-core` only. There is no image library in `.agents/perf/tools`.
- The frontend crate has no property-testing dependency. Existing tests generate inputs with loops over the in-file `rnd()` (for example `(0..500).all(...)`).

## Architecture

### DOM structure after the change

```mermaid
graph TD
  S["div.bal-sky.w-*.t-* (aria-hidden, pointer-events none, overflow hidden)"]
  S --> BOW["span.sky-bow (opacity + transform entrance)"]
  S --> ST["span.sky-stars (opacity twinkle, unchanged)"]
  S --> ORB["span.sky-orb (static disc)"]
  ORB --> GL["::before glow (transform: scale pulse)"]
  ORB --> CR["::after crescent (night only, unchanged)"]
  S --> FL["span.sky-flash (opacity, unchanged)"]
  S --> ART["span.sky-art (container-type: size)"]
  ART --> RAIN["span.sky-rain (static, CSS mask-image, clipped)"]
  RAIN --> TILT["span.sky-tilt (static rotate 12deg)"]
  TILT --> RF["span.sky-l.rain.r-far (translateY anim + opacity)"]
  TILT --> RM["span.sky-l.rain.r-mid"]
  TILT --> RN["span.sky-l.rain.r-near"]
  RF --> RFS["svg.sky-svg (drops, no filter)"]
  ART --> CF["span.sky-l.clouds.far (translateX anim + opacity)"]
  ART --> CB["span.sky-l.clouds.bank"]
  ART --> CN["span.sky-l.clouds.near"]
  CF --> CFS["svg.sky-svg > defs filter#sky-soft-far + g[filter]"]
```

Paint order matches today: bow, stars, orb, flash, then rain (bottom of the old SVG), far, bank, near clouds (top).

### Rendering model

- **Rasterize once, move on the compositor.** Each `span.sky-l` runs a `transform` animation, so Chrome promotes it to a composited layer and rasterizes its SVG content once. The `feGaussianBlur` filter sits on a static `<g>` inside the layer's SVG, never on the animated element or an ancestor of it.
- **Repaint only on real changes.** Weather or time changes swap the `.bal-sky` class. This repaints the layers once (new custom-property colours) and runs the existing `opacity .9s` / `background .8s` transitions. Opacity transitions on composited layers also run on the compositor.
- **Final clipping stays axis-aligned.** Each inner SVG uses `overflow: visible`, so content that sways or falls past the SVG box is still drawn. `.bal-sky` (`overflow: hidden`, `border-radius: inherit`) clips everything to the card, the same visible area the old SVG viewport clipped.

### Viewbox units under `xMidYMin slice` (rain period, tilt, mask, cloud sway)

With `viewBox 0 0 400 200` and `slice`, the scale is `s = max(W/400, H/200)` CSS px per viewBox unit for a box of `W × H` CSS px. The x offset centres the viewBox (`xMid`, viewBox x = 0 lands at `W/2 − 200·s`), the y offset is 0 (`YMin`). So:

| Viewbox quantity | CSS px | CSS expression (container = `.sky-art`) |
|---|---|---|
| Fall period P, 200 units | `200·s = max(W/2, H)` | `max(50cqw, 100cqh)` |
| Rotation centre (200, 100) | `(W/2, 100·s)` | `transform-origin: 50% max(25cqw, 50cqh)` |
| Mask stops at y = 90, 180 | `.45·P`, `.9·P` | `calc(.45 * max(50cqw, 100cqh))`, `calc(.9 * …)` |
| Full viewBox width, 400 units | `400·s = max(W, 2H)` | cloud wrapper `width: max(100cqw, 200cqh)` |
| viewBox x = 0 | `W/2 − 200·s` | cloud wrapper `left: calc(50cqw - max(50cqw, 100cqh))` |
| Cloud sway ±16 / ±8 units | `±16·s` / `±8·s` | `translateX(±4%)` / `translateX(±2%)` of the 400-unit wrapper |

A cloud wrapper of `400·s × H` maps its own SVG with the same scale `s` (because `max(400s/400, H/200) = s`) and zero `xMid` offset, so every cloud lands where it did in the old single SVG, and `%` sway equals the old viewBox-unit sway at any card size.

Options considered for the period:

| Option | Correct for all W, H | Complexity | Risk |
|---|---|---|---|
| A. `container-type: size` + `translateY(max(50cqw, 100cqh))` inside `@keyframes` | yes | low | container-query units inside keyframes depend on keyframe value re-resolution on resize; less battle-tested |
| **B. `container-type: size` + animated wrapper `height: max(50cqw, 100cqh)` + `translateY(100%)` keyframes** | yes | low | none known; `%` transforms on compositor animations are a common pattern and Chrome re-resolves them on size change |
| C. Fixed `aspect-ratio: 2/1` wrapper + `translateY(100%)` | only when `W/H ≥ 2` | low | wrong when the card is taller than half its width |
| D. ResizeObserver writing a CSS variable | yes | higher (new JS) | adds script; against "no new logic" spirit |

**Chosen: B.** Container-query units appear only in static layout properties (`height`, `width`, `left`, `transform-origin`, mask stops). The keyframes use only `%` (`translateY(100%)` for rain, `translateX(±4%)` / `translateX(±2%)` for clouds). The same choice applies to cloud sway for the same reasons. The container is `.sky-art`, not `.bal-sky`, so size containment applies only to the sky art box (it is `position: absolute; inset: 0`, so its size never depends on content). `container-type: size` adds layout and style containment, which makes `.sky-art` a stacking context. That is harmless because `.sky-art` is already the last child and its children keep their order.

Browser support: container-query units ship in Chrome 105+, Safari 16+, Firefox 110+. The app targets current iOS and Chrome, so no fallback is added.

## Components and Interfaces

### 1. `frontend/src/sky.rs`

Public API stays the same: `weather(skin) -> &'static str`, `time_of(minute) -> &'static str`, `#[component] Sky`. Private helpers change shape.

```rust
/// Shared SVG attributes: every layer uses the same coordinate system as the old single SVG.
const VB: &str = r#"class="sky-svg" viewBox="0 0 400 200" preserveAspectRatio="xMidYMin slice" aria-hidden="true""#;

/// Unchanged: one cloud = puffs + shade (translated down) + body + highlight (translated up).
fn cloud(x: f32, y: f32, w: f32, seed: u32) -> String { /* same as today */ }

/// One cloud layer: HTML wrapper (animated) > svg > defs(own blur filter) + g[filter] (static).
fn cloud_layer(name: &str, clouds: &str) -> String {
    format!(
        r#"<span class="sky-l clouds {name}"><svg {VB}><defs><filter id="sky-soft-{name}" x="-10%" y="-30%" width="120%" height="160%"><feGaussianBlur stdDeviation="1.1"/></filter></defs><g filter="url(#sky-soft-{name})">{clouds}</g></svg></span>"#
    )
}

/// One rain layer: HTML wrapper (animated, one period tall) > svg > g of drops.
/// Each drop is drawn twice (y and y - 200) so a 200-unit shift loops seamlessly. Same counts as today.
fn rain_layer(class: &str, count: u32, len: f32, width: f32, seed: u32) -> String {
    // drops: same generation as today (x = -20 + 440·rnd, y = 200·rnd, l = len·(0.75 + 0.5·rnd))
    format!(
        r#"<span class="sky-l rain {class}"><svg {VB}><g stroke-width="{width}" stroke-linecap="round">{drops}</g></svg></span>"#
    )
}

/// Static scene: rain (mask + tilt wrappers) first, then far, bank, near cloud layers.
fn scene() -> String {
    format!(
        r#"<span class="sky-rain"><span class="sky-tilt">{}{}{}</span></span>{}{}{}"#,
        rain_layer("r-far", 44, 8.0, 1.0, 101),
        rain_layer("r-mid", 28, 12.0, 1.4, 202),
        rain_layer("r-near", 14, 16.0, 1.8, 303),
        cloud_layer("far", &far),
        cloud_layer("bank", &bank),
        cloud_layer("near", &near),
    )
}
```

- Cloud positions, sizes and seeds (`far`, `near`, `bank` arrays) and rain seeds are copied unchanged, so every shape lands on the same viewBox coordinates.
- The SVG `<mask id="sky-rainmask">` and `<linearGradient id="sky-fade">` are removed (replaced by CSS on `.sky-rain`). The `rotate(12 200 100)` group is removed (replaced by `.sky-tilt`).
- Each cloud layer defines its own filter id (`sky-soft-far`, `sky-soft-bank`, `sky-soft-near`), so no SVG references a filter defined in another SVG.
- `Sky` keeps the same markup: `div.bal-sky` with `aria-hidden="true"` and children `sky-bow`, `sky-stars`, `sky-orb`, `sky-flash`, `sky-art` (inner_html = scene). Only the scene string differs.
- Drop counts stay 44 / 28 / 14 (100% of today, above the 75% floor). Reducing them is not needed: drop count no longer affects per-frame cost because the layer is rasterized once.

### 2. `frontend/style.css` sky section

Rules that stay byte-for-byte: every custom-property block (`.bal-sky`, `.t-*`, `.w-*`, `:root[data-theme="dark"] …`, both `@media (prefers-color-scheme: dark)` blocks), `.sky-stars`, `.sky-flash`, `.sky-bow` (except one keyframe), `.sky-svg .cl-body/.cl-shade/.cl-hi`, `.w-rain .sky-svg .cl-hi`, `sky-twinkle` and `sky-flash` keyframes. The `cloud-sway` and `cloud-sway-s` keyframes change from `px` to `%` (same distance in viewBox units, see below); the `animation` declarations that use them keep the same durations, easings and directions. No other rule in `style.css` uses these keyframe names.

Changed or new rules:

```css
/* sun / moon: disc is static; the glow lives on ::before and pulses with transform only */
.sky-orb {
  top: 14px; left: 46%; width: 34px; height: 34px; border-radius: 50%;
  background: var(--orb);
}
/* glow drawn at today's peak size; scale(.885) ≈ today's resting size (ring 23px/26px).
   Outer box-shadow is never painted inside its own box, and --orb-glow has the same RGB as --orb,
   so the part of the scaled glow that overlaps the disc edge is invisible. */
.sky-orb::before {
  content: ""; position: absolute; inset: 0; border-radius: 50%;
  box-shadow: 0 0 0 9px var(--orb-glow), 0 0 28px 12px var(--orb-glow);
  transform: scale(.885);
  animation: sky-glow 4s ease-in-out infinite alternate;
}
.t-dawn .sky-orb { top: 30px; } .t-dusk .sky-orb { top: 32px; left: 40%; }
.t-night .sky-orb { width: 26px; height: 26px; box-shadow: 0 0 16px 4px var(--orb-glow); }
.t-night .sky-orb::before { content: none; }            /* replaces "animation: none" */
.t-night .sky-orb::after { /* unchanged crescent */ }

/* sky art: one size container for all layers */
.sky-art { inset: 0; container-type: size; }
.sky-art span { position: absolute; display: block; }
.sky-l { inset: 0; }
.sky-svg { width: 100%; height: 100%; display: block; overflow: visible; }

/* clouds: wrapper fades and sways; the blur stays inside the static svg.
   The wrapper is exactly the 400-unit viewBox width, placed where viewBox x = 0 lands under xMid slice,
   so its svg maps with the same scale and % sway = viewBox units. */
.sky-l.clouds {
  inset: 0 auto 0 calc(50cqw - max(50cqw, 100cqh)); width: max(100cqw, 200cqh);
  opacity: 0; transition: opacity .9s ease;
}
.sky-l.clouds.far  { animation: cloud-sway 46s ease-in-out infinite alternate; }
.sky-l.clouds.near { animation: cloud-sway 30s ease-in-out infinite alternate-reverse; }
.sky-l.clouds.bank { animation: cloud-sway-s 60s ease-in-out infinite alternate; }
.w-clear .sky-l.clouds.far, .w-rainbow .sky-l.clouds.far { opacity: .5; }
.w-cloudy .sky-l.clouds.far  { opacity: .8; }
.w-cloudy .sky-l.clouds.near { opacity: .95; }
.w-rain .sky-l.clouds.far  { opacity: .55; }
.w-rain .sky-l.clouds.bank { opacity: 1; }
.w-rain .sky-l.clouds.near { opacity: .9; }

/* rain: static mask (replaces the svg mask) > static tilt > animated layers one period tall.
   P = 200 viewBox units = max(50cqw, 100cqh). The mask is fully transparent from .9P,
   so the box is clipped there too (same look, smaller masked surface). */
.sky-rain {
  inset: 0 0 auto 0; height: min(100%, calc(.9 * max(50cqw, 100cqh))); overflow: hidden;
  -webkit-mask-image: linear-gradient(180deg, #000 0, rgb(0 0 0 / .75) calc(.45 * max(50cqw, 100cqh)), transparent calc(.9 * max(50cqw, 100cqh)));
          mask-image: linear-gradient(180deg, #000 0, rgb(0 0 0 / .75) calc(.45 * max(50cqw, 100cqh)), transparent calc(.9 * max(50cqw, 100cqh)));
}
.sky-tilt { inset: 0 0 auto 0; height: 100cqh; transform: rotate(12deg); transform-origin: 50% max(25cqw, 50cqh); }
.sky-l.rain { inset: 0 0 auto 0; height: max(50cqw, 100cqh); stroke: var(--rain); opacity: 0; transition: opacity .9s ease; }
.sky-l.rain .sky-svg { width: 100cqw; height: 100cqh; }
.w-rain .sky-l.rain.r-far  { opacity: .45; }
.w-rain .sky-l.rain.r-mid  { opacity: .7; }
.w-rain .sky-l.rain.r-near { opacity: .95; }
.w-rain .sky-l.rain.r-far  { animation: rain-fall 1.15s linear infinite; }
.w-rain .sky-l.rain.r-mid  { animation: rain-fall .8s linear infinite; }
.w-rain .sky-l.rain.r-near { animation: rain-fall .55s linear infinite; }

@keyframes sky-glow  { to { transform: none; } }
@keyframes rain-fall { to { transform: translateY(100%); } }                              /* 200 viewBox units */
@keyframes cloud-sway   { from { transform: translateX(-4%); } to { transform: translateX(4%); } }  /* ±16 of 400 units */
@keyframes cloud-sway-s { from { transform: translateX(-2%); } to { transform: translateX(2%); } }  /* ±8 of 400 units */
@keyframes sky-bow   { from { opacity: 0; transform: scale(.8); } }   /* was "scale: .8"; same visual */

@media (prefers-reduced-motion: reduce) {
  .bal-sky *, .bal-sky *::before, .bal-sky *::after { animation: none !important; }
  .w-rain .sky-l.rain.r-far, .w-rain .sky-l.rain.r-mid { opacity: .35; }
}
```

Notes on equivalence:

- **Sun glow.** The peak is exactly today's peak (`0 0 0 9px` ring, `0 0 28px 12px` halo). The resting state is a uniform scale of the peak, so the resting halo blur is about 25px instead of 22px and its extent about 2px wider. The ring matches (23px vs 23px). With reduced motion the base `scale(.885)` applies, which matches today's static resting glow. At night `::before` is removed and the orb keeps its static `box-shadow` as today.
- **Sky bow.** `scale` and `transform: scale()` give the same matrix here because `.sky-bow` has no other transform and both use the default centre origin. The change keeps Requirement 1.1 literal (transform or opacity only).
- **Rain mask.** The old SVG mask was white with `stop-opacity` 1 / .75 / 0 at 0 / 45% / 90% of a 400×200 rect, i.e. luminance × alpha = 1 / .75 / 0 at y = 0 / 90 / 180 units and 0 below y = 200. The CSS alpha mask uses the same stops at `0 / .45P / .9P`, and the box ends at `.9P`. The old mask applied to the combined rain group; the new mask also applies once to the combined `.sky-rain` group.
- **Cloud sway.** The old `translateX(±16px)` on an SVG `<g>` moved ±16 viewBox units (±16·s CSS px). The new `translateX(±4%)` on a wrapper 400 units wide moves the same ±16·s CSS px, with the same easing, duration and direction. Keeping `±16px` on the HTML wrapper would shrink the sway by the factor `s` and could break the 4 px position limit of Requirement 2.3 on tall cards.
- **Rain fall.** The old `translateY(200px)` on an SVG `<g>` moved 200 viewBox units. The new `translateY(100%)` on a wrapper `P = 200·s` tall moves the same distance.
- **Tilt.** SVG `rotate(12 200 100)` and CSS `rotate(12deg)` both turn clockwise on screen around the same point, computed above. The fall translation happens inside the rotated frame in both versions.
- **Specificity.** Reduced-motion opacity rules keep the same selector shape as the normal rules (`.w-rain .sky-l.rain.r-far`) and come later in the file, so they win as they do today.

### 3. `frontend/index.html`

No change. The `KEEP` list does not include sky selectors, so the Calm_Controller pauses and resumes the new animations exactly as before.

### 4. Measurement harness (`.agents/perf/scripts`)

All scripts change only the test browser. They never modify app source, never contact real services (proxy mode via `mockserver.mjs`, AI answers 503), and use `playwright-core` from `.agents/perf/tools`. No new npm dependency.

| File | Purpose | Output |
|---|---|---|
| `skylib.mjs` | Shared helpers: combination list, forcing sky state, freezing non-sky motion, keep-awake, animation audit, trace parsing, PNG diff via Chrome canvas | – |
| `sky-shots.mjs <before\|after>` | 32-combination screenshot matrix of `.balance-card`, element rects; with `after`, also diff against `before` | `results/sky/shots/sky-<label>-<weather>-<time>-<theme>.png`, `results/sky/shots/sky-diff-<weather>-<time>-<theme>.png`, `results/sky/sky-shots-<label>.json`, `results/sky/sky-shots-diff.json` |
| `sky-cost.mjs <before\|after>` | Sky-only CPU / GPU / paint recording per weather, ≥3 runs | `results/sky/sky-cost-<label>.json`, `results/sky/logs/counters-<label>-<run>-<state>.csv`, `results/sky/logs/trace-<label>-<run>-<state>.json` |
| `sky-check.mjs <before\|after>` | Functional checks: calm pause/resume, reduced motion, rain opacity .35, `.bal-sky` attributes, compositor audit | `results/sky/sky-check-<label>.json` |
| `sky-summary.mjs` | Medians and before/after rules | `results/sky/sky-summary.md`, `results/sky/sky-summary.json` |

#### `skylib.mjs` interface

```js
export const WEATHERS = ['clear', 'cloudy', 'rain', 'rainbow'];
export const TIMES = ['dawn', 'day', 'dusk', 'night'];
export const THEMES = ['light', 'dark'];
export const COMBOS;                       // 32 × { weather, time, theme, key: `${weather}-${time}-${theme}` }
export const LAUNCH_ARGS = ['--disable-backgrounding-occluded-windows', '--disable-renderer-backgrounding',
                            '--disable-features=CalculateNativeWinOcclusion'];  // headed window keeps producing frames

/** Set data-theme on <html> and force .bal-sky to `bal-sky w-<weather> t-<time>`.
 *  A MutationObserver re-applies the forced class if Leptos rewrites it (e.g. time-of-day tick). Test browser only. */
export async function forceSky(page, { weather, time, theme });

/** Inject CSS that pauses every animation outside the sky and disables transitions outside it:
 *  :not(.bal-sky):not(.bal-sky *), :not(.bal-sky *)::before, :not(.bal-sky *)::after
 *    { animation-play-state: paused !important; transition: none !important; }
 *  `pauseSky: true` additionally pauses the sky (floor/control window). */
export async function freezeOthers(page, { pauseSky = false });

/** In-page setInterval(5000) dispatching a 'pointerdown' Event on document (hits piggyCalm's capture listener, no element). */
export async function keepAwake(page);

/** Pause every animation and set currentTime = t (ms); used for screenshots. */
export async function freezeAt(page, t);

/** Running infinite animations: under .bal-sky → [{ name, tag, svgChild, pseudo, props, duration, delay, direction, easing }],
 *  outside .bal-sky → count (must be 0 during cost windows). */
export async function audit(page);

/** From a Chrome trace: CrRendererMain 'Paint' ms + count, CompositorTileWorker 'RasterTask' ms, 'DrawFrame' count. */
export function paintStats(traceJson, seconds);

/** Pixel diff in a headless Chrome page (createImageBitmap + OffscreenCanvas + getImageData):
 *  returns { w, h, sizeMatch, diffPx, diffPct, meanAbs, maxDelta } and a red-highlight diff PNG (base64). */
export async function diffPng(page, pngA, pngB, { threshold = 8 });
```

#### `sky-shots.mjs`

1. Launch headed Chrome (`launch({ args: LAUNCH_ARGS })`), `newProxyContext(browser, { device: MOBILE })` (it does not take a `colorScheme` option; the theme is set per combination by `forceSky` through `data-theme` plus `page.emulateMedia({ colorScheme })`), open `proxyBase(50)` twice (warm Service Worker), wait for `.balance-card`, `document.fonts.ready`, then 3 s.
2. For each combination: `forceSky`, wait 1.5 s (longest transition is .9 s), `freezeAt(page, 2300)`, screenshot `.balance-card` (`animations: 'allow'`, `caret: 'hide'`), store rects of `.sky-orb`, `.sky-bow`, `.sky-stars` and of each cloud layer's shape group relative to `.bal-sky`. The cloud group is found the same way in both versions: take `.bal-sky .clouds.<far|bank|near>`; if it is an SVG `<g>` (before) use it, otherwise (after) use its `g[filter]`. `getBoundingClientRect` includes the sway transform in both cases.
   - t = 2300 ms is after the 1.4 s rainbow entrance and inside the 4 s flash delay, so both versions show the same frame. Non-sky animations (card pop, mascot) freeze at the same time in both runs.
3. Capture the first combination a second time and record its self-diff as the noise floor.
4. With `after`: for each of the 32 keys, `diffPng(before, after)` with `threshold = 8` (a pixel counts as changed when any RGBA channel differs by more than 8 of 255), write diff PNGs, compare rects (|Δ| ≤ 4 px on x, y, width and height, Requirement 2.3), and write `sky-shots-diff.json` (`[{ key, diffPct, meanAbs, maxDelta, sizeMatch, rectMaxDeltaPx }]`, plus `noiseFloor`, dates of both runs). Warn if the two runs were on different calendar days (mock data is relative to today, so card text could differ).

#### `sky-cost.mjs`

1. Same launch and page setup as `sky-shots.mjs`, fixed `t-day` and light theme for every window (Requirement 7.1). Viewport 390×844, DPR 3, no CPU throttle (same as `resource.mjs`).
2. `freezeOthers(page)`, `keepAwake(page)`.
3. States: `static` (clear, sky paused: floor), `clear`, `cloudy`, `rain`, `rainbow`. Runs: `RUNS` (default 3). Window: `WIN` (default 30 s). State order rotates by one each run to spread thermal drift.
4. Per window: `forceSky`, settle 5 s, `audit(page)` (assert 0 running outside the sky), `procInfo` A, `startSampler(chromePids, WIN, csv)`, wait `WIN`, `procInfo` B, `cpuDelta(A, B, wall)`, assert `!piggyCalm.isPaused()`. Then a separate 5 s trace (`browser.startTracing(page, { categories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'disabled-by-default-devtools.timeline.frame'] })`) so tracing does not inflate the CPU window.
5. Record per window: `cpu` (per process type and `totalChrome`, 100 = one core; `cpuMsPerS = totalChrome × 10`), `gpu3d` (`chrome` = sum of GPU + renderer + browser PIDs, `gpuProc`, `all`), `gpuDedMB` max, `cpuPerfPct` avg, `paint` (`mainPaintMsPerS`, `paintCountPerS`, `rasterMsPerS`, `drawFramesPerS`, `paintMsPerFrame`), `audit`, `calmPaused`.

#### `sky-check.mjs`

The script does not call `keepAwake` or `freezeOthers`. Per weather (t-day, light): dispatch `pointerdown`, then idle 9 s with no input → no running infinite animation under `.bal-sky` (4.1); record each paused sky animation's `currentTime`, dispatch `pointerdown`, wait 300 ms → all running again and `currentTime` ≥ recorded (4.2); `emulateMedia({ reducedMotion: 'reduce' })`, force each of the 4 weathers and wait 1.5 s so the .9 s opacity transitions finish → 0 running `CSSAnimation` instances under `.bal-sky` (`CSSTransition` excluded, Requirement 4.3 is about animations) (4.3) and, for rain, computed opacity of `.r-far` and `.r-mid` wrappers = 0.35 (4.4); `.bal-sky` has `aria-hidden="true"`, computed `pointer-events: none`, `z-index: 0` (5.3); compositor audit: no running sky animation targets an `SVGElement` other than `<svg>`, and keyframe props ⊆ {transform, opacity} (1.1–1.4). On `before` these audits are expected to fail; the JSON records that as the baseline contrast.

#### `sky-summary.mjs`

Reads `sky-cost-before.json` and `sky-cost-after.json` and writes a table per state: median `cpuMsPerS`, median `gpu3d.chrome` (also `gpuProc`, `all`), median `paintMsPerFrame`, median `rasterMsPerS`, max `gpuDedMB`, and the delta above the `static` floor. Rule columns:

- Animated states (`clear`, `cloudy`, `rain`): after < before for CPU, GPU 3D and paint per frame (7.4, 1.5).
- `rainbow`: after ≤ 1.05 × before for CPU and GPU 3D (7.5).

The summary also links the screenshot diff JSON and the noise floor so the User sees look and cost together (9.1).

### 5. Process: order of operations

1. Start long-running services (the orchestrator or the User starts these in background terminals, not blocking): perf Worker `npx wrangler dev -c .agents/perf/wrangler.perf.toml --port 8790` and `node .agents/perf/scripts/mockserver.mjs`.
2. **Baseline with the current `frontend/dist`, before any code change.** Sanity check that dist is the pre-change sky: its CSS contains `.sky-svg .clouds.far` and matches the regex `@keyframes\s+sky-glow\s*\{\s*to\s*\{\s*box-shadow` (trunk copies `style.css` unminified, so the dist file today is byte-identical to the source and contains spaces). Run `sky-shots.mjs before`, `sky-check.mjs before`, `sky-cost.mjs before`.
3. Implement `sky.rs` and `style.css` changes.
4. Build_Gate: `cargo check -p piggy-frontend -p piggy-worker --target wasm32-unknown-unknown` and `cargo test -p piggy-core -p piggy-frontend`.
5. Rebuild dist: `trunk build --release` in `frontend/`. Restart the perf Worker so it serves the new assets.
6. Run `sky-shots.mjs after`, `sky-check.mjs after`, `sky-cost.mjs after`, `sky-summary.mjs`.
7. Present screenshot pairs, diff values and the summary table to the User. Deployment is outside this plan: no step runs a deploy command, and production stays unchanged until the User approves and deploys separately (Requirement 9).

## Data Models

### Sky state classes (unchanged)

`div.bal-sky` class = `bal-sky w-{clear|cloudy|rain|rainbow} t-{dawn|day|dusk|night}`. Theme from `<html data-theme>` or `prefers-color-scheme`.

### Scene layers

| Layer | Wrapper classes | Animated property | Animation | SVG content |
|---|---|---|---|---|
| Rain mask | `sky-rain` | none | – | – |
| Rain tilt | `sky-tilt` | none (static rotate) | – | – |
| Rain far / mid / near | `sky-l rain r-far` / `r-mid` / `r-near` | transform, opacity (transition) | `rain-fall` 1.15 / .8 / .55 s linear, only under `.w-rain` | 44 / 28 / 14 drops × 2 copies, stroke-width 1 / 1.4 / 1.8 |
| Cloud far | `sky-l clouds far` | transform, opacity (transition) | `cloud-sway` 46 s alternate | 3 clouds, `filter#sky-soft-far` |
| Cloud bank | `sky-l clouds bank` | transform, opacity (transition) | `cloud-sway-s` 60 s alternate | 7 clouds, `filter#sky-soft-bank` |
| Cloud near | `sky-l clouds near` | transform, opacity (transition) | `cloud-sway` 30 s alternate-reverse | 2 clouds, `filter#sky-soft-near` |
| Sun glow | `sky-orb::before` | transform | `sky-glow` 4 s alternate, not at night | box-shadow at peak size |

### Harness records

```js
// sky-cost-<label>.json
{ at, label, chrome, device: { width: 390, height: 844, dpr: 3 }, time: 'day', theme: 'light', windowS, runs,
  windows: [{ run, state, wallS, cpu: { browser, renderer, GPU, utility, totalChrome }, cpuMsPerS,
              gpu3d: { chrome, gpuProc, all }, gpuDedMB, cpuPerfPct,
              paint: { mainPaintMsPerS, paintCountPerS, rasterMsPerS, drawFramesPerS, paintMsPerFrame },
              audit: { sky: [...], outsideRunning }, calmPaused, countersCsv, trace }] }

// sky-shots-diff.json
{ beforeAt, afterAt, sameDay, threshold, noiseFloor: { before, after },
  pairs: [{ key, weather, time, theme, before, after, diff, sizeMatch, diffPct, meanAbs, maxDelta, rectMaxDeltaPx }] }
```

## Error Handling

| Situation | Handling |
|---|---|
| Browser without container-query units | Not handled; all supported targets have them (Chrome 105+, Safari 16+). The worst case would be a wrong rain height and period, visible only on unsupported browsers. |
| Leptos rewrites `.bal-sky` class during a harness run | `forceSky` MutationObserver re-applies the forced class; the audit records the final class. |
| Calm_Controller pauses during a cost window | `keepAwake` dispatches `pointerdown` every 5 s; the window records `calmPaused`. A window with `calmPaused: true` or `outsideRunning > 0` is marked invalid and re-run once. |
| Headed window occluded or minimised | `LAUNCH_ARGS` disable occlusion and background throttling. The window still records `drawFramesPerS`; a value near 0 in an animated state marks the window invalid. |
| Sampler returns no rows (counter error) | Window recorded with `gpu3d: null`; summary uses medians of valid windows and states the count. |
| Screenshot sizes differ before/after | `diffPng` returns `sizeMatch: false` and compares the overlapping area; the summary lists the pair. |
| Before/after captured on different days | `sky-shots-diff.json` sets `sameDay: false` and the summary warns that card text may differ. |
| GPU 3D not lower for `rain` after the change | Report as failed against 7.4 and present to the User. Candidate follow-ups (not in this change): merge the two slower rain layers into one, or reduce the rain layer width to the visible area. |
| `sky-cost` before/after machine conditions differ (AC power, CPU performance %) | Both JSONs record `cpuPerfPct`; the summary shows it so a throttled run is visible. |

## Correctness Properties

*A property is a characteristic or behavior that should hold true across all valid executions of a system-essentially, a formal statement about what the system should do. Properties serve as the bridge between human-readable specifications and machine-verifiable correctness guarantees.*

Reflection on redundancy: the prework produced testable properties for rain drop generation (2.4, 3.2), cloud structure (2.5), mappings (5.1, 5.2), determinism (5.4) and scene layer structure (1.3, 1.4, 2.1). Drop count (2.4) and seamless pairs (3.2) come from the same `rain_layer` output, so they are one property. Weather-set membership (5.2) follows from the exhaustive mapping table (5.1), so they are one property. Scene determinism follows from `rnd` purity plus the fixed seeds; the `rnd` property and one `scene() == scene()` example cover it. Compositor-only keyframes (1.1, 1.2) are a check on one fixed file, so it is an example test, not a property.

### Property 1: Rain layers loop seamlessly with the declared drop count

*For any* drop count `n` in 1..=64, length in 4.0..=20.0, stroke width and seed, `rain_layer` emits exactly `2n` `<line>` elements, and the lines pair up so that each pair has the same `x1`, `x2` and length, with `y` values that differ by 200 viewBox units (±0.1 for one-decimal formatting).

**Validates: Requirements 2.4, 3.2**

### Property 2: Every cloud keeps shade, body and highlight

*For any* cloud position `x`, `y`, width `w` in 40.0..=140.0 and seed, `cloud(x, y, w, seed)` contains exactly one `cl-shade` group translated downward by `0.07·w`, one `cl-body` group, and one `cl-hi` group translated upward by `0.05·w`, and the shade and body groups contain the same puff circles.

**Validates: Requirements 2.5**

### Property 3: Every scene layer animates an HTML wrapper with no filter on it

*For every* layer in `scene()` (far, bank, near clouds and r-far, r-mid, r-near rain), the layer is a `<span class="sky-l …">` wrapper whose opening tag has no `filter` or `mask` attribute, it contains exactly one `<svg>` with `viewBox="0 0 400 200"` and `preserveAspectRatio="xMidYMin slice"`, every `filter=` reference inside a cloud layer points to a filter defined in that same layer's SVG, the scene contains no SVG `<mask`, and each of the six layers appears exactly once.

**Validates: Requirements 1.3, 1.4, 2.1, 2.5, 8.3**

### Property 4: Weather and time mappings are unchanged

*For all* `Skin` values in `skin::ALL`, `weather(skin)` equals the reference table (Storm → rain, Payday → rainbow, Hardhat and Chilly → cloudy, every other skin → clear) and is one of the four Weather_States. *For all* minutes 0..1440, `time_of(minute)` equals dawn for hours 5–6, day for 7–16, dusk for 17–18 and night otherwise.

**Validates: Requirements 5.1, 5.2, 8.5**

### Property 5: The scene generator is deterministic

*For any* index `i` and salt in the generated range, `rnd(i, salt)` returns the same value on repeated calls and the value lies in [0, 1). Consequently `scene()` returns an identical string on repeated calls.

**Validates: Requirements 5.4, 8.2**

## Testing Strategy

### Unit and property tests (`frontend/src/sky.rs`, run by `cargo test -p piggy-frontend`)

Property tests use plain `#[test]` functions with deterministic generated inputs from the in-file `rnd()` (the crate's existing convention; no new dependency), at least 100 cases each. Each test carries a comment tag:

- `// Feature: sky-card-upgrade, Property 1: Rain layers loop seamlessly with the declared drop count` — 200 generated `(n, len, width, seed)` cases; parse `<line …>` attributes.
- `// Feature: sky-card-upgrade, Property 2: Every cloud keeps shade, body and highlight` — 200 generated `(x, y, w, seed)` cases.
- `// Feature: sky-card-upgrade, Property 3: Every scene layer animates an HTML wrapper with no filter on it` — iterates the six layers of `scene()`.
- `// Feature: sky-card-upgrade, Property 4: Weather and time mappings are unchanged` — exhaustive over `skin::ALL` and minutes 0..1440 (added next to the existing spot-check test, which stays unchanged).
- `// Feature: sky-card-upgrade, Property 5: The scene generator is deterministic` — 1,000 generated `(i, salt)` pairs plus `scene() == scene()`.

Existing tests are updated, not deleted. `maps_money_state_to_weather_and_clock_to_time` stays as is. `scene_is_stable_and_complete` keeps all of its current asserts (repeat-render equality, total `<line x1` count `(44 + 28 + 14) * 2`, the `clouds far` / `clouds bank` / `clouds near` substrings, which the new class strings `sky-l clouds far` etc. still contain, and the `rnd` range check), and gains the per-layer counts. `dump_scene_for_preview` stays.

Example tests:

- **Per-layer drop counts** (8.4): `r-far` = 88, `r-mid` = 56, `r-near` = 28 `<line` elements, found by slicing the scene between each layer's opening span and its `</svg>`.
- **Compositor-only sky keyframes** (1.1, 1.2): `include_str!("../style.css")`, extract `@keyframes` blocks `sky-glow`, `sky-twinkle`, `cloud-sway`, `cloud-sway-s`, `rain-fall`, `sky-flash`, `sky-bow`, and assert every declared property is `transform` or `opacity`.
- `dump_scene_for_preview` stays (writes the scene when `SKY_DUMP` is set).

### Browser checks (harness, not part of `cargo test`)

- `sky-check.mjs`: calm pause/resume (4.1, 4.2), reduced motion (4.3, 4.4), `.bal-sky` attributes (5.3), compositor audit (1.1–1.4). One run per label.
- `sky-shots.mjs`: 32 pairs, pixel diff and rect deltas (2.1–2.3, 2.5, 6.1–6.5). The User judges the diff images; small blur/anti-aliasing differences are expected around cloud edges and the sun glow.
- `sky-cost.mjs` + `sky-summary.mjs`: 3 runs × 30 s per state, medians, rule columns (1.5, 7.1–7.6). Integration measurements, not property tests.

### Build gate

`cargo check -p piggy-frontend -p piggy-worker --target wasm32-unknown-unknown` and `cargo test -p piggy-core -p piggy-frontend` with zero errors (8.1), then `trunk build --release` in `frontend/` for the after measurements.

### Requirement coverage

| Requirement | Covered by |
|---|---|
| 1.1, 1.2 | Keyframe example test, `sky-check` audit |
| 1.3, 1.4 | Property 3, `sky-check` audit |
| 1.5 | `sky-cost` paint per frame, summary rule |
| 2.1 | Property 3, screenshot matrix |
| 2.2, 2.3 | Unchanged variable blocks, screenshot diff, rect deltas (orb, bow, stars, far / bank / near cloud groups, ≤ 4 px) |
| 2.4 | Property 1, per-layer count test |
| 2.5 | Property 2, Property 3 (own blur filter), screenshots |
| 2.6 | Unchanged transition declarations, screenshots after switching |
| 3.1–3.6 | Unchanged durations/easings in CSS, `sky-check` audit timing (before vs after), Property 1 (seamless loop), cloud rect deltas in `sky-shots` (sway distance in viewBox units) |
| 4.1–4.4 | `sky-check` |
| 4.5 | No change to `index.html` or settings |
| 5.1, 5.2 | Property 4 |
| 5.3 | Unchanged `Sky` markup, `sky-check` |
| 5.4 | Property 5 |
| 6.1–6.5 | `sky-shots.mjs` (6.5: rect deltas incl. cloud layers), `sky-summary.mjs` |
| 7.1–7.6 | `sky-cost.mjs`, `sky-summary.mjs` |
| 8.1–8.5 | Build gate, unit/property tests |
| 8.6 | Existing tests kept and extended (see "Existing tests are updated, not deleted") |
| 9.1–9.3 | Process step 7 |
