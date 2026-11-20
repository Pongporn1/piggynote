// Resource sampling helpers: per-process CPU time from Chrome (SystemInfo.getProcessInfo),
// per-process memory from Windows (Get-Process), GPU counters via sampler.ps1.
import { spawn, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
const HERE = path.dirname(fileURLToPath(import.meta.url));

export async function procInfo(bcdp) {
  const { processInfo } = await bcdp.send('SystemInfo.getProcessInfo');
  return processInfo; // [{type:'browser'|'renderer'|'GPU'|'utility', id(pid), cpuTime(s)}]
}

/** CPU% (100 = one full core) per process type over a window. */
export function cpuDelta(a, b, wallS) {
  const byPid = new Map(a.map((p) => [p.id, p]));
  const out = {};
  for (const p of b) {
    const prev = byPid.get(p.id);
    const d = p.cpuTime - (prev ? prev.cpuTime : 0);
    if (d < 0) continue;
    out[p.type] = (out[p.type] || 0) + d;
  }
  const res = {};
  for (const [k, v] of Object.entries(out)) res[k] = +((v / wallS) * 100).toFixed(1);
  res.totalChrome = +((Object.values(out).reduce((x, y) => x + y, 0) / wallS) * 100).toFixed(1);
  return res;
}

export function memOf(pids) {
  const ps = `Get-Process -Id ${pids.join(',')} -ErrorAction SilentlyContinue | Select-Object Id,WorkingSet64,PrivateMemorySize64 | ConvertTo-Json -Compress`;
  try {
    const j = JSON.parse(execFileSync('pwsh', ['-NoProfile', '-Command', ps], { encoding: 'utf8' }) || '[]');
    const arr = Array.isArray(j) ? j : [j];
    return Object.fromEntries(arr.map((p) => [p.Id, { wsMB: +(p.WorkingSet64 / 1048576).toFixed(1), privMB: +(p.PrivateMemorySize64 / 1048576).toFixed(1) }]));
  } catch { return {}; }
}

/** Start GPU/CPU counter sampler for N seconds; returns a promise of parsed rows. */
export function startSampler(pids, seconds, outCsv) {
  return new Promise((resolve) => {
    const p = spawn('pwsh', ['-NoProfile', '-File', path.join(HERE, 'sampler.ps1'), '-Pids', pids.join(','), '-Seconds', String(seconds), '-Out', outCsv], { stdio: 'ignore' });
    p.on('exit', () => {
      try {
        const lines = fs.readFileSync(outCsv, 'utf8').replace(/^\uFEFF/, '').trim().split(/\r?\n/);
        const head = lines[0].split(',').map((h) => h.replace(/"/g, ''));
        resolve(lines.slice(1).map((l) => Object.fromEntries(l.split(',').map((v, i) => [head[i], isNaN(+v.replace(/"/g, '')) ? v.replace(/"/g, '') : +v.replace(/"/g, '')]))));
      } catch { resolve([]); }
    });
  });
}

export function avg(rows, key) { const v = rows.map((r) => r[key]).filter((x) => Number.isFinite(x)); return v.length ? +(v.reduce((a, b) => a + b, 0) / v.length).toFixed(2) : null; }
export function max(rows, key) { const v = rows.map((r) => r[key]).filter((x) => Number.isFinite(x)); return v.length ? +Math.max(...v).toFixed(2) : null; }
