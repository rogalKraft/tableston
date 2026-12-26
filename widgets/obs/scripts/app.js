'use strict';
const TEXT = {
  ru: {
    noneTitle: 'OBS не отвечает', none: 'Запустите OBS, затем: Сервис → Настройки сервера WebSocket → «Включить сервер WebSocket». В настройках этого виджета должна быть включена связь с программами.',
    passwordTitle: 'Нужен пароль OBS', password: 'OBS: Сервис → Настройки сервера WebSocket → «Показать сведения о подключении». Скопируйте пароль в настройки этого виджета в окне Tableston.',
    looking: 'Ищу OBS …', sound: 'Звук', sources: 'Источники', stream: 'Эфир', record: 'Запись', pause: 'Пауза', resume: 'Дальше', camera: 'Камера', replay: 'Повтор', save: 'Сохранить повтор', studio: 'Студия',
    air: 'В эфир', again: 'Ещё раз', program: 'В эфире', next: 'Следующая', cpu: 'ЦП', fps: 'к/с', lost: 'потеряно', noSound: 'В этой сцене нет звука', noSources: 'В этой сцене пусто', saved: 'Сохранено', failed: 'OBS отказал', reconnecting: 'связь …', notStarted: 'OBS не начал. Посмотрите на ПК, что он пишет', noPause: 'С этими настройками записи OBS не умеет делать паузу',
  },
  en: {
    noneTitle: 'OBS does not answer', none: 'Start OBS, then: Tools → WebSocket Server Settings → Enable WebSocket server. The connection to programs has to be on in the settings of this widget.',
    passwordTitle: 'OBS wants a password', password: 'OBS: Tools → WebSocket Server Settings → Show Connect Info. Copy the password into the settings of this widget in the Tableston window.',
    looking: 'Looking for OBS …', sound: 'Sound', sources: 'Sources', stream: 'Stream', record: 'Record', pause: 'Pause', resume: 'Resume', camera: 'Camera', replay: 'Replay', save: 'Save replay', studio: 'Studio',
    air: 'Go live', again: 'Once more', program: 'Live', next: 'Next', cpu: 'CPU', fps: 'fps', lost: 'dropped', noSound: 'No sound here', noSources: 'This scene is empty', saved: 'Saved', failed: 'OBS refused', reconnecting: 'connecting …', notStarted: 'OBS did not start. Look at the PC, it says why', noPause: 'OBS cannot pause with these recording settings',
  },
};
// The colours of Tableston; in iCUE itself those of its first theme.
const COLOURS = { back: '#1d120d', card: '#312119', raised: '#46301f', text: '#f8ebdd', soft: '#c9ab93', accent: '#f0a060', ink: '#2a170b', clay: '#b5623a', good: '#a9c08c' };
const ICONS = {
  stream: '<circle cx="12" cy="12" r="2"/><path d="M8 16a5.600 5.600 0 0 1 0-8M16 8a5.600 5.600 0 0 1 0 8M5.200 18.800a9.600 9.600 0 0 1 0-13.600M18.800 5.200a9.600 9.600 0 0 1 0 13.600"/>',
  record: '<circle cx="12" cy="12" r="8.500"/><circle cx="12" cy="12" r="3.500" fill="currentColor" stroke="none"/>',
  pause: '<path d="M9 6v12M15 6v12"/>', resume: '<path d="M8 5.500v13l10.500-6.500z"/>',
  camera: '<rect x="3" y="7" width="12" height="10" rx="2.500"/><path d="m15 11 6-3v8l-6-3"/>',
  replay: '<path d="M4 12a8 8 0 1 0 2.600-5.900M4 4v4.500h4.500"/>', save: '<path d="M12 4v10m-4-4 4 4 4-4M5 19h14"/>',
  studio: '<rect x="3" y="6" width="8" height="12" rx="2"/><rect x="13" y="6" width="8" height="12" rx="2"/>',
  on: '<path d="M4 10v4h3l5 4V6L7 10z"/><path d="M16 9a4 4 0 0 1 0 6"/>', off: '<path d="M4 10v4h3l5 4V6L7 10zM16 10l4 4M20 10l-4 4"/>',
  seen: '<path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12z"/><circle cx="12" cy="12" r="2.700"/>', hidden: '<path d="M4 4l16 16M9.500 5.900A9 9 0 0 1 12 5.500c6 0 9.500 6.500 9.500 6.500a17 17 0 0 1-3 3.700M6 7.500A17 17 0 0 0 2.500 12S6 18.500 12 18.500a9 9 0 0 0 4-.900"/>',
};
const $ = (s) => document.querySelector(s);
const el = (tag, cls, ...kids) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...kids.filter((k) => k != null)); return e; };
const icon = (name) => { const s = el('span', 'icon'); s.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`; return s; };

let L = TEXT.en, obs = null, tab = 'sound', visible = true;
const now = { scenes: [], program: '', preview: '', studio: false, inputs: new Map(), items: [], itemsOf: '', stream: {}, record: {}, camera: null, replay: null, stats: {} };
const setting = (value, or) => (value === undefined || value === '' ? or : value);

function away(title, text) {
  $('#app').hidden = true;
  $('#away').hidden = false;
  $('#away h1').textContent = title;
  $('#away p').textContent = text;
}

/** One request; what OBS refuses is shown for a moment, the state comes from its events. */
async function ask(type, data) {
  try { return await obs.call(type, data); } catch (e) { if (obs.ready) note(`${L.failed}: ${e.message}`); return null; }
}
/** The same for questions whose answer may be "there is no such thing". */
const quiet = (type, data) => obs.call(type, data).catch(() => null);

let noteTimer;
function note(text) {
  let n = $('#note');
  if (!n) { n = el('div'); n.id = 'note'; n.setAttribute('role', 'status'); document.body.append(n); }
  n.textContent = text; n.hidden = false;
  clearTimeout(noteTimer); noteTimer = setTimeout(() => { n.hidden = true; }, 3000);
}

// --- What OBS says ---------------------------------------------------------------------------

async function readAll() {
  now.studio = (await quiet('GetStudioModeEnabled'))?.studioModeEnabled ?? false;
  await Promise.all([readScenes(), readInputs(), readOutputs()]);
  $('#away').hidden = true;
  $('#app').hidden = false;
  drawAll();
  watch();
}

async function readScenes() {
  const r = await quiet('GetSceneList');
  if (!r) return;
  now.scenes = r.scenes.map((s) => s.sceneName).reverse(); // OBS counts from the bottom of its list
  now.program = r.currentProgramSceneName;
  now.preview = r.currentPreviewSceneName || r.currentProgramSceneName;
  await readItems();
}

/** The scene whose sources are shown: in studio mode the one being prepared. */
const shown = () => (now.studio ? now.preview : now.program);

async function readItems() {
  const scene = shown(), r = scene ? await quiet('GetSceneItemList', { sceneName: scene }) : null;
  if (scene !== shown()) return;
  now.itemsOf = scene;
  now.items = (r?.sceneItems || []).map((i) => ({ id: i.sceneItemId, name: i.sourceName, on: i.sceneItemEnabled })).reverse();
}

async function readInputs() {
  const r = await quiet('GetInputList');
  if (!r) return;
  const all = await Promise.all(r.inputs.map(async ({ inputName }) => {
    // only what has sound answers
    const [v, m] = await Promise.all([quiet('GetInputVolume', { inputName }), quiet('GetInputMute', { inputName })]);
    return v && m && [inputName, { mul: v.inputVolumeMul, muted: m.inputMuted, level: 0 }];
  }));
  now.inputs = new Map(all.filter(Boolean));
}

async function readOutputs() {
  const [stream, record, camera, replay, stats] = await Promise.all(['GetStreamStatus', 'GetRecordStatus', 'GetVirtualCamStatus', 'GetReplayBufferStatus', 'GetStats'].map((n) => quiet(n)));
  Object.assign(now, { stream: stream || {}, record: record || {}, camera: camera && camera.outputActive, replay: replay && replay.outputActive, stats: stats || {} });
}

const EVENTS = {
  CurrentProgramSceneChanged: async (d) => { now.program = d.sceneName; if (!now.studio) await readItems(); drawScenes(); drawSources(); },
  CurrentPreviewSceneChanged: async (d) => { now.preview = d.sceneName; await readItems(); drawScenes(); drawSources(); },
  StudioModeStateChanged: async (d) => { now.studio = d.studioModeEnabled; await readScenes(); drawAll(); },
  SceneListChanged: async () => { await readScenes(); drawScenes(); drawSources(); },
  SceneNameChanged: async () => { await readScenes(); drawScenes(); },
  CurrentSceneCollectionChanged: () => readAll(),
  InputCreated: async () => { await readInputs(); drawMixer(); },
  InputRemoved: (d) => { now.inputs.delete(d.inputName); drawMixer(); },
  InputNameChanged: async () => { await readInputs(); drawMixer(); },
  InputMuteStateChanged: (d) => { const i = now.inputs.get(d.inputName); if (i) { i.muted = d.inputMuted; showInput(d.inputName); } },
  InputVolumeChanged: (d) => { const i = now.inputs.get(d.inputName); if (i) { i.mul = d.inputVolumeMul; showInput(d.inputName); } },
  InputVolumeMeters: ({ inputs }) => {
    for (const { inputName, inputLevelsMul } of inputs) {
      const i = now.inputs.get(inputName);
      if (i) i.level = Math.max(0, ...inputLevelsMul.map((c) => c[1])); // [average, peak, before the volume]
    }
  },
  SceneItemEnableStateChanged: (d) => { const i = d.sceneName === now.itemsOf && now.items.find((x) => x.id === d.sceneItemId); if (i) { i.on = d.sceneItemEnabled; drawSources(); } },
  SceneItemCreated: async () => { await readItems(); drawSources(); },
  SceneItemRemoved: async () => { await readItems(); drawSources(); },
  SceneItemListReindexed: async () => { await readItems(); drawSources(); },
  StreamStateChanged: async () => { await readOutputs(); drawBar(); },
  RecordStateChanged: async () => { await readOutputs(); drawBar(); },
  VirtualcamStateChanged: (d) => { now.camera = d.outputActive; drawBar(); },
  ReplayBufferStateChanged: (d) => { now.replay = d.outputActive; drawBar(); },
  ReplayBufferSaved: () => note(L.saved),
  ExitStarted: () => {},
};

// --- What is drawn ---------------------------------------------------------------------------

function drawAll() { drawScenes(); drawTabs(); drawMixer(); drawSources(); drawBar(); }

function drawScenes() {
  $('#scenes').replaceChildren(...now.scenes.map((name) => {
    const live = name === now.program, next = now.studio && name === now.preview;
    const b = el('button', `scene${live ? ' live' : ''}${next ? ' next' : ''}`, el('span', null, name));
    if (live || next) b.append(el('small', null, live ? L.program : L.next));
    b.setAttribute('aria-pressed', String(now.studio ? next : live));
    b.onclick = () => ask(now.studio ? 'SetCurrentPreviewScene' : 'SetCurrentProgramScene', { sceneName: name });
    return b;
  }));
  $('#view').classList.toggle('two', now.studio);
  $('#preview').hidden = !now.studio;
  $('#program figcaption').textContent = now.studio ? L.program : '';
  $('#preview figcaption').textContent = L.next;
}

function drawTabs() {
  $('#tabs').replaceChildren(...['sound', 'sources'].map((t) => {
    const b = el('button', t === tab ? 'on' : '', L[t]);
    b.setAttribute('role', 'tab'); b.setAttribute('aria-selected', String(t === tab));
    b.onclick = () => { tab = t; drawTabs(); };
    return b;
  }));
  $('#mixer').hidden = tab !== 'sound';
  $('#sources').hidden = tab !== 'sources';
  watch();
}

// The faders of OBS feel cubic: half way is about -18 dB.
const toSlider = (mul) => Math.round(Math.cbrt(Math.min(1, mul)) * 1000);
const toMul = (at) => (at / 1000) ** 3;
const db = (mul) => (mul < 0.00001 ? '−∞' : (20 * Math.log10(mul)).toFixed(1).replace('-', '−'));
const rows = new Map();

function drawMixer() {
  rows.clear();
  const list = [...now.inputs].map(([name]) => {
    const mute = el('button', 'mute'), slider = el('input'), value = el('output'), meter = el('i'), track = el('div', 'track', meter, slider);
    Object.assign(slider, { type: 'range', min: 0, max: 1000 });
    slider.setAttribute('aria-label', name);
    const row = { name, mute, slider, value, meter, held: false, sent: 0, timer: 0, at: 0 };
    // one value at a time while the finger moves, and always the last one
    const send = () => { row.sent = performance.now(); row.timer = 0; void quiet('SetInputVolume', { inputName: name, inputVolumeMul: toMul(+slider.value) }); };
    slider.oninput = () => { row.held = true; value.textContent = db(toMul(+slider.value)); track.style.setProperty('--at', slider.value / 1000); if (!row.timer) row.timer = setTimeout(send, Math.max(0, 60 - (performance.now() - row.sent))); };
    slider.onchange = () => { row.held = false; };
    mute.onclick = () => ask('ToggleInputMute', { inputName: name });
    row.track = track;
    rows.set(name, row);
    row.box = el('div', 'input', mute, el('div', 'fader', el('div', 'name', el('span', null, name), value), track));
    return row.box;
  });
  $('#mixer').replaceChildren(...(list.length ? list : [el('p', 'empty', L.noSound)]));
  now.inputs.forEach((_, name) => showInput(name));
}

function showInput(name) {
  const row = rows.get(name), i = now.inputs.get(name);
  if (!row || !i) return;
  row.mute.replaceChildren(icon(i.muted ? 'off' : 'on'));
  row.mute.setAttribute('aria-label', name); row.mute.setAttribute('aria-pressed', String(i.muted));
  row.box.classList.toggle('muted', i.muted);
  if (row.held) return;
  row.slider.value = toSlider(i.mul);
  row.track.style.setProperty('--at', row.slider.value / 1000);
  row.value.textContent = db(i.mul);
}

function drawSources() {
  const list = now.items.map((i) => {
    const b = el('button', `source${i.on ? '' : ' off'}`, icon(i.on ? 'seen' : 'hidden'), el('span', null, i.name));
    b.setAttribute('aria-pressed', String(i.on));
    b.onclick = () => ask('SetSceneItemEnabled', { sceneName: now.itemsOf, sceneItemId: i.id, sceneItemEnabled: !i.on });
    return b;
  });
  $('#sources').replaceChildren(...(list.length ? list : [el('p', 'empty', L.noSources)]));
}

let sure = '', sureTimer;
/** Ending a broadcast by a stray touch would be worse than a second tap. */
function twice(name, go) {
  if (!setting(window.askTwice, true) || sure === name) { sure = ''; clearTimeout(sureTimer); go(); drawBar(); return; }
  sure = name;
  clearTimeout(sureTimer); sureTimer = setTimeout(() => { sure = ''; drawBar(); }, 3000);
  drawBar();
}

const buttons = new Map();
/** OBS takes the order and reports a failure only in a window of its own, on the PC. */
async function start(order, what) {
  if (!await ask(order)) return;
  await new Promise((ok) => setTimeout(ok, 2500));
  await readOutputs();
  if (obs.ready && !now[what].outputActive) note(L.notStarted);
  drawBar();
}
async function pause() {
  const was = now.record.outputPaused;
  await ask('ToggleRecordPause');
  await readOutputs();
  // OBS says nothing when its settings rule it out (the recording shares the encoder of the stream)
  if (now.record.outputActive && now.record.outputPaused === was) note(L.noPause);
  drawBar();
}

const clock = (ms) => { const s = Math.floor((ms || 0) / 1000), two = (n) => String(n).padStart(2, '0'); return `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`; };

function drawBar() {
  const { stream, record } = now;
  // the same button stays while its clock runs: one made anew would swallow the touch on it
  const button = (name, label, on, go, cls = '') => {
    if (!buttons.has(name)) buttons.set(name, el('button', '', ICONS[name] ? icon(name) : null, el('span')));
    const b = buttons.get(name), text = sure === name ? L.again : label, look = `big ${cls}${on ? ' on' : ''}${sure === name ? ' sure' : ''}`;
    if (b.className !== look) b.className = look;
    if (b.lastChild.textContent !== text) b.lastChild.textContent = text;
    b.setAttribute('aria-pressed', String(!!on));
    b.onclick = go;
    return b;
  };
  const kids = [
    button('stream', stream.outputActive ? (stream.outputReconnecting ? L.reconnecting : clock(stream.outputDuration)) : L.stream, stream.outputActive, () => twice('stream', () => (stream.outputActive ? ask('StopStream') : start('StartStream', 'stream'))), 'hot'),
    button('record', record.outputActive ? clock(record.outputDuration) : L.record, record.outputActive, () => (record.outputActive ? twice('record', () => ask('StopRecord')) : start('StartRecord', 'record')), 'hot'),
  ];
  if (record.outputActive) kids.push(button(record.outputPaused ? 'resume' : 'pause', record.outputPaused ? L.resume : L.pause, record.outputPaused, pause));
  if (now.replay != null) kids.push(now.replay ? button('save', L.save, false, () => ask('SaveReplayBuffer')) : button('replay', L.replay, false, () => ask('StartReplayBuffer')));
  if (now.camera != null) kids.push(button('camera', L.camera, now.camera, () => ask('ToggleVirtualCam')));
  kids.push(button('studio', L.studio, now.studio, () => ask('SetStudioModeEnabled', { studioModeEnabled: !now.studio })));
  if (now.studio) kids.push(button('air', L.air, false, () => ask('TriggerStudioModeTransition'), 'air'));
  const box = $('#buttons');
  if (box.children.length !== kids.length || kids.some((k, i) => box.children[i] !== k)) box.replaceChildren(...kids);
  const s = now.stats, part = (v, label, bad) => { const p = el('span', bad ? 'bad' : '', el('b', null, v), ` ${label}`); return p; };
  $('#stats').replaceChildren(...(s.activeFps == null ? [] : [
    part(`${s.cpuUsage.toFixed(0)}%`, L.cpu, s.cpuUsage > 80), part(s.activeFps.toFixed(0), L.fps),
    part(String((s.outputSkippedFrames || 0) + (s.renderSkippedFrames || 0)), L.lost, stream.outputActive && stream.outputSkippedFrames > stream.outputTotalFrames / 50),
  ]));
}

// --- Only while somebody looks -----------------------------------------------------------------

const looking = () => visible && !document.hidden && obs?.ready && !$('#app').hidden;
function watch() { obs?.meters(!!looking() && tab === 'sound'); }

let picturing = false;
async function pictures() {
  if (picturing) return;
  picturing = true;
  while (looking() && setting(window.showPicture, true)) {
    const began = performance.now();
    const views = [[now.program, '#program']];
    if (now.studio) views.push([now.preview, '#preview']);
    let any = false;
    await Promise.all(views.map(async ([sourceName, where]) => {
      const img = $(`${where} img`), box = $(where).getBoundingClientRect();
      if (!sourceName || box.width < 40) return;
      const imageWidth = Math.min(1280, Math.max(160, Math.round(box.width * Math.min(devicePixelRatio, 1.5) / 80) * 80));
      const r = await quiet('GetSourceScreenshot', { sourceName, imageFormat: 'jpg', imageWidth, imageCompressionQuality: 60 });
      if (r) { any = true; img.src = r.imageData; img.classList.add('there'); }
    }));
    const rest = 1000 / Math.max(1, Number(setting(window.pictureRate, 4))) - (performance.now() - began);
    await new Promise((r) => setTimeout(r, any ? Math.max(15, rest) : 1000));
  }
  picturing = false;
}

function begin() {
  L = TEXT[String(window.iCUE?.iCUELanguage || navigator.language).slice(0, 2)] || TEXT.en;
  document.documentElement.lang = L === TEXT.ru ? 'ru' : 'en';
  for (const [k, v] of Object.entries({ ...COLOURS, ...window.tableston?.theme })) if (typeof v === 'string') document.documentElement.style.setProperty(`--${k}`, v);
  document.body.classList.toggle('blind', !setting(window.showPicture, true));
  away(L.looking, '');
  obs = new Obs(parseInt(setting(window.obsPort, '4455'), 10) || 4455, String(setting(window.obsPassword, '')).trim(), (what, data) => {
    if (what === 'ready') return void readAll();
    if (what === 'closed') return away(L.noneTitle, L.none);
    if (what === 'password') return away(L.passwordTitle, L.password);
    if (!$('#app').hidden) EVENTS[what]?.(data);
  });
  setInterval(async () => { if (!looking()) return; await readOutputs(); drawBar(); void pictures(); }, 1000);
  const step = () => {
    if (looking() && tab === 'sound') rows.forEach((row, name) => {
      const i = now.inputs.get(name), level = i.level > 0.001 ? Math.max(0, 1 + (20 * Math.log10(i.level)) / 60) : 0;
      row.at = Math.max(Math.min(1, level), row.at - 0.02); // up at once, down slowly
      row.meter.style.transform = `scaleX(${row.at.toFixed(3)})`;
    });
    requestAnimationFrame(step);
  };
  requestAnimationFrame(step);
  document.addEventListener('visibilitychange', watch);
  new IntersectionObserver((e) => { visible = e[e.length - 1].isIntersecting; watch(); void pictures(); }).observe(document.body);
}

window.icueEvents = { onICUEInitialized: begin };
if (window.iCUE_initialized) begin();
