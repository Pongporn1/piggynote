# Implementation Plan: sky-card-upgrade

## Overview

The work runs in a fixed order so the before/after comparison is valid:

1. Write the sky measurement scripts in `.agents/perf/scripts` (JavaScript ES modules, `playwright-core` from `.agents/perf/tools`, no new npm dependency).
2. Record the BEFORE baseline (screenshot matrix, functional check, cost runs) against the CURRENT `frontend/dist`, before touching `frontend/src/sky.rs` or `frontend/style.css`.
3. Change `frontend/src/sky.rs` (Rust, layer split + tests) and the sky section of `frontend/style.css` (clouds, rain, sun glow, rainbow keyframe, reduced motion).
4. Pass the Build_Gate.
5. Rebuild `frontend/dist`, restart the perf Worker, record the AFTER set, run the functional check and write the before/after summary.
6. Present the results to the User. Deployment is not part of any task.

Long-running services must run as background processes (never blocking the task): the perf Worker `npx wrangler dev -c .agents/perf/wrangler.perf.toml --port 8790` (127.0.0.1:8790, serves `frontend/dist`) and `node .agents/perf/scripts/mockserver.mjs` (ports 8791–8793).

## Tasks

- [ ] 1. Write the sky measurement harness in `.agents/perf/scripts`
  - [ ] 1.1 Create `skylib.mjs` with shared helpers
    - Export `WEATHERS`, `TIMES`, `THEMES`, `COMBOS` (32 entries with `key = weather-time-theme`) and `LAUNCH_ARGS` (no occlusion / background throttling)
    - Implement `forceSky(page, { weather, time, theme })` (sets `data-theme`, forces `bal-sky w-* t-*`, MutationObserver re-applies the class)
    - Implement `freezeOthers(page, { pauseSky })` (injected CSS pauses animations and disables transitions outside `.bal-sky`; `pauseSky` also pauses the sky for the floor window)
    - Implement `keepAwake(page)` (in-page `pointerdown` on `document` every 5 s), `freezeAt(page, t)` (pause all animations, set `currentTime`)
    - Implement `audit(page)` (running infinite animations under `.bal-sky` with name, target tag, SVG-child flag, pseudo, keyframe props, timing; count of running ones outside `.bal-sky`)
    - Implement `paintStats(traceJson, seconds)` (main-thread `Paint` ms and count, `RasterTask` ms, `DrawFrame` count, paint ms per frame)
    - Implement `diffPng(page, pngA, pngB, { threshold })` in a headless Chrome page via `createImageBitmap` + `OffscreenCanvas` + `getImageData`; return `{ w, h, sizeMatch, diffPx, diffPct, meanAbs, maxDelta }` plus a red-highlight diff PNG
    - Reuse `newProxyContext`, `proxyBase`, `procInfo`, `cpuDelta`, `startSampler` from `lib.mjs` / `reslib.mjs`; never modify app source, never contact real services
    - _Requirements: 6.2, 7.1, 7.2_

  - [ ] 1.2 Create `sky-shots.mjs <before|after>`
    - Headed Chrome with `LAUNCH_ARGS`, mobile device context with `colorScheme` per theme, open `proxyBase(50)` twice to warm the Service Worker, wait for `.balance-card`, `document.fonts.ready`, then 3 s
    - Theme per combination comes from `forceSky` (`data-theme`) plus `page.emulateMedia({ colorScheme })`; `newProxyContext` has no `colorScheme` option
    - Per combination: `forceSky`, wait 1.5 s, `freezeAt(page, 2300)`, screenshot `.balance-card` (`animations: 'allow'`, `caret: 'hide'`), record rects relative to `.bal-sky` of `.sky-orb`, `.sky-bow`, `.sky-stars` and each cloud layer's shape group (`.bal-sky .clouds.<far|bank|near>`: the element itself if it is an SVG `<g>` (before), else its `g[filter]` (after))
    - Capture the first combination twice and store the self-diff as noise floor
    - Write `results/sky/shots/sky-<label>-<weather>-<time>-<theme>.png` and `results/sky/sky-shots-<label>.json`
    - With `after`: diff all 32 pairs against `before` with `threshold = 8` (per RGBA channel, 0–255), write `results/sky/shots/sky-diff-<key>.png` and `results/sky/sky-shots-diff.json` (`diffPct`, `meanAbs`, `maxDelta`, `sizeMatch`, `rectMaxDeltaPx` over x / y / width / height with the 4 px limit, `noiseFloor`, `sameDay` flag)
    - _Requirements: 2.1, 2.3, 3.1, 6.1, 6.2, 6.3, 6.4, 6.5_

  - [ ] 1.3 Create `sky-cost.mjs <before|after>`
    - Same launch and page setup as `sky-shots.mjs`; every window uses `t-day`, light theme, 390×844 at DPR 3, no CPU throttle
    - Apply `freezeOthers` and `keepAwake`; states `static` (clear with sky paused, floor), `clear`, `cloudy`, `rain`, `rainbow`; `RUNS` (default 3) and `WIN` (default 30 s) from env; rotate state order by one per run
    - Per window: `forceSky`, settle 5 s, `audit` (assert 0 running outside the sky), `procInfo` A, `startSampler` over Chrome PIDs, wait `WIN`, `procInfo` B, `cpuDelta`, check `piggyCalm.isPaused()` is false; then a separate 5 s trace for `paintStats`
    - Mark a window invalid and re-run it once if `calmPaused`, `outsideRunning > 0`, or `drawFramesPerS` near 0 in an animated state
    - Write `results/sky/sky-cost-<label>.json` (record shape from the design) plus `results/sky/logs/counters-<label>-<run>-<state>.csv` and `trace-<label>-<run>-<state>.json`
    - _Requirements: 1.5, 7.1, 7.2, 7.3, 7.6_

  - [ ] 1.4 Create `sky-check.mjs <before|after>`
    - Do not use `keepAwake` or `freezeOthers` in this script
    - Per weather (t-day, light): dispatch `pointerdown`, idle 9 s with no input and assert no running infinite animation under `.bal-sky`; record paused `currentTime`s, dispatch `pointerdown`, wait 300 ms, assert all running again with `currentTime` ≥ recorded
    - `emulateMedia({ reducedMotion: 'reduce' })`: for each of the 4 weathers, `forceSky`, wait 1.5 s (opacity transitions are .9 s), assert 0 running `CSSAnimation` instances under `.bal-sky` (count `CSSAnimation` only, not `CSSTransition`); for rain assert computed opacity 0.35 on the far and mid rain layers (select by class `r-far` / `r-mid` so it works on both versions)
    - Assert `.bal-sky` has `aria-hidden="true"`, computed `pointer-events: none`, `z-index: 0`
    - Compositor audit: no running sky animation targets an `SVGElement` other than `<svg>`, keyframe props ⊆ {transform, opacity}; record durations, delays, directions and easings for before/after comparison
    - Write `results/sky/sky-check-<label>.json`; on `before` the compositor audit is expected to fail and is recorded as the baseline contrast, not treated as a script error
    - _Requirements: 1.1, 1.2, 1.3, 1.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 5.3_

  - [ ] 1.5 Create `sky-summary.mjs`
    - Read `sky-cost-before.json` and `sky-cost-after.json`; per state compute medians of valid windows (`cpuMsPerS`, `gpu3d.chrome`, `gpu3d.gpuProc`, `gpu3d.all`, `paintMsPerFrame`, `rasterMsPerS`), max `gpuDedMB`, avg `cpuPerfPct`, delta above the `static` floor, and valid-window count
    - Rule columns: `clear`, `cloudy`, `rain` pass when after < before for CPU, GPU 3D and paint per frame; `rainbow` passes when after ≤ 1.05 × before for CPU and GPU 3D
    - Include `sky-shots-diff.json` results (per-pair `diffPct`, noise floor, `sameDay` warning, rect deltas over 4 px including cloud layers) and `sky-check-*.json` pass/fail
    - Write `results/sky/sky-summary.md` and `results/sky/sky-summary.json`
    - _Requirements: 1.5, 6.4, 6.5, 7.3, 7.4, 7.5, 7.6, 9.1_

- [ ] 2. Record the BEFORE baseline with the current `frontend/dist` (no change to `frontend/src/sky.rs` or `frontend/style.css` yet)
  - [ ] 2.1 Start the perf services as background processes
    - Start `npx wrangler dev -c .agents/perf/wrangler.perf.toml --port 8790` and `node .agents/perf/scripts/mockserver.mjs` with the background process tool; do not run them as blocking commands
    - Confirm 127.0.0.1:8790 serves the app and ports 8791–8793 answer
    - _Requirements: 6.2, 7.1_

  - [ ] 2.2 Verify that `frontend/dist` still contains the old sky
    - Assert `git status` shows no change to `frontend/src/sky.rs` or `frontend/style.css`
    - Assert the dist CSS (`frontend/dist/style-*.css`) matches the regex `@keyframes\s+sky-glow\s*\{\s*to\s*\{\s*box-shadow` and contains `.sky-svg .clouds.far` (today the dist CSS is byte-identical to `frontend/style.css`, unminified), and that the CSS served through the mock proxy (127.0.0.1:8791) and the Worker (127.0.0.1:8790) is the same file
    - If the old rules are missing, rebuild with `trunk build --release` in `frontend/` from the unchanged source, restart the background `wrangler dev` process, and re-check before continuing
    - _Requirements: 6.1, 7.1_

  - [ ] 2.3 Run `node .agents/perf/scripts/sky-shots.mjs before`
    - Confirm 32 `sky-before-*.png` files and `sky-shots-before.json` under `.agents/perf/results/sky`
    - _Requirements: 6.1, 6.2, 6.3_

  - [ ] 2.4 Run `node .agents/perf/scripts/sky-check.mjs before`
    - Confirm `sky-check-before.json` is written; expected compositor-audit failures are part of the baseline
    - _Requirements: 4.1, 4.2, 4.3, 4.4, 5.3_

  - [ ] 2.5 Run `node .agents/perf/scripts/sky-cost.mjs before`
    - Run with no other harness script active; confirm `sky-cost-before.json` has at least 3 valid windows per state and the raw counter CSVs and traces exist
    - _Requirements: 7.1, 7.2, 7.3, 7.6_

- [ ] 3. Checkpoint - Baseline complete
  - Ensure the BEFORE screenshots, check JSON and cost JSON exist and are valid before any source change, ask the user if questions arise.

- [ ] 4. Split the sky scene into compositor layers in `frontend/src/sky.rs`
  - [ ] 4.1 Restructure `scene()` into per-layer HTML wrappers
    - Add the shared `VB` SVG attribute constant (`viewBox="0 0 400 200"`, `preserveAspectRatio="xMidYMin slice"`)
    - Add `cloud_layer(name, clouds)`: `span.sky-l.clouds.<name>` > `svg.sky-svg` > own `filter#sky-soft-<name>` (`feGaussianBlur stdDeviation="1.1"`) + `g[filter]`
    - Add `rain_layer(class, count, len, width, seed)`: `span.sky-l.rain.<class>` > `svg.sky-svg` > `g` of drops, each drop drawn twice (y and y − 200), same generation as today
    - Build the scene as `span.sky-rain > span.sky-tilt > r-far, r-mid, r-near` followed by far, bank, near cloud layers; keep cloud arrays, seeds and drop counts 44 / 28 / 14 unchanged; remove the SVG `<mask>`, `<linearGradient>` and `rotate(12 200 100)` group
    - Keep `weather`, `time_of`, `cloud`, `rnd`, the `thread_local!` cache and the `Sky` component markup unchanged
    - _Requirements: 1.3, 1.4, 2.1, 2.4, 2.5, 5.1, 5.2, 5.3, 5.4_

  - [ ] 4.2 Update the existing `sky.rs` tests for the new structure (update, do not delete)
    - Keep `maps_money_state_to_weather_and_clock_to_time` unchanged and keep `dump_scene_for_preview`
    - In `scene_is_stable_and_complete`, keep every current assert: `scene() == scene()`, total `<line x1` count `(44 + 28 + 14) * 2`, the `clouds far` / `clouds bank` / `clouds near` substrings (still present in `sky-l clouds …`), and the `rnd` range check
    - Add to it: exactly one each of the far, bank and near cloud layers; per-layer drop counts `r-far` 88, `r-mid` 56, `r-near` 28 `<line` elements (slice between each layer's opening span and its `</svg>`)
    - _Requirements: 2.4, 5.4, 8.2, 8.3, 8.4, 8.5, 8.6_

  - [ ]* 4.3 Write property test for rain layers
    - **Property 1: Rain layers loop seamlessly with the declared drop count**
    - 200 cases from `rnd()`: `n` in 1..=64, `len` in 4.0..=20.0; assert `2n` lines paired by equal `x1`, `x2`, length and `y` differing by 200 (±0.1)
    - **Validates: Requirements 2.4, 3.2**

  - [ ]* 4.4 Write property test for cloud structure
    - **Property 2: Every cloud keeps shade, body and highlight**
    - 200 cases from `rnd()`: one `cl-shade` translated down by `0.07·w`, one `cl-body`, one `cl-hi` translated up by `0.05·w`, shade and body share the same circles
    - **Validates: Requirements 2.5**

  - [ ]* 4.5 Write property test for scene layers
    - **Property 3: Every scene layer animates an HTML wrapper with no filter on it**
    - Each of the six layers appears once as `<span class="sky-l …">` without `filter`/`mask` attributes, holds one `<svg>` with the shared viewBox and aspect ratio, cloud filter references resolve inside the same SVG, and the scene has no `<mask`
    - **Validates: Requirements 1.3, 1.4, 2.1, 2.5, 8.3**

  - [ ]* 4.6 Write property test for weather and time mappings
    - **Property 4: Weather and time mappings are unchanged**
    - Exhaustive over `skin::ALL` against the reference table and over minutes 0..1440 against the hour bands
    - Add as a new test next to `maps_money_state_to_weather_and_clock_to_time`; do not replace or remove the existing test
    - **Validates: Requirements 5.1, 5.2, 8.5**

  - [ ]* 4.7 Write property test for generator determinism
    - **Property 5: The scene generator is deterministic**
    - 1,000 generated `(i, salt)` pairs: `rnd` repeatable and in [0, 1); plus `scene() == scene()`
    - **Validates: Requirements 5.4, 8.2**

- [ ] 5. Update the sky section of `frontend/style.css`
  - [ ] 5.1 Move the sun glow to `.sky-orb::before` and fix the rainbow keyframe
    - `.sky-orb` keeps a static disc; `::before` draws the peak `box-shadow` (`0 0 0 9px`, `0 0 28px 12px` of `--orb-glow`) at `transform: scale(.885)` and runs `sky-glow 4s ease-in-out infinite alternate`
    - `@keyframes sky-glow { to { transform: none; } }`; `.t-night .sky-orb::before { content: none; }`; night static glow and crescent unchanged
    - `@keyframes sky-bow { from { opacity: 0; transform: scale(.8); } }`
    - Leave every custom-property block (including both `prefers-color-scheme: dark` blocks), `.sky-stars`, `.sky-flash`, `sky-twinkle`, `sky-flash` unchanged
    - _Requirements: 1.1, 1.2, 2.2, 2.3, 3.3, 3.4, 3.5, 3.6_

  - [ ] 5.2 Add the sky-art container and move cloud animation to the HTML wrappers
    - `.sky-art { inset: 0; container-type: size; }`, `.sky-art span` absolute block, `.sky-l { inset: 0; }`, `.sky-svg` with `overflow: visible`
    - Cloud wrappers are one full viewBox wide and placed where viewBox x = 0 lands: `inset: 0 auto 0 calc(50cqw - max(50cqw, 100cqh)); width: max(100cqw, 200cqh)`; `opacity: 0; transition: opacity .9s ease`, `cloud-sway` 46 s alternate (far), 30 s alternate-reverse (near), `cloud-sway-s` 60 s alternate (bank); per-weather opacities as in the design
    - Change the keyframes to `%` so the sway stays in viewBox units: `cloud-sway` `translateX(-4%)` → `translateX(4%)` (±16 of 400 units), `cloud-sway-s` `translateX(-2%)` → `translateX(2%)` (±8 units)
    - Keep `.sky-svg .cl-body/.cl-shade/.cl-hi` and `.w-rain .sky-svg .cl-hi` rules unchanged
    - _Requirements: 1.3, 2.2, 2.3, 2.5, 2.6, 3.1_

  - [ ] 5.3 Replace the SVG rain mask and tilt with CSS wrappers
    - `.sky-rain` static CSS `mask-image` (with `-webkit-` prefix) using stops at `0 / .45P / .9P` where `P = max(50cqw, 100cqh)`, height clipped at `.9P`
    - `.sky-tilt` static `rotate(12deg)` with `transform-origin: 50% max(25cqw, 50cqh)`
    - `.sky-l.rain` one period tall (`height: max(50cqw, 100cqh)`), inner SVG `100cqw × 100cqh`, `stroke: var(--rain)`, opacity transition .9 s, per-layer rain opacities .45 / .7 / .95
    - `rain-fall` 1.15 s / .8 s / .55 s linear infinite under `.w-rain`; `@keyframes rain-fall { to { transform: translateY(100%); } }`
    - _Requirements: 1.4, 2.4, 2.6, 3.2_

  - [ ] 5.4 Update reduced motion and remove obsolete sky selectors
    - `@media (prefers-reduced-motion: reduce)`: `animation: none !important` on `.bal-sky *`, `::before`, `::after`; `.w-rain .sky-l.rain.r-far, .w-rain .sky-l.rain.r-mid { opacity: .35; }` placed after the normal rain opacity rules
    - Remove the old `.sky-svg .clouds.*` and `.sky-svg .rain*` / `.fall` rules that no longer match any element
    - Do not change `frontend/index.html` or add settings
    - _Requirements: 4.1, 4.2, 4.3, 4.4, 4.5_

  - [ ] 5.5 Add the compositor-only keyframe test to `frontend/src/sky.rs`
    - `include_str!("../style.css")`, extract `@keyframes` `sky-glow`, `sky-twinkle`, `cloud-sway`, `cloud-sway-s`, `rain-fall`, `sky-flash`, `sky-bow`; assert every declared property is `transform` or `opacity`
    - _Requirements: 1.1, 1.2_

- [ ] 6. Checkpoint - Build_Gate
  - Run `cargo check -p piggy-frontend -p piggy-worker --target wasm32-unknown-unknown` and `cargo test -p piggy-core -p piggy-frontend`; both must finish with zero errors. Ensure all tests pass, ask the user if questions arise.
  - _Requirements: 8.1, 8.2, 8.3, 8.4, 8.5_

- [ ] 7. Record the AFTER set and compare with the baseline
  - [ ] 7.1 Rebuild `frontend/dist`
    - Run `trunk build --release` in `frontend/`
    - Assert the new dist CSS has `@keyframes sky-glow` without `box-shadow`, contains `.sky-l.clouds`, and no longer contains `.sky-svg .clouds.far`
    - _Requirements: 6.1, 7.1_

  - [ ] 7.2 Restart the perf Worker so it serves the new assets
    - Stop the background `wrangler dev` process and start it again in the background with the same command; keep `mockserver.mjs` running (restart in the background if it stopped)
    - Confirm the CSS served through 127.0.0.1:8791 (mock proxy, what the test browser loads) and 127.0.0.1:8790 is the new file
    - _Requirements: 6.2, 7.1_

  - [ ] 7.3 Run `node .agents/perf/scripts/sky-shots.mjs after`
    - Confirm 32 `sky-after-*.png`, 32 `sky-diff-*.png` and `sky-shots-diff.json`; note any pair with `sizeMatch: false`, `rectMaxDeltaPx > 4` (orb, bow, stars or a cloud layer), or `sameDay: false`
    - _Requirements: 2.1, 2.3, 3.1, 6.1, 6.2, 6.3, 6.4, 6.5_

  - [ ] 7.4 Run `node .agents/perf/scripts/sky-check.mjs after`
    - All checks must pass: calm pause/resume, reduced motion, rain opacity .35, `.bal-sky` attributes, compositor audit, timings equal to the before run
    - _Requirements: 1.1, 1.2, 1.3, 1.4, 3.1, 3.2, 3.3, 3.4, 3.5, 3.6, 4.1, 4.2, 4.3, 4.4, 5.3_

  - [ ] 7.5 Run `node .agents/perf/scripts/sky-cost.mjs after`
    - Same machine, browser build, power state and settings as 2.5, with no other harness script active
    - _Requirements: 7.1, 7.2, 7.3, 7.6_

  - [ ] 7.6 Run `node .agents/perf/scripts/sky-summary.mjs`
    - Confirm `sky-summary.md` and `sky-summary.json` report the rule columns: animated states lower in CPU, GPU 3D and paint per frame; rainbow within +5% for CPU and GPU 3D
    - Record failed rules as findings; do not change code to chase them inside this task
    - _Requirements: 1.5, 7.4, 7.5, 7.6_

- [ ] 8. Present the results to the User and stop
  - Report the before/after screenshot pair paths, per-pair pixel difference values with the noise floor, `sky-check` results and the `sky-summary.md` table, including any failed rule
  - Do not run any deploy command in this or any other task. Deployment is a separate step outside this plan, done only after the User explicitly approves the screenshots and measurements
  - Stop the background perf Worker and mock server after reporting
  - _Requirements: 9.1, 9.2, 9.3_

## Notes

- Tasks marked with `*` are optional property tests and can be skipped; the required tests in 4.2 and 5.5 still cover Requirements 8.2–8.5 and 1.1–1.2.
- Property tests use plain `#[test]` functions with inputs generated by the in-file `rnd()` (no new dependency), at least 100 cases each, tagged `// Feature: sky-card-upgrade, Property N: …`.
- Tasks 1–3 must finish before any edit to `frontend/src/sky.rs` or `frontend/style.css`, so the BEFORE set reflects the old sky.
- Cloud sway and rain fall keyframes are written in `%` of wrappers sized in viewBox units, because today's `px` values run on SVG elements and mean viewBox units, not CSS px (see design, "Viewbox units under `xMidYMin slice`").
- No task deploys. Rebuilding `frontend/dist` (7.1) and restarting the local perf Worker (7.2) do not touch production.
- Harness runs (2.3–2.5, 7.3–7.5) run one at a time so they do not affect each other's CPU and GPU readings.
- `wrangler dev` and `mockserver.mjs` always run as background processes.

## Task Dependency Graph

```json
{
  "waves": [
    { "id": 0, "tasks": ["1.1"] },
    { "id": 1, "tasks": ["1.2", "1.3", "1.4", "1.5"] },
    { "id": 2, "tasks": ["2.1"] },
    { "id": 3, "tasks": ["2.2"] },
    { "id": 4, "tasks": ["2.3"] },
    { "id": 5, "tasks": ["2.4"] },
    { "id": 6, "tasks": ["2.5"] },
    { "id": 7, "tasks": ["3"] },
    { "id": 8, "tasks": ["4.1", "5.1"] },
    { "id": 9, "tasks": ["4.2", "5.2"] },
    { "id": 10, "tasks": ["4.3", "5.3"] },
    { "id": 11, "tasks": ["4.4", "5.4"] },
    { "id": 12, "tasks": ["4.5"] },
    { "id": 13, "tasks": ["4.6"] },
    { "id": 14, "tasks": ["4.7"] },
    { "id": 15, "tasks": ["5.5"] },
    { "id": 16, "tasks": ["6"] },
    { "id": 17, "tasks": ["7.1"] },
    { "id": 18, "tasks": ["7.2"] },
    { "id": 19, "tasks": ["7.3"] },
    { "id": 20, "tasks": ["7.4"] },
    { "id": 21, "tasks": ["7.5"] },
    { "id": 22, "tasks": ["7.6"] },
    { "id": 23, "tasks": ["8"] }
  ]
}
```
