// Shows a widget made with the builder of Tableston. The design stands in the page (#design), see
// bridge/src/builder.rs. The same file draws the preview in the builder: there the page around it
// sends the designs (PREVIEW) and the figures are made up.
(() => {
  'use strict';
  const PREVIEW = window.PREVIEW === true;
  const T = window.tableston;
  const COLOURS = { back: '#1d120d', card: '#312119', raised: '#46301f', text: '#f8ebdd', soft: '#c9ab93', accent: '#f0a060', ink: '#2a170b', clay: '#b5623a', good: '#a9c08c' };
  const wear = (theme) => { for (const [n, v] of Object.entries({ ...COLOURS, ...theme })) document.documentElement.style.setProperty(`--${n}`, v); };
  wear(T?.theme);

  let russian = String(window.iCUE?.iCUELanguage ?? navigator.language).startsWith('ru');
  const say = (ru, en) => (russian ? ru : en);
  const locale = () => (russian ? 'ru' : 'en');
  const make = (tag, name, text) => { const e = document.createElement(tag); if (name) e.className = name; if (text !== undefined) e.textContent = text; return e; };
  const put = (e, text) => { if (e.textContent !== text) e.textContent = text; };
  const drawing = (d) => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); s.setAttribute('viewBox', '0 0 24 24'); s.setAttribute('aria-hidden', 'true'); const p = document.createElementNS(s.namespaceURI, 'path'); p.setAttribute('d', d); s.append(p); return s; };
  const SIGNS = { play: 'M8 5v14l11-7z', pause: 'M7 5h3.500v14H7zM13.500 5H17v14h-3.500z', next: 'M6 5v14l9-7zM16.500 5H19v14h-2.500z', prev: 'M18 5v14l-9-7zM5 5h2.500v14H5z' };

  // --- Where the figures come from ---------------------------------------------------------
  // Sensors have fixed names in Tableston. In iCUE every PC has its own, there the nearest one is taken.
  const KINDS = {
    'cpu-load': ['load', /cpu|processor|ryzen|core/i], 'cpu-temp': ['temperature', /cpu|processor|ryzen|core/i], 'cpu-power': ['power', /cpu|processor|ryzen|core/i],
    'gpu-load': ['load', /gpu|geforce|radeon|graphics/i], 'gpu-temp': ['temperature', /gpu|geforce|radeon|graphics/i], 'gpu-power': ['power', /gpu|geforce|radeon|graphics/i],
    'gpu-fan': ['fan', /gpu|geforce|radeon|graphics/i], 'gpu-memory': ['load', /(gpu|video).*memory|vram/i], 'ram-load': ['load', /\bram\b|memory/i],
  };
  const TOP = { load: 100, temperature: 100, power: 300, fan: 3000 };
  const sensors = new Map(); // name -> { value, unit, past }
  const watchers = new Set();
  const heard = (name, value, unit) => {
    const s = sensors.get(name) ?? { value: null, unit: '', past: [] };
    const n = value === '' || value == null ? NaN : Number(value);
    s.value = Number.isFinite(n) ? n : null;
    if (unit !== undefined) s.unit = unit;
    sensors.set(name, s);
    watchers.forEach((f) => f());
  };
  // charts move once a second, whether the figure changes or not
  setInterval(() => {
    if (document.hidden) return;
    for (const s of sensors.values()) { s.past.push(s.value ?? 0); if (s.past.length > 60) s.past.shift(); }
    watchers.forEach((f) => f());
  }, 1000);

  const waiting = new Map();
  let asked = 0;
  const ask = (plugin, name, ...args) => new Promise((done) => {
    const id = ++asked;
    waiting.set(id, done);
    plugin[name](id, ...args);
    setTimeout(() => { if (waiting.delete(id)) done(undefined); }, 5000);
  });
  const listen = (plugin) => plugin.asyncResponse.connect((id, value) => { const done = waiting.get(id); if (done) { waiting.delete(id); done(value); } });

  const used = () => [...new Set((design?.parts ?? []).filter((p) => p.type === 'sensor').map((p) => p.sensor))];
  async function sensorsReady() {
    const p = window.plugins.Sensorsdataprovider;
    listen(p);
    const theirs = new Map(); // id of the program -> name here
    p.sensorValueChanged.connect((id, value) => { if (theirs.has(id)) heard(theirs.get(id), value); });
    const names = used();
    if (T) names.forEach((n) => theirs.set(n, n));
    else {
      const all = [].concat((await ask(p, 'getAllSensorIds')) ?? []);
      const about = await Promise.all(all.map(async (id) => ({ id, type: await ask(p, 'getSensorType', id), text: `${await ask(p, 'getSensorName', id)} ${await ask(p, 'getSensorDeviceName', id)}` })));
      for (const n of names) {
        const [type, words] = KINDS[n] ?? [];
        const found = about.find((s) => s.type === type && words.test(s.text));
        if (found) theirs.set(found.id, n);
      }
    }
    for (const [id, n] of theirs) heard(n, await ask(p, 'getSensorValue', id), await ask(p, 'getSensorUnits', id));
  }

  let media = { title: '', artist: '', cover: '', playing: false };
  const mediaWatchers = new Set();
  function mediaReady() {
    const p = window.plugins.Mediadataprovider;
    listen(p);
    const take = async () => {
      const [title, artist, cover, playing] = await Promise.all(['getSongName', 'getArtist', 'getThumbnail', 'getIsPlaying'].map((n) => ask(p, n)));
      media = { title: title || '', artist: artist || '', cover: cover || '', playing: playing === true };
      mediaWatchers.forEach((f) => f());
    };
    for (const n of ['songName', 'artist', 'thumbnail', 'isPlaying']) p[`${n}Changed`]?.connect(take);
    void take();
  }
  const press = (name) => { if (!PREVIEW) window.plugins?.Mediadataprovider?.[name]?.(); };

  let weather = null;
  const weatherWatchers = new Set();
  if (!PREVIEW) window.phonebox?.on('weather', (w) => { weather = w; weatherWatchers.forEach((f) => f()); });

  if (PREVIEW) {
    const start = { 'cpu-load': [34, '%'], 'cpu-temp': [58, '°C'], 'cpu-power': [72, 'W'], 'gpu-load': [61, '%'], 'gpu-temp': [64, '°C'], 'gpu-power': [148, 'W'], 'gpu-fan': [1320, 'RPM'], 'gpu-memory': [42, '%'], 'ram-load': [47, '%'] };
    const wave = (n, i) => Math.round(n * (1 + 0.16 * Math.sin(i / 4 + n) + 0.05 * Math.sin(i * 1.700)));
    for (const [name, [n, unit]] of Object.entries(start)) { heard(name, n, unit); sensors.get(name).past = Array.from({ length: 60 }, (_, i) => wave(n, i)); }
    let i = 60;
    setInterval(() => { i++; for (const [name, [n]] of Object.entries(start)) heard(name, wave(n, i)); }, 1000);
    media = { title: say('Название песни', 'Song title'), artist: say('Исполнитель', 'Artist'), cover: '', playing: true };
    weather = { current: { temperature_2m: 18, weather_code: 2, is_day: 1 }, daily: { temperature_2m_max: [21], temperature_2m_min: [12] } };
  }

  // --- Parts --------------------------------------------------------------------------------
  // Each gets its box and its design and may give back a function that is called when it goes.
  const every = (ms, f) => { f(); const t = setInterval(() => { if (!document.hidden) f(); }, ms); return () => clearInterval(t); };
  const watch = (set, f) => { set.add(f); f(); return () => set.delete(f); };
  const onlyHere = (box) => { box.append(make('small', 'soft', say('Работает только в Tableston', 'Works in Tableston only'))); };

  const PARTS = {
    text(box, p) { box.append(make('p', `words ${p.size ?? 'm'} ${p.align ?? 'left'}`, p.text ?? '')); },

    clock(box, p) {
      const time = box.appendChild(make('time', p.seconds ? 'long' : ''));
      const date = p.date === false ? null : box.appendChild(make('small', 'soft'));
      return every(1000, () => {
        const now = new Date();
        put(time, now.toLocaleTimeString(locale(), { hour: '2-digit', minute: '2-digit', ...(p.seconds && { second: '2-digit' }), hour12: p.h12 === true }));
        if (date) put(date, now.toLocaleDateString(locale(), { weekday: 'long', day: 'numeric', month: 'long' }));
      });
    },

    sensor(box, p) {
      const view = p.view ?? 'number', top = Number(p.max) || TOP[KINDS[p.sensor]?.[0]] || 100;
      box.classList.add(view);
      const name = make('small', 'soft', p.label ?? ''), value = make('output'), unit = make('i');
      const figure = make('b'); figure.append(value, unit);
      let show = () => {};
      if (view === 'ring') {
        const ring = make('div', 'dial');
        ring.append(figure); box.append(ring, name);
        show = (n) => ring.style.setProperty('--at', n);
      } else if (view === 'bar') {
        const line = make('div', 'line'), bar = make('div', 'track');
        line.append(name, figure); box.append(line, bar);
        show = (n) => bar.style.setProperty('--at', n);
      } else if (view === 'chart') {
        const line = make('div', 'line'), svg = drawing('');
        svg.setAttribute('viewBox', '0 0 59 100'); svg.setAttribute('preserveAspectRatio', 'none');
        const area = svg.firstChild, edge = area.cloneNode();
        area.setAttribute('class', 'area'); edge.setAttribute('class', 'edge'); svg.append(edge);
        line.append(name, figure); box.append(line, svg);
        show = (_, s) => {
          const past = s?.past ?? [];
          if (past.length < 2) return;
          const at = past.map((v, i) => `${60 - past.length + i} ${(98 - Math.min(1, v / top) * 94).toFixed(1)}`).join('L');
          edge.setAttribute('d', `M${at}`); area.setAttribute('d', `M${at}L59 100L${60 - past.length} 100Z`);
        };
      } else box.append(figure, name);
      return watch(watchers, () => {
        const s = sensors.get(p.sensor);
        put(value, s?.value == null ? '–' : String(Math.round(s.value)));
        put(unit, s?.value == null ? '' : s.unit);
        show(Math.min(1, Math.max(0, (s?.value ?? 0) / top)), s);
      });
    },

    media(box, p) {
      const cover = p.cover === false ? null : box.appendChild(make('div', 'cover'));
      const words = box.appendChild(make('div', 'song')), title = words.appendChild(make('b')), artist = words.appendChild(make('small', 'soft'));
      let play;
      if (p.keys !== false) {
        const keys = words.appendChild(make('div', 'keys'));
        const key = (sign, label, does) => { const b = keys.appendChild(make('button', sign)); b.type = 'button'; b.setAttribute('aria-label', label); b.append(drawing(SIGNS[sign])); b.onclick = () => press(does); return b; };
        key('prev', say('Назад', 'Previous'), 'triggerPreviousTrack');
        play = key('play', say('Играть или пауза', 'Play or pause'), 'triggerPlayPause');
        key('next', say('Дальше', 'Next'), 'triggerNextTrack');
      }
      return watch(mediaWatchers, () => {
        put(title, media.title || say('Ничего не играет', 'Nothing is playing'));
        put(artist, media.artist);
        if (cover) cover.style.backgroundImage = media.cover ? `url("${String(media.cover).replace(/["\\\n]/g, encodeURIComponent)}")` : '';
        play?.firstChild.firstChild.setAttribute('d', SIGNS[media.playing ? 'pause' : 'play']);
      });
    },

    button(box, p) {
      const b = box.appendChild(make('button', 'wide')); b.type = 'button';
      if (p.icon) b.append(make('span', 'icon', p.icon));
      if (p.label) {
        // the longest word has to fit in one line
        b.append(make('b', '', p.label));
        b.lastChild.style.setProperty('--n', Math.max(...p.label.split(/\s+/).map((w) => w.length)));
      }
      if (!p.icon && !p.label) b.append(make('b', '', say('Кнопка', 'Button')));
      const [kind, to] = [p.does ?? 'key', p.to ?? ''];
      if (PREVIEW) return;
      if (kind !== 'link' && !window.phonebox) { b.disabled = true; onlyHere(box); return; }
      b.onclick = () => {
        if (!to) return;
        if (kind === 'key') window.phonebox.run(to);
        else if (kind === 'page') window.phonebox.goto(to);
        else if (/^https?:\/\//i.test(to)) window.plugins?.Linkprovider?.open(to);
        b.classList.add('done');
        setTimeout(() => b.classList.remove('done'), 400);
      };
    },

    weather(box, p) {
      if (!PREVIEW && !window.phonebox) return onlyHere(box);
      const icon = box.appendChild(make('span', 'icon')), words = box.appendChild(make('div')), now = words.appendChild(make('b')), more = words.appendChild(make('small', 'soft'));
      const sky = (c, day) => c <= 1 ? [day ? '☀️' : '🌙', say('Ясно', 'Clear')] : c === 2 ? ['⛅', say('Облачно', 'Partly cloudy')] : c === 3 ? ['☁️', say('Пасмурно', 'Overcast')] : c <= 48 ? ['🌫️', say('Туман', 'Fog')]
        : c <= 57 ? ['🌦️', say('Морось', 'Drizzle')] : c <= 67 ? ['🌧️', say('Дождь', 'Rain')] : c <= 77 ? ['🌨️', say('Снег', 'Snow')] : c <= 82 ? ['🌧️', say('Ливень', 'Showers')] : c <= 86 ? ['🌨️', say('Снегопад', 'Snow showers')] : ['⛈️', say('Гроза', 'Thunderstorm')];
      return watch(weatherWatchers, () => {
        const c = weather?.current;
        if (!c) { put(now, '–'); put(more, say('Нет данных о погоде', 'No weather data')); return; }
        const [sign, words] = sky(c.weather_code, c.is_day !== 0), d = weather.daily;
        put(icon, sign);
        put(now, `${Math.round(c.temperature_2m)}°`);
        put(more, p.range === false || !d ? words : `${words}, ${Math.round(d.temperature_2m_min[0])}…${Math.round(d.temperature_2m_max[0])}°`);
      });
    },

    image(box, p) {
      if (!p.picture) { box.append(make('small', 'soft', say('Картинка не выбрана', 'No picture chosen'))); return; }
      const i = box.appendChild(make('img', p.fit === 'whole' ? 'whole' : '')); i.alt = ''; i.draggable = false; i.src = p.picture;
    },

    timer(box, p) {
      const whole = Math.max(1, Number(p.minutes) || 5) * 60000, name = `timer-${p.id}`;
      const b = box.appendChild(make('button', 'wide')), time = b.appendChild(make('b')), note = b.appendChild(make('small', 'soft'));
      b.type = 'button';
      // { end } while it runs, { left } while it waits; kept, so that a new page does not stop it
      let s = null;
      try { s = JSON.parse(PREVIEW ? 'null' : localStorage.getItem(name)); } catch { /* starts anew */ }
      if (!s || !(s.end || s.left > 0) || (s.left ?? 0) > whole) s = { left: whole };
      const left = () => (s.end ? s.end - Date.now() : s.left);
      const show = () => {
        const ms = left(), over = ms <= 0, t = Math.ceil(Math.max(0, ms) / 1000);
        put(time, `${Math.floor(t / 60)}:${String(t % 60).padStart(2, '0')}`);
        put(note, over ? say('Время вышло', 'Time is up') : s.end ? (p.label || say('Идёт', 'Running')) : (p.label || say('Нажмите, чтобы начать', 'Tap to start')));
        box.classList.toggle('over', over); box.classList.toggle('runs', !!s.end && !over);
      };
      b.onclick = () => {
        if (PREVIEW) return;
        s = left() <= 0 ? { left: whole } : s.end ? { left: left() } : { end: Date.now() + s.left };
        localStorage.setItem(name, JSON.stringify(s));
        show();
      };
      return every(250, show);
    },
  };

  // --- The page ------------------------------------------------------------------------------
  let design = null, ends = [];
  const stage = document.getElementById('stage');
  /** Held upright there are six columns: the parts follow each other in rows, and each row is filled. */
  function upright(parts) {
    const places = new Map(), rows = [];
    for (const p of [...parts].sort((a, b) => a.y - b.y || a.x - b.x)) {
      const w = p.w > 4 ? 6 : p.w, row = rows.at(-1);
      if (row && row.w + w <= 6) { row.parts.push([p, w]); row.w += w; row.h = Math.max(row.h, p.h); } else rows.push({ parts: [[p, w]], w, h: p.h });
    }
    let y = 1;
    for (const row of rows) {
      let x = 1, left = 6 - row.w;
      row.parts.forEach(([p, w], i) => { const more = Math.ceil(left / (row.parts.length - i)); left -= more; places.set(p, `${y} / ${x} / span ${row.h} / span ${w + more}`); x += w + more; });
      y += row.h;
    }
    return places;
  }
  function draw(d) {
    ends.forEach((f) => f?.());
    design = d;
    stage.className = d.look ?? 'cards';
    stage.replaceChildren();
    const places = upright(d.parts ?? []);
    ends = (d.parts ?? []).map((p) => {
      if (!Object.prototype.hasOwnProperty.call(PARTS, p.type)) return undefined;
      const box = make('section', `part ${p.type}`);
      box.style.setProperty('--level', `${p.y + 1} / ${p.x + 1} / span ${p.h} / span ${p.w}`);
      box.style.setProperty('--upright', places.get(p));
      if (p.colour) box.style.setProperty('--paint', `var(--${p.colour})`);
      const inside = box.appendChild(make('div', 'inside'));
      stage.append(box);
      return PARTS[p.type](inside, p);
    });
  }

  if (PREVIEW) {
    addEventListener('message', (e) => {
      if (e.source !== parent || !e.data?.design) return;
      if (e.data.language) russian = e.data.language === 'ru';
      wear(e.data.theme);
      draw(e.data.design);
    });
    parent.postMessage('ready', '*');
    return;
  }
  const d = JSON.parse(document.getElementById('design').textContent);
  const begin = () => { russian = String(window.iCUE?.iCUELanguage ?? navigator.language).startsWith('ru'); draw(d); };
  window.icueEvents = { onICUEInitialized: begin };
  window.pluginSensorsdataproviderEvents = { onInitialized: () => { void sensorsReady(); } };
  window.pluginMediadataproviderEvents = { onInitialized: mediaReady };
  if (window.pluginSensorsdataprovider_initialized) void sensorsReady();
  if (window.pluginMediadataprovider_initialized) mediaReady();
  begin();
})();
