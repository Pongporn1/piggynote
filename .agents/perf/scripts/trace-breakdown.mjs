// Summarise a Chrome trace: total time per event name, per thread (top N). Usage: node trace-breakdown.mjs <trace.json> [N]
import fs from 'node:fs';
const [file, nArg] = process.argv.slice(2);
const N = Number(nArg || 15);
const raw = JSON.parse(fs.readFileSync(file));
const ev = raw.traceEvents || raw;
const threads = {};
for (const e of ev) if (e.ph === 'M' && e.name === 'thread_name') threads[`${e.pid}:${e.tid}`] = e.args.name;
const per = {};
let t0 = Infinity, t1 = 0;
for (const e of ev) {
  if (e.ph !== 'X' || !e.dur) continue;
  const th = threads[`${e.pid}:${e.tid}`] || `${e.pid}:${e.tid}`;
  if (!/CrRendererMain|Compositor|CompositorTileWorker|VizCompositorThread|CrGpuMain|Raster/.test(th)) continue;
  t0 = Math.min(t0, e.ts); t1 = Math.max(t1, e.ts + e.dur);
  const k = `${th.replace(/\d+$/, '')} | ${e.name}`;
  (per[k] ||= { ms: 0, n: 0 });
  per[k].ms += e.dur / 1000; per[k].n++;
}
const win = (t1 - t0) / 1000;
console.log(`trace window ${win.toFixed(0)} ms`);
const rows = Object.entries(per).sort((a, b) => b[1].ms - a[1].ms).slice(0, N)
  .map(([k, v]) => ({ 'thread | event': k.slice(0, 70), totalMs: +v.ms.toFixed(1), count: v.n, pctOfWindow: +((v.ms / win) * 100).toFixed(1) }));
console.table(rows);
