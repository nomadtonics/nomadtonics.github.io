// Nocturne service worker v2 (28 Dec 2026): sender-named push
// notifications with deep links, plus cache versioning so updates
// actually reach installed home-screen apps.
//
// Privacy: the relay never learns display names. The app syncs a
// local map of opaque per-contact push tokens -> {name, chatId}
// into IndexedDB on this device only. A push payload carries just
// the token (+ message id); this worker resolves the name locally.
const CACHE = 'nocturne-v51-20261231';
const DB_NAME = 'nocturne-push';
const STORE = 'kv';

function idb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => req.result.createObjectStore(STORE);
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}
async function idbGet(key) {
  try {
    const db = await idb();
    return await new Promise((resolve, reject) => {
      const r = db.transaction(STORE).objectStore(STORE).get(key);
      r.onsuccess = () => resolve(r.result);
      r.onerror = () => reject(r.error);
    });
  } catch (_) { return undefined; }
}
async function idbPut(key, value) {
  try {
    const db = await idb();
    await new Promise((resolve, reject) => {
      const r = db.transaction(STORE, 'readwrite').objectStore(STORE).put(value, key);
      r.onsuccess = () => resolve();
      r.onerror = () => reject(r.error);
    });
  } catch (_) {}
}

self.addEventListener('install', e => {
  e.waitUntil(
    caches.open(CACHE)
      .then(c => c.addAll(['/manifest.webmanifest', '/icon.svg', '/icon-192.png']))
      .catch(() => {})
      .then(() => self.skipWaiting())
  );
});
self.addEventListener('activate', e => {
  e.waitUntil((async () => {
    const keys = await caches.keys();
    await Promise.all(keys.filter(k => k !== CACHE).map(k => caches.delete(k)));
    await self.clients.claim();
  })());
});

// App -> worker: contact token map + identity for resubscription.
self.addEventListener('message', e => {
  const d = e.data || {};
  if (d.type === 'nocturne-contacts' && Array.isArray(d.entries)) {
    e.waitUntil(idbPut('contacts', d.entries));
  }
  if (d.type === 'nocturne-identity' && d.identityId) {
    e.waitUntil(idbPut('identityId', d.identityId));
  }
  if (d.type === 'nocturne-skip-waiting') self.skipWaiting();
});

self.addEventListener('fetch', e => {
  if (e.request.method !== 'GET') return;
  const u = new URL(e.request.url);
  if (u.origin !== self.location.origin) return;
  if (u.pathname.startsWith('/v1/') || u.pathname === '/health') return; // relay: network only
  // Network-first for everything app-shell related so a new deploy
  // is picked up on the next open; cache is only an offline fallback.
  e.respondWith((async () => {
    try {
      const r = await fetch(e.request);
      if (r.ok) {
        const c = await caches.open(CACHE);
        c.put(e.request, r.clone()).catch(() => {});
      }
      return r;
    } catch (_) {
      const hit = await caches.match(e.request, { ignoreSearch: true });
      if (hit) return hit;
      if (e.request.mode === 'navigate') {
        const root = await caches.match('/', { ignoreSearch: true });
        if (root) return root;
      }
      throw _;
    }
  })());
});

self.addEventListener('push', e => {
  e.waitUntil((async () => {
    let d = {};
    try { d = e.data ? e.data.json() : {}; } catch (_) {}
    const token = d.token || '';
    const msg = d.msg || '';
    const kind = d.kind || 'chat';
    let name = '';
    let chatId = '';
    if (token) {
      const entries = (await idbGet('contacts')) || [];
      const found = entries.find(x => x && x[0] === token);
      if (found) { name = found[1] || ''; chatId = found[2] || ''; }
    }
    const url = chatId
      ? '/?chat=' + encodeURIComponent(chatId) + (msg ? '&msg=' + encodeURIComponent(msg) : '') + (kind === 'group' ? '&group=1' : '')
      : '/';
    // If the app is already open and visible, refresh it in place
    // instead of posting a duplicate banner.
    const wins = await clients.matchAll({ type: 'window', includeUncontrolled: true });
    const visible = wins.find(c => c.visibilityState === 'visible' || c.focused);
    if (visible) {
      wins.forEach(c => c.postMessage({ type: 'nocturne-push-refresh', chat: chatId, msg }));
      return;
    }
    const title = name || 'New message';
    const body = name ? 'New message' : 'Tap to open Nocturne';
    await self.registration.showNotification(title, {
      body,
      icon: '/icon-192.png',
      badge: '/icon-192.png',
      tag: chatId ? 'nocturne-chat-' + chatId : 'nocturne-message',
      renotify: true,
      timestamp: Date.now(),
      data: { url, chat: chatId, msg, kind },
    });
  })());
});

self.addEventListener('notificationclick', e => {
  e.notification.close();
  const data = e.notification.data || {};
  const url = data.url || '/';
  e.waitUntil((async () => {
    const wins = await clients.matchAll({ type: 'window', includeUncontrolled: true });
    if (wins.length) {
      const client = wins[0];
      await client.focus().catch(() => {});
      client.postMessage({ type: 'nocturne-open-chat', chat: data.chat || '', msg: data.msg || '', kind: data.kind || 'chat', url });
    } else {
      await clients.openWindow(url);
    }
  })());
});

// If the push subscription rotates, re-register it with the relay
// so notifications do not silently stop.
self.addEventListener('pushsubscriptionchange', (event) => {
  // The service worker has no identity key, so it cannot register
  // the new subscription with the relay (signed requests only).
  // Re-subscribe with the relay's current VAPID key here; the app
  // registers it with a signed request next time it opens.
  event.waitUntil((async () => {
    try {
      const res = await fetch('/v1/push/public-key');
      const data = await res.json();
      if (!data.public_key) return;
      const key = Uint8Array.from(
        atob(data.public_key.replace(/-/g, '+').replace(/_/g, '/')),
        (c) => c.charCodeAt(0)
      );
      await self.registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: key,
      });
    } catch (_) {}
  })());
});

self.addEventListener('notificationclick', e => {
  e.notification.close();
  const data = e.notification.data || {};
  const url = data.url || '/';
  e.waitUntil((async () => {
    const wins = await clients.matchAll({ type: 'window', includeUncontrolled: true });
    if (wins.length) {
      const client = wins[0];
      await client.focus().catch(() => {});
      client.postMessage({ type: 'nocturne-open-chat', chat: data.chat || '', msg: data.msg || '', kind: data.kind || 'chat', url });
    } else {
      await clients.openWindow(url);
    }
  })());
});

// If the push subscription rotates, re-register it with the relay
// so notifications do not silently stop.
self.addEventListener('pushsubscriptionchange', e => {
  e.waitUntil((async () => {
    try {
      const sub = e.newSubscription || await self.registration.pushManager.subscribe(
        e.oldSubscription ? e.oldSubscription.options : { userVisibleOnly: true });
      const identityId = await idbGet('identityId');
      if (identityId && sub) {
        await fetch('/v1/push/' + encodeURIComponent(identityId), {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify(sub),
        });
      }
    } catch (_) {}
  })());
});
