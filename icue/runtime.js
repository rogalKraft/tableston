// The iCUE side of the widget API (docs.elgato.com/icue/widgets), on top of PhoneBox's
// `window.phonebox`. install.js puts this in front of the widget's own scripts and fills in
// __WIDGET__: { uniqueId, language, properties, settings, translations, modules, files, plugins, state }.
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

  // --- iCUE, device, tr -----------------------------------------------------------
  window.uniqueId = W.uniqueId;
  window.device = { deviceId: W.uniqueId };
  window.iCUE = { iCUELanguage: W.language, fpsLimit: 30, isPreview: false, defaultTemperatureUnit: () => '\u00B0C',
    // not in the documentation, but published widgets rely on them
    default24HourFormat: () => '24h', defaultTimeZone: () => Intl.DateTimeFormat().resolvedOptions().timeZone,
    allTimeZones: () => Intl.supportedValuesOf('timeZone').map((z) => ({ key: z, value: z })) };
  const text = (key) => W.translations[W.language]?.translation?.[key] ?? W.translations.en?.translation?.[key] ?? key;
  window.tr = (key) => Promise.resolve(text(key));

  // --- Storage: a sandboxed frame has none, so it lives as long as the panel ---------
  for (const name of ['localStorage', 'sessionStorage']) {
    const data = new Map();
    const api = {
      getItem: (k) => data.get(String(k)) ?? null, setItem: (k, v) => { data.set(String(k), String(v)); },
      removeItem: (k) => { data.delete(String(k)); }, clear: () => data.clear(),
      key: (i) => [...data.keys()][i] ?? null, get length() { return data.size; },
    };
    Object.defineProperty(window, name, { value: api, configurable: true });
  }

  // --- Files of the widget: scripts may ask for them by relative path -----------------
  const urls = new Map();
  const local = (path) => {
    if (typeof path !== 'string' || /^([a-z][\w+.-]*:|\/\/|#)/i.test(path)) return null;
    const key = decodeURI(path.split(/[?#]/)[0]).replace(/^(\.\/|\/)+/, '');
    const f = W.files[key];
    if (!f) return null;
    if (!urls.has(key)) urls.set(key, URL.createObjectURL(new Blob([Uint8Array.from(atob(f.data), (c) => c.charCodeAt(0))], { type: f.type })));
    return urls.get(key);
  };
  const realFetch = window.fetch;
  window.fetch = (input, init) => realFetch(local(typeof input === 'string' ? input : input?.url) ?? input, init);
  const realOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function (method, url, ...rest) { return realOpen.call(this, method, local(String(url)) ?? url, ...rest); };
  for (const [type, attr] of [[HTMLImageElement, 'src'], [HTMLMediaElement, 'src'], [HTMLScriptElement, 'src'], [HTMLLinkElement, 'href']]) {
    const d = Object.getOwnPropertyDescriptor(type.prototype, attr);
    Object.defineProperty(type.prototype, attr, { ...d, set(v) { d.set.call(this, local(String(v)) ?? v); } });
  }
  const realSet = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (name, value) {
    return realSet.call(this, name, (/^(src|href)$/i.test(name) && local(String(value))) || value);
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
    const take = (s) => {
      const m = s?.media || {};
      const next = { songName: m.title || '', artist: m.artist || '', album: m.album || '', thumbnail: '', isPlaying: m.playing === true };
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

  const MAKE = { Sensorsdataprovider: sensorsPlugin, Mediadataprovider: mediaPlugin };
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
  for (const p of W.properties) {
    let v = Object.prototype.hasOwnProperty.call(W.settings, p.name) ? W.settings[p.name] : evaluate(p.default);
    if (v === undefined) {
      if (p.type === 'combobox' || p.type === 'search-combobox' || p.type === 'tab-buttons') {
        const first = [].concat(evaluate(p.values) ?? [])[0];
        v = first && typeof first === 'object' ? first.key : first;
      } else if (p.type === 'slider') v = Number(evaluate(p.min) ?? 0);
      else if (p.type === 'switch') v = false;
      else if (p.type === 'textfield') v = '';
      else if (p.type === 'sensors-combobox') v = pick('temperature', '');
    }
    if (v !== undefined) window[p.name] = v; // media-selector without a file stays undefined, as in iCUE
  }

  // --- Life cycle ----------------------------------------------------------------------
  window.iCUE_initialized = false;
  window.icueEvents = {};
  // the widget may have declared these with const or let, which `window` does not show
  const handlers = (name) => guard(() => new Function(`return typeof ${name} === 'object' && ${name} || {}`)()) || {};
  const start = () => later(() => {
    window.iCUE_initialized = true;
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
