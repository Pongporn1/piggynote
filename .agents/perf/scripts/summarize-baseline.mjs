import fs from 'node:fs';
const j = JSON.parse(fs.readFileSync(new URL('../results/baseline.json', import.meta.url)));
const rows = [];
for (const [k, s] of Object.entries(j.summary)) {
  if (k.endsWith('-nav')) continue;
  rows.push({ case: k, ttfb: s.ttfb?.p50, fcp: s.fcp?.p50, fcpP95: s.fcp?.p95, lcp: s.lcp?.p50, lcpP95: s.lcp?.p95, ready: s.readyMs?.p50, readyP95: s.readyMs?.p95,
    clsMax: s.cls?.max, tbt: s.tbt?.p50, tbtP95: s.tbt?.p95, heapMB: s.jsHeapMB?.p50, wasmMB: s.wasmMemMB?.p50, nodes: s.domNodes?.p50 });
}
console.table(rows);
console.log('--- tab switch interaction latency (Event Timing) p50/p95/max ms ---');
for (const [k, s] of Object.entries(j.summary)) if (k.endsWith('-nav')) console.log(k.padEnd(17), Object.entries(s).map(([t, v]) => `${t}=${v.p50}/${v.p95}/${v.max}`).join('  '));
console.log('--- service worker controlling page (mobile-1000) ---');
for (const ph of ['cold', 'warm1', 'warm2']) console.log(ph, j.app['mobile-1000'][ph].map((r) => r.swControlled).join(','));
console.log('--- api calls (desktop-1000, 5 contexts x 3 opens = 15 opens) ---');
console.log(JSON.stringify(j.apiCalls['desktop-1000'].api));
for (const ph of ['cold', 'warm2']) {
  const r = j.app['mobile-1000'][ph][0];
  console.log(`--- mobile-1000 ${ph}: assets ---`);
  for (const a of [...r.assets, ...r.fonts]) console.log(' ', a.name.padEnd(52), String(a.ms).padStart(6), 'ms  xfer', String(a.kb).padStart(5), 'KB');
  console.log('  long tasks [start,dur]:', JSON.stringify(r.longTasks));
}
const errs = Object.values(j.app).flatMap((v) => v.cold.flatMap((r) => r.errors || []));
console.log('page errors in cold runs:', errs.length, errs.slice(0, 3));
