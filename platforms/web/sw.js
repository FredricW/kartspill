// Tjenestearbeider: gjør at spillet starter uten nett.
//
// Siden hentes fra nettet når det går, og fra lageret ellers. Filene siden
// peker på har en hash i navnet og endrer seg aldri, så de hentes fra lageret
// først. Det samme gjelder datafilene under assets/, som spillet henter etter
// at det har startet: de har fingeravtrykket sitt i adressen.

const CACHE = "kartspill";
const EXTRA = ["manifest.webmanifest", "icon-180.png", "icon-192.png", "icon-512.png"];
// Så lenge venter vi på nettet før den lagrede siden brukes.
const PAGE_TIMEOUT_MS = 3000;

// Om adressen er en datafil: en kartpakke, terrenglag eller emblemer.
const isData = (url) => new URL(url).pathname.startsWith(new URL("assets/", self.location).pathname);

// Lagrer siden og alt den peker på, og fjerner filer fra eldre versjoner.
async function store(page) {
  const cache = await caches.open(CACHE);
  const html = await page.clone().text();
  const root = new URL("./", self.location).href;
  const wanted = new Set([root]);
  for (const path of [...(html.match(/\/kart-app-[\w.-]+/g) ?? []), ...EXTRA]) {
    wanted.add(new URL(path, root).href);
  }
  for (const url of wanted) {
    if (url !== root && !(await cache.match(url))) {
      await cache.add(url);
    }
  }
  // Siden lagres sist, så den aldri peker på filer som mangler.
  await cache.put(root, page);
  // Datafilene ryddes når spillet sier hvilke det bruker, se keep.
  for (const request of await cache.keys()) {
    if (!wanted.has(request.url) && !isData(request.url)) {
      await cache.delete(request);
    }
  }
}

// Lagrer datafilene spillet bruker, og fjerner dem fra eldre versjoner.
async function keep(urls) {
  const cache = await caches.open(CACHE);
  const wanted = new Set(urls.map((url) => new URL(url, self.location).href));
  for (const url of wanted) {
    if (!(await cache.match(url))) {
      await cache.add(url);
    }
  }
  for (const request of await cache.keys()) {
    if (isData(request.url) && !wanted.has(request.url)) {
      await cache.delete(request);
    }
  }
}

async function page(event) {
  const cache = await caches.open(CACHE);
  const root = new URL("./", self.location).href;
  const fresh = fetch(root, { cache: "no-cache" }).then((response) => {
    if (response.ok) {
      event.waitUntil(store(response.clone()).catch(() => {}));
    }
    return response;
  });
  const saved = await cache.match(root);
  if (!saved) {
    return fresh;
  }
  const timeout = new Promise((resolve) => setTimeout(() => resolve(saved), PAGE_TIMEOUT_MS));
  return Promise.race([fresh.then((response) => (response.ok ? response : saved)).catch(() => saved), timeout]);
}

async function asset(event) {
  const request = event.request;
  const cache = await caches.open(CACHE);
  const saved = await cache.match(request);
  if (saved) {
    return saved;
  }
  const response = await fetch(request);
  // En datafil lagres med en gang den er hentet, så den ikke hentes to ganger.
  if (response.ok && isData(request.url)) {
    event.waitUntil(cache.put(request, response.clone()).catch(() => {}));
  }
  return response;
}

self.addEventListener("install", (event) => {
  event.waitUntil(
    fetch("./", { cache: "no-cache" })
      .then(store)
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener("activate", (event) => {
  event.waitUntil(self.clients.claim());
});

self.addEventListener("fetch", (event) => {
  const request = event.request;
  if (request.method !== "GET" || new URL(request.url).origin !== self.location.origin) {
    return;
  }
  event.respondWith(request.mode === "navigate" ? page(event) : asset(event));
});

self.addEventListener("message", (event) => {
  if (Array.isArray(event.data?.keep)) {
    event.waitUntil(keep(event.data.keep).catch(() => {}));
  }
});
