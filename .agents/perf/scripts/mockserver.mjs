// Mock API + reverse proxy (no Playwright routing -> browser HTTP cache and Service Worker behave normally).
//   /api/*   -> answered here with deterministic mock data (never forwarded anywhere)
//   others   -> proxied to the local perf Worker (wrangler.perf.toml on :8790), headers passed through (ETag/304, gzip)
// One port per dataset size:  8791 = 50 tx, 8792 = 1,000 tx, 8793 = 5,000 tx
// Control: GET /__perf/stats, POST /__perf/reset, POST /__perf/delay?ms=N (extra API latency), POST /__perf/fail?on=1 (API returns 503)
import http from 'node:http';
import zlib from 'node:zlib';
import { makeData, FAKE_SUPA } from './lib.mjs';

const UPSTREAM = { host: '127.0.0.1', port: 8790 };
const PORTS = { 8791: 50, 8792: 1000, 8793: 5000 };

for (const [port, n] of Object.entries(PORTS)) {
  const data = makeData(n);
  const body = Object.fromEntries(Object.entries(data).map(([k, v]) => [k, JSON.stringify(v)]));
  const st = { n, api: {}, unmocked: [], delay: 0, fail: false, bytes: 0 };
  const server = http.createServer((req, res) => {
    const u = new URL(req.url, 'http://x');
    if (u.pathname.startsWith('/__perf/')) {
      if (u.pathname === '/__perf/reset') { st.api = {}; st.unmocked = []; st.bytes = 0; }
      if (u.pathname === '/__perf/delay') st.delay = Number(u.searchParams.get('ms') || 0);
      if (u.pathname === '/__perf/fail') st.fail = u.searchParams.get('on') === '1';
      res.writeHead(200, { 'content-type': 'application/json' });
      return res.end(JSON.stringify(st));
    }
    if (u.pathname.startsWith('/api/')) {
      const key = `${req.method} ${u.pathname}`;
      st.api[key] = (st.api[key] || 0) + 1;
      let chunks = [];
      req.on('data', (c) => chunks.push(c));
      req.on('end', () => setTimeout(() => {
        // gzip like Cloudflare does for application/json in production
        const send = (status, b) => {
          const gz = /gzip/.test(req.headers['accept-encoding'] || '') && b.length > 1024;
          const out = gz ? zlib.gzipSync(b) : Buffer.from(b);
          st.bytes += out.length;
          res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store', ...(gz ? { 'content-encoding': 'gzip' } : {}) });
          res.end(out);
        };
        if (st.fail && key !== 'GET /api/config') return send(503, '{"error":"perf mock outage"}');
        switch (key) {
          case 'GET /api/config': return send(200, JSON.stringify({ supabase_url: FAKE_SUPA, supabase_anon_key: 'perf' }));
          case 'GET /api/profile': return send(200, body.profile);
          case 'PUT /api/profile': return send(200, Buffer.concat(chunks).toString() || '{}');
          case 'GET /api/transactions': return send(200, body.txs);
          case 'GET /api/recurring': return send(200, body.recurring);
          case 'POST /api/recurring/sync': return send(200, '{"added":0}');
          case 'GET /api/loans': return send(200, body.loans);
          case 'GET /api/brain': return send(200, '[]');
          case 'GET /api/avatar': return send(200, '{"none":true}');
          case 'GET /api/ask/quota': return send(200, '{"used":null,"limit":10000,"backup":false}');
          case 'POST /api/rum': st.lastRum = Buffer.concat(chunks).toString().slice(0, 4096); res.writeHead(204); return res.end();
          case 'GET /api/push/key': return send(200, '{"key":"BPerfMockVapidPublicKeyAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"}');
          case 'POST /api/brain/refresh': case 'POST /api/ai/lines': case 'POST /api/ai/month':
            return send(503, '{"error":"perf mock: AI disabled"}');
          default: st.unmocked.push(key); return send(404, '{"error":"perf mock: not mocked"}');
        }
      }, st.delay));
      return;
    }
    const headers = { ...req.headers, host: `${UPSTREAM.host}:${UPSTREAM.port}` };
    const up = http.request({ ...UPSTREAM, path: req.url, method: req.method, headers }, (ur) => { res.writeHead(ur.statusCode, ur.headers); ur.pipe(res); });
    up.on('error', (e) => { res.writeHead(502); res.end(String(e)); });
    req.pipe(up);
  });
  server.keepAliveTimeout = 30000;
  server.listen(Number(port), '127.0.0.1', () => console.log(`mock :${port} -> ${n} tx`));
}
