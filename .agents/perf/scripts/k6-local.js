// PHASE 6 (C1 only): load the LOCAL perf Worker (wrangler.perf.toml on 127.0.0.1:8790).
// Endpoints chosen so no request can leave the machine:
//   GET /api/config               Rust handler, returns env vars (no DB)
//   GET /api/profile (no token)    Rust auth guard -> 401 before any Supabase call
//   GET /                          static asset (index.html)
//   GET /style-*.css               static asset (277 KB, gzip)
// Scenario picked with -e SCEN=vu1|vu10|vu50|vu100|ramp|spike|stress|soak
import http from 'k6/http';
import { check, sleep } from 'k6';

const BASE = __ENV.BASE || 'http://127.0.0.1:8790';
const CSS = __ENV.CSS || '/style-0bdafaf152eb5518.css';
const SCEN = __ENV.SCEN || 'vu1';
const S = {
  vu1: { executor: 'constant-vus', vus: 1, duration: '30s' },
  vu10: { executor: 'constant-vus', vus: 10, duration: '60s' },
  vu50: { executor: 'constant-vus', vus: 50, duration: '60s' },
  vu100: { executor: 'constant-vus', vus: 100, duration: '60s' },
  ramp: { executor: 'ramping-vus', startVUs: 0, stages: [{ duration: '30s', target: 25 }, { duration: '30s', target: 50 }, { duration: '30s', target: 100 }, { duration: '30s', target: 200 }, { duration: '15s', target: 0 }] },
  spike: { executor: 'ramping-vus', startVUs: 10, stages: [{ duration: '20s', target: 10 }, { duration: '5s', target: 300 }, { duration: '20s', target: 300 }, { duration: '5s', target: 10 }, { duration: '20s', target: 10 }] },
  stress: { executor: 'ramping-vus', startVUs: 0, stages: [{ duration: '40s', target: 100 }, { duration: '40s', target: 250 }, { duration: '40s', target: 400 }, { duration: '40s', target: 600 }, { duration: '20s', target: 0 }] },
  // soak: realistic pacing, each VU = a user doing ~1 request/second
  soak: { executor: 'constant-vus', vus: 30, duration: __ENV.SOAK || '30m' },
};
export const options = {
  scenarios: { [SCEN]: S[SCEN] },
  summaryTrendStats: ['avg', 'min', 'med', 'p(90)', 'p(95)', 'p(99)', 'max'],
  thresholds: { http_req_failed: ['rate<0.01'], http_req_duration: ['p(95)<500'] },
  discardResponseBodies: true,
  noConnectionReuse: false,
};
const REQS = [
  ['config', 40, () => http.get(`${BASE}/api/config`, { tags: { ep: 'config' } }), 200],
  ['auth401', 20, () => http.get(`${BASE}/api/profile`, { tags: { ep: 'auth401' } }), 401],
  ['index', 20, () => http.get(`${BASE}/`, { tags: { ep: 'index' }, headers: { 'Accept-Encoding': 'gzip' } }), 200],
  ['css', 20, () => http.get(`${BASE}${CSS}`, { tags: { ep: 'css' }, headers: { 'Accept-Encoding': 'gzip' } }), 200],
];
const TOTAL = REQS.reduce((a, r) => a + r[1], 0);
http.setResponseCallback(http.expectedStatuses(200, 401));
export default function () {
  let x = Math.random() * TOTAL;
  for (const [name, w, fn, want] of REQS) {
    if ((x -= w) <= 0) { const r = fn(); check(r, { [`${name} ${want}`]: (res) => res.status === want }); break; }
  }
  if (SCEN === 'soak') sleep(1);
}
export function handleSummary(data) {
  return { [`${__ENV.OUT || '.'}/k6-${SCEN}.json`]: JSON.stringify(data, null, 1) };
}
