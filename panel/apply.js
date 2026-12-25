// Применяет главную страницу и тему к настройкам PhoneBox.
// node apply.js <путь к config.json> <тема>
const fs = require('fs'), path = require('path');

const MONO = '"JetBrains Mono",monospace';
const THEMES = {
  amoled:   { accent: '#2dd4bf', block: { t: '#eef2f7', m: '#8b95a5', l: 'rgba(255,255,255,.1)', a: '#2dd4bf', b: '#a78bfa' } },
  midnight: { accent: '#6ea8fe', block: { t: '#e8eeff', m: '#8d97b8', l: 'rgba(140,170,255,.16)', a: '#6ea8fe', b: '#c792ea' } },
  umber:    { accent: '#e0a458', block: { t: '#ece5dc', m: '#ab9f92', l: 'rgba(255,240,220,.14)', a: '#e0a458', b: '#9cb380' } },
  terminal: { accent: '#2dd4bf', block: { t: '#7dff9b', m: '#3fa85a', l: 'rgba(80,255,130,.18)', a: '#4dff7c', b: '#c6ff4d', f: MONO } },
  paper:    { accent: '#2f6f62', block: { t: '#2a2824', m: '#6b655b', l: 'rgba(40,35,25,.14)', a: '#2f6f62', b: '#8a4f7d', light: true } },
  // Уютные: свой фон, мягкие карточки, приветствие
  hearth:   { base: 'umber', wall: 'hearth.jpg', accent: '#f0a060', block: { t: '#f8ebdd', m: '#c9ab93', l: 'rgba(255,220,185,.18)', a: '#f0a060', b: '#d9c27a', cozy: true } },
  dusk:     { base: 'slate', wall: 'dusk.jpg', accent: '#f2c078', block: { t: '#f3eee6', m: '#b3b4c6', l: 'rgba(225,225,255,.17)', a: '#f2c078', b: '#b7a6e6', cozy: true } },
  linen:    { base: 'paper', wall: 'linen.jpg', accent: '#a4532f', block: { t: '#35291f', m: '#6f5c49', l: 'rgba(80,50,20,.17)', a: '#b5623a', b: '#6f8052', cozy: true, light: true } },
};

const [, , file, name] = process.argv;
const theme = THEMES[name];
if (!file || !theme) { console.error('Темы: ' + Object.keys(THEMES).join(', ')); process.exit(1); }

const cfg = JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));
const original = file + '.original';
if (!fs.existsSync(original)) fs.copyFileSync(file, original);

const html = fs.readFileSync(path.join(__dirname, 'ai-block.html'), 'utf8')
  .replace('{/*THEME*/}', JSON.stringify(theme.block));

cfg.display.theme = theme.base || name;
cfg.display.accent = theme.accent;
if (theme.wall) {
  cfg.display.appearance = { style: 'cards', font: 'rounded', radius: 26, gap: 14, padding: 22 };
  cfg.display.wallpaper = { ...cfg.display.wallpaper, dim: 0, blur: 0 };
} else {
  delete cfg.display.appearance;
}

const page = id => cfg.pages.find(p => p.id === id);
const block = page('home').widgets.find(w => w.id === 'ai-block');
if (block) {
  block.options.html = html; // раскладку из конструктора не трогаем, меняем только тему блока
} else {
  page('home').widgets = [
    { id: 'clock', type: 'clock', x: 0, y: 0, w: 5, h: 3, options: { status: false, weather: true } },
    { id: 'media', type: 'media', x: 0, y: 3, w: 5, h: 3 },
    { id: 'ai-block', type: 'html', x: 5, y: 0, w: 7, h: 6, options: { html, swipe: true } },
  ];
  // Лимиты и сеансы теперь на главной, процессы не нужны
  for (const id of ['ai', 'work', 'procs']) if (page(id)) page(id).enabled = false;
}

// Вертикальная раскладка (сетка 6 × 12) для колонки рядом с монитором
const UPRIGHT = { clock: [0, 0, 6, 2], 'ai-block': [0, 2, 6, 7], media: [0, 9, 6, 3] };
if (!page('home').upright) {
  page('home').upright = true;
  for (const w of page('home').widgets) {
    const u = UPRIGHT[w.id];
    if (u) w.upright = { x: u[0], y: u[1], w: u[2], h: u[3] };
  }
}

const sleep = ms => new Promise(r => setTimeout(r, ms));

(async () => {
  // Агент иногда держит файл открытым, поэтому несколько попыток
  for (let i = 0; ; i++) {
    try { fs.writeFileSync(file, JSON.stringify(cfg, null, 2)); break; }
    catch (e) { if (i >= 10 || !['EBUSY', 'EPERM'].includes(e.code)) throw e; await sleep(300); }
  }
  if (process.env.TABLESTON_RUN) return; // готовим настройки для установщика, агента нет
  const api = `http://127.0.0.1:${cfg.port}/api/`;
  await sleep(4000); // агент перечитывает настройки
  const version = (await (await fetch(api + 'state')).json()).cfgVersion;
  const res = await fetch(api + 'settings/wallpaper', theme.wall
    ? { method: 'POST', headers: { 'Content-Type': 'image/jpeg', 'X-Config-Version': version }, body: fs.readFileSync(path.join(__dirname, theme.wall)) }
    : { method: 'DELETE', headers: { 'X-Config-Version': version } });
  if (!res.ok && !(res.status === 404 && !theme.wall)) throw new Error('Фон: ' + res.status + ' ' + await res.text());
  console.log('Тема: ' + name);
})().catch(e => { console.error(e.message); process.exit(1); });