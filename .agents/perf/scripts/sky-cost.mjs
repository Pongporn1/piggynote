// CPU/GPU cost of the sky per weather (t-day, light, mobile viewport, no CPU throttle, everything else frozen, app kept awake).
// usage: node sky-cost.mjs before|after   env RUNS (3) WIN (30 s)
import { launchSky, openHome, forceSky, freezeOthers, keepAwake, audit, paintStats, SKY } from './skylib.mjs';
import { procInfo, cpuDelta, startSampler, avg } from './reslib.mjs';
import { save, stamp } from './lib.mjs';
import path from 'node:path';
import fs from 'node:fs';

const label = process.argv[2] || 'before';
const RUNS = Number(process.env.RUNS || 3), WIN = Number(process.env.WIN || 30);
const STATES = ['static', 'clear', 'cloudy', 'rain', 'rainbow'];
const browser = await launchSky(false);
const bcdp = await browser.newBrowserCDPSession();
const { page } = await openHome(browser);
await keepAwake(page);
const START = Number(process.env.START || 0);
const prev = START ? JSON.parse(fs.readFileSync(path.join(SKY, `sky-cost-${label}.json`))) : null;
const out = { at: stamp(), label, runs: START + RUNS, windowS: WIN, windows: prev ? prev.windows.filter((w) => w.run < START) : [] };
for (let run = START; run < START + RUNS; run++) {
  const order = STATES.slice(run % STATES.length).concat(STATES.slice(0, run % STATES.length));
  for (const state of order) {
    for (let attempt = 0; attempt < 2; attempt++) {
      await forceSky(page, { weather: state === 'static' ? 'clear' : state, time: 'day', theme: 'light' });
      await freezeOthers(page, { pauseSky: state === 'static' });
      await page.waitForTimeout(5000);
      const a0 = await audit(page);
      const procs = await procInfo(bcdp);
      const gpuPid = procs.find((p) => p.type === 'GPU')?.id;
      const rend = procs.filter((p) => p.type === 'renderer').map((p) => p.id);
      const csv = path.join(SKY, 'logs', `counters-${label}-${run}-${state}.csv`);
      const sampler = startSampler([gpuPid, ...rend].filter(Boolean), WIN, csv);
      const A = await procInfo(bcdp); const t0 = Date.now();
      await page.waitForTimeout(WIN * 1000);
      const B = await procInfo(bcdp); const wall = (Date.now() - t0) / 1000;
      const rows = await sampler;
      const calmPaused = await page.evaluate(() => window.piggyCalm && window.piggyCalm.isPaused());
      const cpu = cpuDelta(A, B, wall);
      // paint per frame from a separate short trace (tracing cost excluded from the CPU window)
      const trace = path.join(SKY, 'logs', `trace-${label}-${run}-${state}.json`);
      await browser.startTracing(page, { path: trace, categories: ['devtools.timeline', 'disabled-by-default-devtools.timeline', 'disabled-by-default-devtools.timeline.frame', 'cc', 'gpu', 'viz'] });
      await page.waitForTimeout(5000);
      await browser.stopTracing();
      const ps = paintStats(trace, 5);
      const gpu3dChrome = rows.length ? +(rows.reduce((s, r) => s + [gpuPid, ...rend].reduce((x, p) => x + (Number(r[`gpu3d_${p}`]) || 0), 0), 0) / rows.length).toFixed(2) : null;
      const w = { run, state, attempt, wallS: +wall.toFixed(1), cpuPct: cpu, cpuMsPerS: +(cpu.totalChrome * 10).toFixed(1),
        gpu3d: { chrome: gpu3dChrome, gpuProc: avg(rows, `gpu3d_${gpuPid}`), all: avg(rows, 'gpu3d_all') },
        gpuDedMB: Math.max(0, ...rows.map((r) => Number(r[`gpuDedMB_${gpuPid}`]) || 0)), gpuShrMB: Math.max(0, ...rows.map((r) => Number(r[`gpuShrMB_${gpuPid}`]) || 0)),
        cpuPerfPct: avg(rows, 'cpuPerfPct'), skyAnims: a0.sky.length, outsideRunning: a0.outsideRunning, calmPaused, ...ps };
      w.valid = !calmPaused && a0.outsideRunning === 0 && (state === 'static' ? w.skyAnims === 0 : w.skyAnims > 0 && ps.drawFramesPerS > 10);
      out.windows.push(w);
      console.log(label, run, state.padEnd(8), 'cpu', w.cpuPct.totalChrome, '% gpu3d', w.gpu3d.chrome, 'paint/frame', w.paintMsPerFrame, 'frames/s', w.drawFramesPerS, 'anims', w.skyAnims, w.valid ? '' : 'INVALID');
      save(`sky/sky-cost-${label}.json`, out);
      if (w.valid) break;
    }
  }
}
await browser.close();
