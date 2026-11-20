# Requirements Document

## Introduction

The balance card shows an animated sky behind the remaining-balance figure (`frontend/src/sky.rs` and the sky section of `frontend/style.css`, roughly lines 3059–3190). The weather follows the money state (clear, cloudy, rain, rainbow) and the sky colour follows the local time (dawn, day, dusk, night), in light and dark themes.

Today three animations force the browser to repaint on the main thread every frame:

- The sun glow (`.sky-orb`, keyframes `sky-glow`) animates `box-shadow`.
- The cloud layers (`.clouds.far`, `.clouds.bank`, `.clouds.near`, keyframes `cloud-sway` / `cloud-sway-s`) animate `transform` on SVG `<g>` elements that sit under an SVG `feGaussianBlur` filter inside one inline SVG.
- The rain layers (`.r-far .fall`, `.r-mid .fall`, `.r-near .fall`, keyframes `rain-fall`) animate `transform` on SVG `<g>` elements inside the same inline SVG.

The stars (`sky-twinkle`) and the lightning flash (`sky-flash`) already animate only `opacity` on HTML elements.

This feature makes the sky cheaper to animate so the app uses less battery. It does not add weather states, does not redesign the sky, and does not add pausing logic or settings. Tiny, practically unnoticeable visual differences are acceptable (for example slightly fewer raindrops or a slightly softer sun glow). A clearly different look or motion is not acceptable.

## Glossary

- **Sky_Component**: The Leptos `Sky` component in `frontend/src/sky.rs` that renders the `.bal-sky` element and its children.
- **Sky_Scene**: The static markup produced by `scene()` in `frontend/src/sky.rs` (clouds and raindrops), or whatever replaces it.
- **Sky_Stylesheet**: The sky section of `frontend/style.css` (selectors under `.bal-sky`, `.sky-*`, `.sky-svg` and the related `@keyframes`).
- **Sky**: The Sky_Component, Sky_Scene and Sky_Stylesheet together.
- **Weather_State**: One of `clear`, `cloudy`, `rain`, `rainbow`, chosen by `weather(skin)` and applied as class `w-<state>`.
- **Time_Of_Day**: One of `dawn`, `day`, `dusk`, `night`, chosen by `time_of(minute)` and applied as class `t-<time>`.
- **Theme**: The light or dark colour scheme, selected by `data-theme` on the root element or by `prefers-color-scheme` when no `data-theme` is set.
- **Sky_Combination**: One pairing of Weather_State × Time_Of_Day × Theme. There are 32 Sky_Combinations (4 × 4 × 2).
- **Animated_State**: The Weather_States `clear`, `cloudy` and `rain`.
- **Sky_Animation**: Any CSS animation that runs on an element inside `.bal-sky`, including the sun glow, cloud sway, rain fall, star twinkle, lightning flash and rainbow entrance.
- **Compositor_Property**: A CSS property the browser can animate without main-thread repaint, limited to `transform` and `opacity` for this feature.
- **Calm_Controller**: The existing `window.piggyCalm` script in `frontend/index.html` that pauses infinite animations after 8 seconds without input and while the page scrolls, and resumes them on input.
- **Reduced_Motion_Mode**: The state in which the device reports `prefers-reduced-motion: reduce`.
- **Measurement_Harness**: The Playwright and mock API scripts in `.agents/perf/scripts` that record Chrome per-process CPU and Windows GPU 3D engine utilisation.
- **Sky_Cost**: The CPU time of all Chrome processes plus the Windows GPU 3D engine utilisation, recorded by the Measurement_Harness while only the Sky changes on screen.
- **Baseline_Measurement**: The Sky_Cost recorded per Weather_State on the code before this feature.
- **Upgraded_Measurement**: The Sky_Cost recorded per Weather_State on the code after this feature, under the same conditions as the Baseline_Measurement.
- **Screenshot_Set**: One screenshot of the balance card for each of the 32 Sky_Combinations, taken at a fixed animation time.
- **Build_Gate**: The commands `cargo check -p piggy-frontend -p piggy-worker --target wasm32-unknown-unknown` and `cargo test -p piggy-core -p piggy-frontend`.
- **User**: The project owner who reviews screenshots and measurements and approves deployment.
- **Upgrade_Process**: The implementation, verification and release steps carried out for this feature.

## Requirements

### Requirement 1: Animate the sky with compositor-only properties

**User Story:** As a phone user, I want the sky behind my balance to animate without constant repainting, so that the app drains less battery.

#### Acceptance Criteria

1. THE Sky_Stylesheet SHALL animate every Sky_Animation using only Compositor_Properties in its keyframes.
2. THE Sky_Stylesheet SHALL apply the sun glow animation to an HTML element whose keyframes change only `opacity` or `transform`.
3. THE Sky_Stylesheet SHALL apply each cloud sway animation to an HTML element that the browser can promote to its own compositing layer, with no SVG filter applied to the animated element or to any ancestor of the animated element.
4. THE Sky_Stylesheet SHALL apply each rain fall animation to an HTML element that the browser can promote to its own compositing layer, with no SVG filter applied to the animated element or to any ancestor of the animated element.
5. WHILE an Animated_State is shown and the Calm_Controller is not paused, THE Sky SHALL keep the per-frame main-thread paint work of the Sky region below the per-frame paint work recorded for the same Weather_State in the Baseline_Measurement.

### Requirement 2: Keep the current look

**User Story:** As a user, I want the sky to look the same after the upgrade, so that the change goes unnoticed except for better battery life.

#### Acceptance Criteria

1. THE Sky SHALL show the same elements per Sky_Combination as before this feature: sun or moon, stars, far clouds, cloud bank, near clouds, three rain depth layers, lightning flash and rainbow, each under the same Weather_State and Time_Of_Day conditions as before.
2. THE Sky SHALL take every colour from the existing CSS custom properties (`--sky`, `--sky2`, `--orb`, `--orb-glow`, `--cloud`, `--cloud-shade`, `--cloud-hi`, `--cloud-edge`, `--star`, `--rain`) with the existing values per Theme, Time_Of_Day and Weather_State.
3. THE Sky SHALL place each cloud, the sun or moon, the rainbow and the stars within 4 CSS pixels of their position before this feature at the same animation time.
4. THE Sky SHALL show, in each rain depth layer, at least 75% of the raindrop count of that layer before this feature (44 far, 28 mid, 14 near drops).
5. THE Sky SHALL keep each layer's soft cloud edge, shaded underside and top highlight.
6. WHEN the Weather_State or Time_Of_Day changes, THE Sky SHALL fade between states with the existing transition durations (0.8 s for the background, 0.9 s for cloud and rain opacity).

### Requirement 3: Keep the current motion

**User Story:** As a user, I want the clouds, rain, sun and stars to move the way they do now, so that the sky feels unchanged.

#### Acceptance Criteria

1. THE Sky SHALL sway the far clouds by ±16 viewBox units over a 46 s alternating cycle, the near clouds by ±16 viewBox units over a 30 s alternate-reverse cycle, and the cloud bank by ±8 viewBox units over a 60 s alternating cycle, where a viewBox unit is one unit of the scene's `viewBox="0 0 400 200"` under `xMidYMin slice` (today's `±16px` / `±8px` keyframes run on SVG elements, so they already mean viewBox units).
2. WHILE the Weather_State is `rain`, THE Sky SHALL move each rain depth layer downward by 200 viewBox units per cycle in a seamless loop with periods of 1.15 s (far), 0.8 s (mid) and 0.55 s (near), at the existing 12° tilt around viewBox point (200, 100).
3. WHILE the Time_Of_Day is not `night` and the sun is visible, THE Sky SHALL pulse the sun glow over a 4 s alternating cycle with a peak glow size within 15% of the current peak (`0 0 0 9px` ring and `0 0 28px 12px` halo).
4. WHILE the Time_Of_Day is `night` and the Weather_State is `clear` or `rainbow`, THE Sky SHALL twinkle the stars over a 3.2 s alternating cycle between opacity 0.9 and 0.45.
5. WHILE the Weather_State is `rain`, THE Sky SHALL run the lightning flash on a 14 s cycle that starts after a 4 s delay, with the existing keyframe opacity steps.
6. WHEN the Weather_State becomes `rainbow`, THE Sky SHALL play the rainbow entrance over 1.4 s with the existing spring easing.

### Requirement 4: Keep pausing and reduced-motion behaviour

**User Story:** As a user, I want the existing idle pause and reduced-motion setting to keep working on the sky, so that I get the same battery savings and comfort as today.

#### Acceptance Criteria

1. WHEN the Calm_Controller pauses animations after 8 seconds without input or while the page scrolls, THE Sky SHALL pause every infinite Sky_Animation.
2. WHEN the Calm_Controller resumes animations, THE Sky SHALL resume every paused Sky_Animation from the paused position.
3. WHILE Reduced_Motion_Mode is active, THE Sky SHALL show every Sky_Combination without any running Sky_Animation.
4. WHILE Reduced_Motion_Mode is active and the Weather_State is `rain`, THE Sky SHALL show the far and mid rain layers at opacity 0.35.
5. THE Sky SHALL use the existing Calm_Controller and the existing `prefers-reduced-motion` media query without adding new pausing logic or new user settings.

### Requirement 5: Keep scope limited

**User Story:** As the project owner, I want the change limited to the sky, so that nothing else in the app changes.

#### Acceptance Criteria

1. THE Sky SHALL keep the existing `weather(skin)` and `time_of(minute)` mappings.
2. THE Sky SHALL keep the set of Weather_States to `clear`, `cloudy`, `rain` and `rainbow`.
3. THE Sky SHALL keep the `.bal-sky` element below the balance card content, with `pointer-events: none` and `aria-hidden="true"`.
4. THE Sky SHALL produce a Sky_Scene that is identical across repeated renders.

### Requirement 6: Verify visual parity with screenshots

**User Story:** As the project owner, I want before and after screenshots of every sky combination, so that I can confirm the look did not change.

#### Acceptance Criteria

1. THE Measurement_Harness SHALL capture a before Screenshot_Set from the code before this feature and an after Screenshot_Set from the code after this feature.
2. THE Measurement_Harness SHALL capture each screenshot pair at the same viewport size, device pixel ratio, mock data and animation time.
3. THE Measurement_Harness SHALL save both Screenshot_Sets under `.agents/perf/results` with file names that identify the Weather_State, Time_Of_Day, Theme and before or after.
4. WHEN both Screenshot_Sets are captured, THE Measurement_Harness SHALL report a per-pair pixel difference value for each of the 32 Sky_Combinations, together with a same-version noise floor, for the User to judge.
5. WHEN both Screenshot_Sets are captured, THE Measurement_Harness SHALL report, for each of the 32 Sky_Combinations, the largest position difference of the sun or moon, rainbow, stars and each cloud layer between the before and after screenshots, and flag every difference above the 4 CSS px limit of Requirement 2.3.

### Requirement 7: Measure sky cost before and after

**User Story:** As the project owner, I want sky-only CPU and GPU measurements per weather, so that I know the battery saving is real.

#### Acceptance Criteria

1. THE Measurement_Harness SHALL record the Baseline_Measurement and the Upgraded_Measurement for each Weather_State on the same machine, browser build, viewport, Theme and Time_Of_Day.
2. THE Measurement_Harness SHALL keep the Calm_Controller awake and keep every element outside the Sky static during each Sky_Cost recording, so that the recorded cost comes from the Sky.
3. THE Measurement_Harness SHALL record each Weather_State at least 3 times and report the median Chrome CPU time per second and median GPU 3D utilisation.
4. WHEN the Upgraded_Measurement is complete, THE Measurement_Harness SHALL report, for each Weather_State that is an Animated_State, a median Chrome CPU time and a median GPU 3D utilisation that are both lower than the Baseline_Measurement median for that Weather_State.
5. WHEN the Upgraded_Measurement is complete, THE Measurement_Harness SHALL report, for the `rainbow` Weather_State, a median Chrome CPU time and a median GPU 3D utilisation that are each no more than 5% above the Baseline_Measurement median.
6. THE Measurement_Harness SHALL save the raw recordings and a before/after summary table under `.agents/perf/results`.

### Requirement 8: Pass the build and tests

**User Story:** As the project owner, I want the build and tests to pass, so that the upgrade does not break the app.

#### Acceptance Criteria

1. WHEN the change is complete, THE Build_Gate SHALL finish with zero errors.
2. THE Sky_Component tests SHALL check that the Sky_Scene is identical across repeated renders.
3. THE Sky_Component tests SHALL check that the Sky_Scene contains the far, bank and near cloud layers.
4. THE Sky_Component tests SHALL check the raindrop count of each rain depth layer against the count defined by the new structure.
5. THE Sky_Component tests SHALL check the existing `weather(skin)` and `time_of(minute)` mappings.
6. THE Sky_Component tests SHALL keep every existing test in `frontend/src/sky.rs` (`maps_money_state_to_weather_and_clock_to_time`, `scene_is_stable_and_complete`, `dump_scene_for_preview`) and its current assertions, updating them for the new structure instead of deleting them.

### Requirement 9: Deploy only after approval

**User Story:** As the project owner, I want to approve the results before deployment, so that nothing ships without my review.

#### Acceptance Criteria

1. WHEN the Screenshot_Sets and the before/after measurements are ready, THE Upgrade_Process SHALL present the screenshot pairs, pixel difference values and measurement summary to the User.
2. IF the User has not approved the screenshot pairs and measurement summary, THEN THE Upgrade_Process SHALL leave the production deployment unchanged.
3. THE Upgrade_Process SHALL not run any deploy command as part of its implementation tasks; deployment happens only as a separate step after the User approves.
