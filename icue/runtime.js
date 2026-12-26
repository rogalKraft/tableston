// The iCUE side of the widget API (docs.elgato.com/icue/widgets), on top of PhoneBox's
// `window.phonebox`. bridge/src/widget.rs puts this in front of the widget's own scripts and fills in
// __WIDGET__: { uniqueId, key, language, properties, settings, translations, modules, groups, files, plugins, state }.
//
// Only what is really there is announced: a plugin that is missing keeps its *_initialized flag
// unset, so a widget can tell.
(function (W) {
  'use strict';
  const later = (fn) => setTimeout(fn, 0);
  const guard = (fn, ...args) => { try { return fn(...args); } catch (e) { console.error(e); } };

  // Qt style signal: connect / disconnect
  const signal = () => {
    const subs = new Set();
    return { connect: (f) => { subs.add(f); }, disconnect: (f) => { subs.delete(f); }, emit: (...a) => subs.forEach((f) => guard(f, ...a)) };
  };

  // --- The PC (bridge/src/host.rs): storage, links, files, FPS, notifications, dials, art ----
  const HOST = `127.0.0.1:8768`;
  const host = {
    storage: {}, facts: {}, ws: null, unsaved: {}, watched: new Set(), heard: signal(),
    send(m) { if (this.ws?.readyState !== 1) return false; this.ws.send(JSON.stringify(m)); return true; },
    save() {
      if (Object.keys(this.unsaved).length && this.send({ store: this.unsaved })) this.unsaved = {};
    },
    connect() {
      const ws = this.ws = new WebSocket(`ws://${HOST}/ws?t=${W.key}`);
      ws.onopen = () => { this.save(); this.watched.forEach((p) => this.send({ watch: p })); };
      ws.onmessage = (e) => { const m = JSON.parse(e.data); if (m.facts) this.facts = m.facts; this.heard.emit(m); };
      ws.onclose = () => setTimeout(() => this.connect(), 3000);
    },
  };
  if (W.key) {
    // widgets read their storage while they load, so this has to be there before them
    guard(() => {
      const x = new XMLHttpRequest();
      x.open('GET', `http://${HOST}/state?t=${W.key}`, false);
      x.send();
      const s = JSON.parse(x.responseText);
      Object.assign(host, { storage: s.storage || {}, facts: s.facts || {}, theme: s.theme });
    });
    guard(() => host.connect());
  }

  // --- iCUE, device, tr -----------------------------------------------------------
  window.uniqueId = W.uniqueId;
  window.device = { deviceId: W.uniqueId };
  window.iCUE = { widgetId: W.uniqueId, iCUELanguage: W.language, fpsLimit: 30, isPreview: false, defaultTemperatureUnit: () => '\u00B0C',
    // not in the documentation, but published widgets rely on them
    default24HourFormat: () => '24h', defaultTimeZone: () => Intl.DateTimeFormat().resolvedOptions().timeZone,
    allTimeZones: () => Intl.supportedValuesOf('timeZone').map((z) => ({ key: z, value: z })) };
  const text = (key) => W.translations[W.language]?.translation?.[key] ?? W.translations.en?.translation?.[key] ?? key;
  window.tr = (key) => Promise.resolve(text(key));

  // Beyond iCUE. A widget that wants to run in both asks for window.tableston first (docs/widgets.md).
  window.tableston = { theme: host.theme || {} };

  // --- Storage: a sandboxed frame has none of its own; localStorage is kept on the PC ------
  for (const name of ['localStorage', 'sessionStorage']) {
    const lasting = name === 'localStorage';
    const data = new Map(lasting ? Object.entries(host.storage) : []);
    let timer;
    const changed = (k, v) => {
      if (!lasting) return;
      host.unsaved[k] = v;
      clearTimeout(timer);
      timer = setTimeout(() => host.save(), 200);
    };
    const api = {
      getItem: (k) => data.get(String(k)) ?? null,
      setItem: (k, v) => { data.set(String(k), String(v)); changed(String(k), String(v)); },
      removeItem: (k) => { if (data.delete(String(k))) changed(String(k), null); },
      clear: () => { for (const k of [...data.keys()]) api.removeItem(k); },
      key: (i) => [...data.keys()][i] ?? null, get length() { return data.size; },
    };
    Object.defineProperty(window, name, { value: api, configurable: true });
  }
  addEventListener('pagehide', () => host.save());
  // --- Files of the widget: scripts may ask for them by relative path -----------------
  const urls = new Map();
  const HOME = 'https://widget.invalid/'; // what import.meta.url of our modules starts with
  const bytes = (key) => Uint8Array.from(atob(W.files[key].data), (c) => c.charCodeAt(0));
  const fileOf = (path) => {
    if (path instanceof URL) path = path.href;
    if (typeof path !== 'string') return null;
    if (path.startsWith(HOME)) path = path.slice(HOME.length);
    if (/^([a-z][\w+.-]*:|\/\/|#)/i.test(path)) return null;
    const key = decodeURI(path.split(/[?#]/)[0]).replace(/^(\.\/|\/)+/, '');
    return Object.prototype.hasOwnProperty.call(W.files, key) ? key : null;
  };
  const local = (path) => {
    const key = fileOf(path);
    if (key === null) return null;
    if (!urls.has(key)) urls.set(key, URL.createObjectURL(new Blob([bytes(key)], { type: W.files[key].type })));
    return urls.get(key);
  };
  // Modules that import each other: every file becomes an address of its own, the ones it needs
  // first, and the names in its imports are replaced by their addresses.
  // In a worker they have to carry their code in the address (data:): a frame without an origin
  // may not start module workers from blob: addresses.
  const inPage = new Map(), inWorker = new Map();
  const moduleUrl = (key, modules = inPage) => {
    if (modules.has(key)) return modules.get(key);
    modules.set(key, null); // a circle: that import stays as it is and fails by itself
    const swap = (all, before, quote, name) => {
      if (!/^\.{0,2}\//.test(name)) return all;
      const to = fileOf(new URL(name, HOME + key).href);
      const url = to === null ? null : moduleUrl(to, modules);
      return url ? before + quote + url + quote : all;
    };
    const code = new TextDecoder().decode(bytes(key))
      .replace(/((?:^|[;}\n])\s*(?:import|export)\b[^'"();]*?\bfrom\s*|(?:^|[;}\n])\s*import\s*|\bimport\s*\(\s*)(["'])([^"'\n]+)\2/g, swap)
      .replace(/\bimport\.meta\.url\b/g, () => JSON.stringify(HOME + key));
    modules.set(key, modules === inWorker ? 'data:text/javascript;charset=utf-8,' + encodeURIComponent(code).replace(/'/g, '%27') : URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
    return modules.get(key);
  };
  // widget.rs starts such a module with it
  Object.defineProperty(window, '__tablestonModule', { value: (key) => moduleUrl(key) });
  if (window.Worker) {
    const Real = window.Worker;
    window.Worker = class Worker extends Real {
      constructor(url, options) {
        const key = fileOf(url instanceof URL ? url : String(url));
        super(key === null ? url : options?.type === 'module' ? moduleUrl(key, inWorker) : local(key), options);
      }
    };
  }
  // 127.0.0.1 is the tablet here, the program a widget looks for runs on the PC. So requests to this
  // PC, to devices at home and to files go through the PC, if the user has allowed it (near.rs, host.rs).
  const NEAR = /^(localhost|127(\.\d+){3}|\[::1\]|10(\.\d+){3}|192\.168(\.\d+){2}|172\.(1[6-9]|2\d|3[01])(\.\d+){2}|[\w-]+(\.local)?)$/i;
  const viaPc = (address) => {
    let u;
    try { u = new URL(address instanceof URL ? address.href : String(address)); } catch { return null; }
    if (!W.key || u.host === HOST) return null;
    if (u.protocol === 'file:') return `http://${HOST}/file?t=${W.key}&p=${encodeURIComponent(decodeURIComponent(u.pathname).replace(/^\/(?=[a-z]:)/i, ''))}`;
    if (!/^(http|ws):$/.test(u.protocol) || !NEAR.test(u.hostname)) return null;
    u.hash = '';
    return `${u.protocol}//${HOST}/near?t=${W.key}&u=${encodeURIComponent(u.href)}`;
  };
  const place = (address) => local(address instanceof URL ? address.href : String(address)) ?? viaPc(address);
  for (const name of ['WebSocket', 'EventSource']) {
    const Real = window[name];
    window[name] = { [name]: class extends Real { constructor(url, ...rest) { super(viaPc(url) ?? url, ...rest); } } }[name];
  }
  const realFetch = window.fetch;
  if (W.own && W.plugins.includes('Discordprovider')) {
    const at = (path) => `http://${HOST}/discord?t=${W.key}&p=${encodeURIComponent(path)}`;
    window.tableston.discord = {
      ask: async (path, method = 'GET') => { const r = await realFetch(at(path), { method, cache: 'no-store' }); return { ok: r.ok, status: r.status, body: await r.json().catch(() => ({})) }; },
      picture: (kind, id, hash) => at(`/img?kind=${kind}&id=${encodeURIComponent(id)}&hash=${encodeURIComponent(hash)}`),
    };
  }
  const nearFetch = async (to, input, init) => {
    const from = input instanceof Request ? { method: input.method, headers: input.headers, signal: input.signal, body: /^(GET|HEAD)$/.test(input.method) ? undefined : await input.arrayBuffer() } : {};
    const r = await realFetch(to, { ...from, ...init, credentials: 'omit', mode: 'cors' });
    if (r.status !== 599) return r;
    console.warn(await r.text());
    throw new TypeError('Failed to fetch');
  };
  // iCUE lets widgets read any site, a page may only when the site agrees. When it does not, the PC
  // fetches it, within the permissions of the widget (bridge/src/web.rs).
  const byThePc = async (input, init, failed) => {
    const method = String(init?.method ?? input?.method ?? 'GET').toUpperCase();
    const signal = init?.signal ?? input?.signal;
    let url;
    try { url = new URL(input instanceof Request ? input.url : String(input)); } catch { throw failed; }
    if (!W.key || method !== 'GET' || url.protocol !== 'https:' || signal?.aborted) throw failed;
    url.hash = '';
    const r = await realFetch(`http://${HOST}/fetch?t=${W.key}&u=${encodeURIComponent(url.href)}`, { signal, cache: 'no-store' });
    if (r.status === 599) { console.warn(url.host, await r.text()); throw failed; }
    return r;
  };
  window.fetch = (input, init) => {
    const from = input instanceof Request ? input.url : input;
    const own = local(from), to = own ? null : viaPc(from);
    if (to) return nearFetch(to, input, init);
    return own ? realFetch(own, init) : realFetch(input, init).catch((e) => byThePc(input, init, e));
  };
  const realOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) { return realOpen.call(this, method, place(url) ?? url, ...rest); };
  for (const [type, attr] of [[HTMLImageElement, 'src'], [HTMLMediaElement, 'src'], [HTMLScriptElement, 'src'], [HTMLLinkElement, 'href']]) {
    const d = Object.getOwnPropertyDescriptor(type.prototype, attr);
    Object.defineProperty(type.prototype, attr, { ...d, set(v) { d.set.call(this, place(v) ?? v); } });
  }
  const realSet = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    return realSet.call(this, name, (/^src$/i.test(name) ? place(value) : /^href$/i.test(name) && local(String(value))) || value);
  };

  // --- Sensors ----------------------------------------------------------------------
  // id: [type, kind, name, device, units, reader]
  const pct = (a, b) => (a != null && b ? (100 * a) / b : null);
  const SENSORS = {
    'cpu-load': ['load', 'package', 'CPU Load', (p) => p.cpuName, '%', (p) => p.cpu],
    'cpu-temp': ['temperature', 'package', 'CPU Package', (p) => p.cpuName, '\u00B0C', (p) => p.cpuTemp],
    'cpu-power': ['power', 'package', 'CPU Power', (p) => p.cpuName, 'W', (p) => p.cpuPower],
    'gpu-load': ['load', 'default', 'GPU Load', (p) => p.gpu?.name, '%', (p) => p.gpu?.util],
    'gpu-temp': ['temperature', 'default', 'GPU Temp', (p) => p.gpu?.name, '\u00B0C', (p) => p.gpu?.temp],
    'gpu-power': ['power', 'default', 'GPU Power', (p) => p.gpu?.name, 'W', (p) => p.gpu?.power],
    'gpu-fan': ['fan', 'default', 'GPU Fan', (p) => p.gpu?.name, 'RPM', (p) => p.gpu?.fanRpm],
    'gpu-memory': ['load', 'default', 'GPU Memory', (p) => p.gpu?.name, '%', (p) => pct(p.gpu?.vramUsed, p.gpu?.vramTotal)],
    'ram-load': ['load', 'default', 'Memory Load', () => 'RAM', '%', (p) => pct(p.ramUsedGb, p.ramTotalGb)],
  };
  let pc = W.state?.pc || {};
  const read = (id) => { const v = SENSORS[id]?.[5](pc); return v == null ? null : String(Math.round(v * 10) / 10); };
  const present = () => Object.keys(SENSORS).filter((id) => read(id) != null);
  const pick = (type, kind) => {
    const ids = present();
    return ids.find((i) => SENSORS[i][0] === type && kind && SENSORS[i][1] === kind) ?? ids.find((i) => SENSORS[i][0] === type) ?? ids[0] ?? '';
  };

  function sensorsPlugin() {
    const p = { asyncResponse: signal(), sensorAdded: signal(), sensorRemoved: signal(), sensorDataChanged: signal(), sensorValueChanged: signal(), sensorUnitsChanged: signal() };
    const answers = {
      getSensorValue: (id) => read(id) ?? '', getSensorUnits: (id) => SENSORS[id]?.[4] ?? '', getSensorName: (id) => SENSORS[id]?.[2] ?? '',
      getSensorDeviceName: (id) => SENSORS[id]?.[3](pc) ?? '', getSensorType: (id) => SENSORS[id]?.[0] ?? '', getSensorKind: (id) => SENSORS[id]?.[1] ?? '',
      getAllSensorIds: () => present(), sensorIsConnected: (id) => read(id) != null, getDefaultSensorId: pick,
    };
    for (const [name, fn] of Object.entries(answers)) p[name] = (request, ...args) => later(() => p.asyncResponse.emit(request, fn(...args)));
    p.getDefaultSensorIdBlock = pick;
    phonebox.on('state', (s) => {
      if (!s?.pc) return;
      const before = Object.fromEntries(Object.keys(SENSORS).map((id) => [id, read(id)]));
      pc = s.pc;
      for (const id of Object.keys(SENSORS)) {
        const now = read(id);
        if (now === before[id]) continue;
        if (before[id] == null) p.sensorAdded.emit(id);
        if (now == null) { p.sensorRemoved.emit(id); continue; }
        p.sensorValueChanged.emit(id, now);
        p.sensorDataChanged.emit(id);
      }
    });
    return p;
  }

  // --- Media ------------------------------------------------------------------------
  function mediaPlugin() {
    const p = { songName: '', artist: '', album: '', thumbnail: '', isPlaying: false, asyncResponse: signal() };
    const props = ['songName', 'artist', 'album', 'thumbnail', 'isPlaying'];
    for (const n of props) {
      p[n + 'Changed'] = signal();
      p['get' + n[0].toUpperCase() + n.slice(1)] = (request) => later(() => p.asyncResponse.emit(request, p[n]));
    }
    let art = '', artId = null; // the cover arrives separately, after the title
    host.heard.connect((m) => {
      if (!('art' in m) || m.artId !== artId || m.art === art) return;
      art = p.thumbnail = m.art;
      p.thumbnailChanged.emit(art);
    });
    const take = (s) => {
      const m = s?.media || {};
      const id = m.artId || null;
      if (id !== artId) {
        art = '';
        // not connected yet: ask again with the next state
        artId = id === null || host.send({ art: id }) ? id : null;
      }
      const next = { songName: m.title || '', artist: m.artist || '', album: m.album || '', thumbnail: art, isPlaying: m.playing === true };
      const changed = props.filter((n) => p[n] !== next[n]);
      Object.assign(p, next); // all values first, then the signals
      changed.forEach((n) => p[n + 'Changed'].emit(p[n]));
    };
    take(W.state);
    phonebox.on('state', take);
    p.triggerPlayPause = () => phonebox.run('icue-playpause');
    p.triggerNextTrack = () => phonebox.run('icue-next');
    p.triggerPreviousTrack = () => phonebox.run('icue-prev');
    return p;
  }

  // --- Links, FPS, notifications, files, dials ---------------------------------------------
  const linkPlugin = () => ({ open: (link) => { host.send({ open: new URL(String(link), 'https://invalid/').href }); } });

  function fpsPlugin() {
    const p = { currentFps: 0, fpsAvailable: false, currentProcess: '', asyncResponse: signal(), fpsUpdated: signal(), fpsAvailabilityChanged: signal(), processChanged: signal() };
    for (const n of ['currentFps', 'fpsAvailable', 'currentProcess']) p['get' + n[0].toUpperCase() + n.slice(1)] = (request) => later(() => p.asyncResponse.emit(request, p[n]));
    const take = (f) => {
      const old = { ...p };
      Object.assign(p, { currentFps: f.fps ?? 0, fpsAvailable: f.fps != null, currentProcess: f.process || '' });
      if (p.currentProcess !== old.currentProcess) p.processChanged.emit(p.currentProcess);
      if (p.fpsAvailable !== old.fpsAvailable) p.fpsAvailabilityChanged.emit(p.fpsAvailable);
      if (p.currentFps !== old.currentFps) p.fpsUpdated.emit(p.currentFps);
    };
    take(host.facts);
    host.heard.connect((m) => { if (m.facts) take(m.facts); });
    return p;
  }

  function notificationsPlugin() {
    let count = host.facts.notifications || 0;
    const p = { asyncResponse: signal(), notificationCountChanged: signal() };
    // the documentation shows the call without a request id, the wrapper class passes one
    p.getNotificationCount = (request) => { if (request !== undefined) later(() => p.asyncResponse.emit(request, count)); return count; };
    host.heard.connect((m) => {
      if (m.facts?.notifications === undefined || m.facts.notifications === count) return;
      count = m.facts.notifications;
      p.notificationCountChanged.emit();
    });
    return p;
  }

  function filesPlugin() {
    const p = { fileChanged: signal(), fileContentDiff: signal(), fileAdded: signal(), fileRemoved: signal() };
    p.watchPath = (path) => { host.watched.add(String(path)); host.send({ watch: String(path) }); };
    p.unwatchPath = (path) => { host.watched.delete(String(path)); host.send({ unwatch: String(path) }); };
    p.clearPaths = () => { host.watched.clear(); host.send({ clear: true }); };
    host.heard.connect((m) => {
      if (m.file) {
        const [path, content, added, removed] = m.file;
        p.fileChanged.emit(path, content);
        if (added.length || removed.length) p.fileContentDiff.emit(path, added, removed);
      }
      if (m.added) p.fileAdded.emit(...m.added);
      if (m.removed) p.fileRemoved.emit(m.removed);
    });
    return p;
  }

  function dialPlugin() {
    let on = false;
    const p = { dialTriggered: signal(), initDevice: (id) => { on = on || id === W.uniqueId; } };
    host.heard.connect((m) => { if (m.dial && on) p.dialTriggered.emit(...m.dial); });
    return p;
  }

  // The link between iCUE and the Stream Deck application is not documented, so there is no
  // connection here. The widget gets the documented answer for that and can say so.
  function streamDeckPlugin() {
    const p = { connectionStatus: 'Disconnected', sendKeyPress() {}, updateVirtualDeviceSize() {}, disconnectStreamDeck() {} };
    for (const n of ['connectionStatusChanged', 'virtualDeviceCreated', 'buttonIconUpdated', 'streamdeckAuthenticated', 'streamdeckUnreachable', 'authenticationRequired', 'authenticationRejected']) p[n] = signal();
    p.connectStreamDeck = p.reconnectStreamDeck = (widget) => later(() => p.streamdeckUnreachable.emit(widget));
    return p;
  }

  const MAKE = {
    Sensorsdataprovider: sensorsPlugin, Mediadataprovider: mediaPlugin, Linkprovider: linkPlugin, Fpsdataprovider: fpsPlugin,
    Notificationsprovider: notificationsPlugin, Filesystemprovider: filesPlugin, Deviceactionprovider: dialPlugin, Streamdeck: streamDeckPlugin,
  };
  window.plugins = {};
  const ready = W.plugins.filter((n) => MAKE[n]);
  for (const n of ready) {
    window.plugins[n] = MAKE[n]();
    window[`plugin${n}_initialized`] = false;
    window[`plugin${n}Events`] = {};
  }

  for (const m of W.modules || []) guard(() => { window[m.name] = new Function('tr', m.code)(text); });

  // --- Settings become global variables -----------------------------------------------
  const evaluate = (source) => {
    if (source == null) return undefined;
    try { return new Function('tr', 'return (' + source + ')')(text); } catch (e) { return source; } // plain text without quotes
  };
  // A picture from the settings: [name on the PC, width, height]. It fills the widget; the author's
  // code multiplies the scale with the one that makes the picture just fit.
  const picture = (v) => {
    if (!Array.isArray(v) || !W.key) return undefined;
    const [name, w, h] = v;
    const fit = () => { const a = innerWidth / w, b = innerHeight / h; return [Math.min(a, b), Math.max(a, b)]; };
    return { pathToAsset: `http://${HOST}/media?t=${W.key}&n=${name}`, baseWidth: w, baseHeight: h, angle: 0,
      get scale() { const [a, b] = fit(); return b / a; },
      get positionX() { const [a, b] = fit(); return (innerWidth - w * b) / 2 / a; },
      get positionY() { const [a, b] = fit(); return (innerHeight - h * b) / 2 / a; } };
  };
  for (const p of W.properties) {
    let v = Object.prototype.hasOwnProperty.call(W.settings, p.name) ? W.settings[p.name] : evaluate(p.default);
    if (v === undefined) {
      if (p.type === 'combobox' || p.type === 'search-combobox' || p.type === 'tab-buttons') {
        const first = [].concat(evaluate(p.values) ?? [])[0];
        v = first && typeof first === 'object' ? first.key : first;
      } else if (p.type === 'slider') v = Number(evaluate(p.min) ?? 0);
      else if (p.type === 'switch') v = false;
      else if (p.type === 'textfield' || p.type === 'stream-deck-virtual-device') v = '';
      else if (p.type === 'sensors-combobox') v = pick('temperature', '');
    }
    // the default of this control is one sensor, its value a list with colours
    if (p.type === 'sensors-factory' && !Array.isArray(v)) v = v ? [{ sensorId: v, color: '#f0a060' }] : [];
    if (p.type === 'media-selector') v = picture(v);
    if (v !== undefined) window[p.name] = v; // media-selector without a file stays undefined, as in iCUE
  }

  // --- Life cycle ----------------------------------------------------------------------
  window.iCUE_initialized = false;
  window.icueEvents = {};
  // the widget may have declared these with const or let, which `window` does not show
  const handlers = (name) => guard(() => new Function(`return typeof ${name} === 'object' && ${name} || {}`)()) || {};
  const start = () => later(() => {
    window.iCUE_initialized = true;
    // documented: links are usable from onICUEInitialized on
    if (ready.includes('Linkprovider')) window.pluginLinkprovider_initialized = true;
    const e = handlers('icueEvents');
    if (e.onICUEInitialized) guard(e.onICUEInitialized);
    if (e.onDataUpdated) guard(e.onDataUpdated);
    for (const n of ready) {
      window[`plugin${n}_initialized`] = true;
      const f = handlers(`plugin${n}Events`).onInitialized;
      if (f) guard(f);
    }
  });
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', start); else start();
})(__WIDGET__);
