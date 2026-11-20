import fs from 'node:fs';
const j = JSON.parse(fs.readFileSync(new URL('../results/smooth.json', import.meta.url)));
const rows = [];
for (const [k, r] of Object.entries(j.runs)) {
  for (const t of ['idleHome', 'scroll_home', 'scroll_history', 'scroll_stats', 'tabSwitch50', 'modal20', 'typing']) {
    const x = r[t];
    rows.push({ run: k, test: t, fps: x.fps, p50: x.frameMs.p50, p95: x.frameMs.p95, p99: x.frameMs.p99, maxFrame: x.frameMs.max, jank33: x.jank33, jank50: x.jank50, frames: x.frames,
      longTasks: x.longTasks, ltMax: x.longTaskMaxMs, ltSum: x.longTaskSumMs,
      latP50: (x.latencyAll || x.latency || x.keyLatency)?.p50 ?? '', latP95: (x.latencyAll || x.latency || x.keyLatency)?.p95 ?? '', latMax: (x.latencyAll || x.latency || x.keyLatency)?.max ?? '' });
  }
}
console.table(rows);
for (const [k, r] of Object.entries(j.runs)) console.log(k, 'tab latency by tab p50/p95/max:', Object.entries(r.tabSwitch50.latencyByTab).map(([t, s]) => `${t}=${s.p50}/${s.p95}/${s.max}`).join(' '), '| after:', JSON.stringify(r.after), '| errors', r.errors.length, '| scrollHeight hist', r.scroll_history.scrollHeight);
