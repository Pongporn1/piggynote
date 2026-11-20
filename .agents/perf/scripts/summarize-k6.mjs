import fs from 'node:fs';
const dir = new URL('../results/k6/', import.meta.url);
const order = ['vu1', 'vu10', 'vu50', 'vu100', 'ramp', 'spike', 'stress', 'soak'];
const csv = (f) => {
  try {
    const L = fs.readFileSync(new URL(f, dir), 'utf8').replace(/^\uFEFF/, '').trim().split(/\r?\n/);
    const h = L[0].split(',').map((x) => x.replace(/"/g, ''));
    return L.slice(1).map((l) => Object.fromEntries(l.split(',').map((v, i) => [h[i], +v.replace(/"/g, '') || v.replace(/"/g, '')])));
  } catch { return []; }
};
const rows = [];
for (const s of order) {
  let j; try { j = JSON.parse(fs.readFileSync(new URL(`k6-${s}.json`, dir))); } catch { continue; }
  const m = j.metrics, d = m.http_req_duration.values, f = m.http_req_failed.values;
  const mon = csv(`workerd-${s}.csv`).filter((r) => Number.isFinite(r.cpuCores));
  const status = {};
  for (const [k, v] of Object.entries(m)) { const mm = k.match(/^checks\{.*\}$/); if (mm) status[k] = v.values; }
  rows.push({
    scenario: s, maxVUs: m.vus_max?.values.max, requests: m.http_reqs.values.count, rps: +m.http_reqs.values.rate.toFixed(0),
    avgMs: +d.avg.toFixed(2), p50: +d.med.toFixed(2), p95: +d['p(95)'].toFixed(2), p99: +d['p(99)'].toFixed(2), maxMs: +d.max.toFixed(0),
    errPct: +(f.rate * 100).toFixed(3), failedChecks: m.checks?.values.fails ?? 0,
    workerdCpuCoresAvg: mon.length ? +(mon.reduce((a, r) => a + r.cpuCores, 0) / mon.length).toFixed(2) : null,
    workerdCpuCoresMax: mon.length ? Math.max(...mon.map((r) => r.cpuCores)) : null,
    workerdPrivMBmax: mon.length ? Math.max(...mon.map((r) => r.privMB)) : null,
  });
}
console.table(rows);
// error detail for failing scenarios
for (const s of ['ramp', 'spike', 'stress', 'soak']) {
  try {
    const log = fs.readFileSync(new URL(`k6-${s}.log`, dir), 'utf8');
    const lines = log.split(/\r?\n/).filter((l) => /WARN|ERRO|error|thresholds|crossed/i.test(l));
    const uniq = [...new Set(lines.map((l) => l.replace(/time="[^"]+"\s*/, '').replace(/\d+\.\d+\.\d+\.\d+:\d+/g, 'IP:PORT').slice(0, 170)))];
    if (uniq.length) console.log(`--- ${s} log (unique lines, first 6 of ${uniq.length}) ---\n` + uniq.slice(0, 6).join('\n'));
  } catch {}
}
