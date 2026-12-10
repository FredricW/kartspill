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

const ROOT = new URL("./", self.location).href;
// Siden som sist ble hentet, til datafilene dens også er lagret. Se keep.
const NEXT = `${ROOT}?next`;

// Filene en side peker på.
function files(html) {
  const paths = [...(html.match(/\/kart-app-[\w.-]+/g) ?? []), ...EXTRA];
  return new Set(paths.map((path) => new URL(path, ROOT).href));
}

// Fjerner det ingen av de lagrede sidene peker på. Datafilene ryddes i keep.
async function tidy(cache) {
  const wanted = new Set([ROOT, NEXT]);
  for (const key of [ROOT, NEXT]) {
    const page = await cache.match(key);
    for (const url of page ? files(await page.text()) : []) {
      wanted.add(url);
    }
  }
  for (const request of await cache.keys()) {
    if (!wanted.has(request.url) && !isData(request.url)) {
      await cache.delete(request);
    }
  }
}

// Lagrer en side som er hentet, og alt den peker på. Den tar ikke plassen
// til den forrige før datafilene dens også er lagret. Spillet henter dem
// etter at det har startet, og uten dem kommer forsiden fram uten kart.
async function store(page) {
  const cache = await caches.open(CACHE);
  for (const url of files(await page.clone().text())) {
    if (!(await cache.match(url))) {
      await cache.add(url);
    }
  }
  await cache.put(NEXT, page);
  await tidy(cache);
}

// Spillet har hentet datafilene sine. `app` er navnet på skriptet det kjører.
// Filene lagres, og siden spillet kom fra blir den som brukes uten nett.
// Datafiler fra eldre versjoner fjernes.
async function keep(urls, app) {
  const cache = await caches.open(CACHE);
  const wanted = new Set(urls.map((url) => new URL(url, self.location).href));
  const added = await Promise.allSettled(
    [...wanted].map(async (url) => (await cache.match(url)) ?? cache.add(url)),
  );
  if (added.some((result) => result.status === "rejected")) {
    return;
  }
  const runs = async (key) => {
    const page = await cache.match(key);
    return page ? (await page.text()).includes(app) : false;
  };
  if (await runs(NEXT)) {
    await cache.put(ROOT, await cache.match(NEXT));
    await cache.delete(NEXT);
    await tidy(cache);
  } else if (!(await runs(ROOT))) {
    // En eldre fane. Det den bruker, er ikke det som skal ligge i lageret.
    return;
  }
  for (const request of await cache.keys()) {
    if (isData(request.url) && !wanted.has(request.url)) {
      await cache.delete(request);
    }
  }
}

async function page(event) {
  const cache = await caches.open(CACHE);
  const root = ROOT;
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
    event.waitUntil(keep(event.data.keep, String(event.data.app)).catch(() => {}));
  }
});
