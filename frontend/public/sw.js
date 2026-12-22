// Service worker ของกระปุกจด
// 1) เก็บไฟล์ของแอปไว้ในเครื่อง → เปิดแอปได้แม้ไม่มีเน็ต
// 2) รับแจ้งเตือน (push) แล้วแสดงบนจอ + กดแล้วเปิดแอปไปหน้าที่ถูกต้อง

const CACHE = "piggynote-v6";

self.addEventListener("install", (e) => {
  self.skipWaiting();
  e.waitUntil(caches.open(CACHE).then((c) => c.addAll(["/", "/manifest.webmanifest", "/icons/icon-192.png"])));
});

self.addEventListener("activate", (e) => {
  e.waitUntil(
    caches
      .keys()
      .then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
      .then(() => self.clients.claim())
  );
});

self.addEventListener("fetch", (e) => {
  const req = e.request;
  if (req.method !== "GET") return;
  const url = new URL(req.url);
  // ข้อมูลเงิน (/api) ต้องสดเสมอ ไม่แคช
  if (url.origin === location.origin && url.pathname.startsWith("/api/")) return;
  // วิดีโอพื้นหลัง (.mp4) และคำขอ Range (iOS Safari ใช้ 206 Partial Content ซึ่ง Cache API เก็บไม่ได้) → ให้เบราว์เซอร์โหลดตรงจาก CDN
  if (req.headers.has("range") || url.pathname.endsWith(".mp4")) return;

  // หน้าเว็บหลัก: เอาของใหม่จากเน็ตก่อน ถ้าไม่มีเน็ตค่อยใช้ของที่เก็บไว้
  // (เก็บสำเนาเฉพาะหน้าแอป "/" — หน้าอื่นเช่น privacy.html ไม่ต้องเก็บ ไม่งั้นจะไปทับหน้าแอป)
  if (req.mode === "navigate") {
    const isApp = url.origin === location.origin && url.pathname === "/";
    e.respondWith(
      fetch(req)
        .then((r) => {
          if (isApp && r.ok) {
            const copy = r.clone();
            caches.open(CACHE).then((c) => c.put("/", copy));
          }
          return r;
        })
        .catch(() => (isApp ? caches.match("/") : caches.match(req)).then((r) => r || Response.error()))
    );
    return;
  }
  // หน้าแอป "/" ถูกจัดการด้านบนแล้ว อย่าให้ส่วนล่างเอาไปเก็บซ้ำ
  if (url.origin === location.origin && url.pathname === "/") return;

  // ไฟล์ของแอป (wasm, css, ไอคอน) และฟอนต์: ใช้ของในเครื่องทันที แล้วแอบอัปเดตเบื้องหลัง
  const fonts = url.host === "fonts.googleapis.com" || url.host === "fonts.gstatic.com";
  if (url.origin !== location.origin && !fonts) return;
  const isHashed = url.origin === location.origin && /-[0-9a-f]{8,}(?:_bg\.wasm|\.(?:js|css))$/.test(url.pathname);
  e.respondWith(
    caches.open(CACHE).then((c) =>
      c.match(req).then((hit) => {
        if (hit && isHashed) return hit;
        const update = fetch(req)
          .then((r) => {
            const ct = r.headers.get("content-type") || "";
            const spaFallback = url.origin === location.origin && ct.includes("text/html");
            if ((r.ok || r.type === "opaque") && !spaFallback) {
              c.put(req, r.clone());
              if (isHashed) {
                const ext = url.pathname.endsWith("_bg.wasm") ? "_bg.wasm" : url.pathname.slice(url.pathname.lastIndexOf("."));
                c.keys().then((keys) =>
                  keys.forEach((k) => {
                    const p = new URL(k.url).pathname;
                    if (p !== url.pathname && p.endsWith(ext) && /-[0-9a-f]{8,}(?:_bg\.wasm|\.(?:js|css))$/.test(p)) {
                      c.delete(k);
                    }
                  })
                );
              }
            }
            return r;
          })
          .catch(() => hit || Response.error());
        return hit || update;
      })
    )
  );
});

function safeUrl(u) {
  if (typeof u !== "string" || !u.startsWith("/") || u.startsWith("//")) return "/";
  try {
    const parsed = new URL(u, self.location.origin);
    return parsed.origin === self.location.origin ? parsed.pathname + parsed.search + parsed.hash : "/";
  } catch (_) {
    return "/";
  }
}

self.addEventListener("push", (e) => {
  let d = {};
  try {
    d = e.data ? e.data.json() : {};
  } catch (_) {}
  const actions = Array.isArray(d.actions)
    ? d.actions
        .filter((a) => a && (a.action === "open" || a.action === "ask") && typeof a.title === "string")
        .slice(0, 2)
        .map((a) => ({ action: a.action, title: a.title.slice(0, 32) }))
    : [];
  const opts = {
    body: d.body || "",
    icon: "/icons/icon-192.png",
    badge: "/icons/icon-192.png",
    tag: typeof d.tag === "string" && d.tag.length <= 48 ? d.tag : "piggynote",
    data: {
      url: safeUrl(d.url),
      ask_url: typeof d.ask_url === "string" ? safeUrl(d.ask_url) : null,
    },
  };
  if (actions.length > 0) opts.actions = actions;
  e.waitUntil(self.registration.showNotification(d.title || "กระปุกจด", opts));
});

self.addEventListener("notificationclick", (e) => {
  e.notification.close();
  const data = e.notification.data || {};
  const target = e.action === "ask" && data.ask_url ? data.ask_url : data.url;
  const url = safeUrl(target);
  e.waitUntil(
    self.clients.matchAll({ type: "window", includeUncontrolled: true }).then((wins) => {
      for (const w of wins) {
        if ("focus" in w) return w.navigate(url).then((x) => (x || w).focus());
      }
      return self.clients.openWindow(url);
    })
  );
});
