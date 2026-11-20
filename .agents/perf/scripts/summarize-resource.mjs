import fs from 'node:fs';
const j = JSON.parse(fs.readFileSync(new URL('../results/resource.json', import.meta.url)));
const rows = Object.entries(j.scenarios).map(([k, r]) => ({
  scenario: k, rendererCpu: r.cpuPct.renderer, gpuProcCpu: r.cpuPct.GPU, browserCpu: r.cpuPct.browser, chromeTotalCpu: r.cpuPct.totalChrome,
  gpu3dAvg: r.gpu3dPct_allProcs.avg, gpu3dMax: r.gpu3dPct_allProcs.max, gpuDedMB: r.gpuDedicatedMB_gpuProc, gpuShrMB: r.gpuSharedMB_gpuProc,
  sysCpuAvg: r.systemCpuPct.avg, cpuPerfAvg: r.cpuPerfPct.avg, rendPrivMB: r.rendererPrivMB.join('/'), gpuPrivMB: r.gpuProcPrivMB,
  heapGcMB: r.jsHeapAfterGcMB, wasmMB: r.wasmMB, nodes: r.domNodes, longTasks: r.longTasks.length, api: JSON.stringify(r.apiCallsDuringWindow),
}));
console.log(`window ${j.windowS}s, dataset ${j.dataset}, ${j.device}, measured ${j.at}`);
console.table(rows);
