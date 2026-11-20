import fs from 'node:fs';
const j = JSON.parse(fs.readFileSync(new URL(`../results/${process.argv[2] || 'longsession.json'}`, import.meta.url)));
const s = j.samples;
console.log(`minutes ${j.minutes}, dataset ${j.dataset}, samples ${s.length}, errors ${j.errors.length}, finished ${j.at}`);
console.table(s.filter((x, i) => i % 5 === 0 || i === s.length - 1).map((x) => ({ min: x.min, loops: x.loops, net: x.net, outage: x.outage, heapMB: x.jsHeapMB, wasmMB: x.wasmMB, nodes: x.domNodes, listeners: x.listeners, rendPrivMB: x.rendererPrivMB, gpuPrivMB: x.gpuPrivMB, cpuRend: x.cpuRendererPct, cpuGpu: x.cpuGpuPct, probeMs: x.probeTabSwitchMs, lt: x.longTasksSinceLast })));
// linear trend (least squares) per minute
const lin = (k) => { const pts = s.filter((x) => Number.isFinite(x[k])); const n = pts.length; const mx = pts.reduce((a, p) => a + p.min, 0) / n; const my = pts.reduce((a, p) => a + p[k], 0) / n;
  const b = pts.reduce((a, p) => a + (p.min - mx) * (p[k] - my), 0) / pts.reduce((a, p) => a + (p.min - mx) ** 2, 0); return +b.toFixed(3); };
console.log('slope per minute:', JSON.stringify({ jsHeapMB: lin('jsHeapMB'), wasmMB: lin('wasmMB'), domNodes: lin('domNodes'), rendererPrivMB: lin('rendererPrivMB'), gpuPrivMB: lin('gpuPrivMB'), cpuRendererPct: lin('cpuRendererPct'), probeTabSwitchMs: lin('probeTabSwitchMs') }));
const first10 = s.slice(0, 10), last10 = s.slice(-10);
const avg = (a, k) => +(a.reduce((x, y) => x + (y[k] || 0), 0) / a.length).toFixed(2);
console.log('first 10 min vs last 10 min:', JSON.stringify(Object.fromEntries(['jsHeapMB', 'rendererPrivMB', 'gpuPrivMB', 'cpuRendererPct', 'cpuGpuPct', 'probeTabSwitchMs'].map((k) => [k, [avg(first10, k), avg(last10, k)]]))));
console.log('api calls:', JSON.stringify(j.api));
console.log('errors:', JSON.stringify(j.errors.slice(0, 5)));
