// Puts an iCUE widget (folder or .icuewidget) on a page of its own in PhoneBox.
//   node install.js <widget> [--set name=value ...] [--allow-files] [--config <config.json>] [--out <file.html>]
// --allow-files grants the file and folder permissions of the manifest; ask the user first.
// --out only writes the finished page, for a look in a browser. Prints what the widget needs and
// what of it is available here; nothing of the widget runs during the installation.
const fs = require('fs'), os = require('os'), path = require('path'), { execFileSync } = require('child_process');

const PANEL = 'http://127.0.0.1:18765';
const args = process.argv.slice(2);
const source = args.shift();
const opt = { set: {}, config: path.join(process.env.LOCALAPPDATA, 'Tableston', 'phonebox-config', 'config.json') };
while (args.length) {
  const a = args.shift();
  if (a === '--set') { const [k, ...v] = args.shift().split('='); opt.set[k] = JSON.parse(/^(-?[\d.]+|true|false|".*"|\{.*|\[.*)$/.test(v.join('=')) ? v.join('=') : JSON.stringify(v.join('='))); }
  else if (a === '--config' || a === '--out') opt[a.slice(2)] = args.shift();
  else if (a === '--allow-files') opt.files = true;
  else throw new Error('Неизвестный параметр ' + a);
}

const TYPES = { '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp', '.ico': 'image/x-icon', '.woff': 'font/woff', '.woff2': 'font/woff2', '.ttf': 'font/ttf', '.otf': 'font/otf', '.json': 'application/json', '.css': 'text/css', '.js': 'text/javascript', '.mjs': 'text/javascript', '.webm': 'video/webm', '.mp4': 'video/mp4', '.mp3': 'audio/mpeg', '.ogg': 'audio/ogg', '.wav': 'audio/wav' };
const KNOWN = {
  Sensorsdataprovider: 'датчики', Mediadataprovider: 'музыка', Linkprovider: 'ссылки открываются на ПК',
  Fpsdataprovider: 'FPS (нужен запущенный RivaTuner Statistics Server)', Notificationsprovider: 'число уведомлений',
  Filesystemprovider: 'слежение за файлами', Deviceactionprovider: 'кнопки: tableston-bridge dial <номер>',
};
const PARTLY = { Streamdeck: 'связи с приложением Stream Deck нет, виджет покажет, что оно недоступно' };
const MAX = 12 * 1024 * 1024;
const notes = [];

// --- Reading the package ---------------------------------------------------------------
let dir = path.resolve(source), temp;
if (fs.statSync(dir).isFile()) {
  temp = fs.mkdtempSync(path.join(os.tmpdir(), 'icue-'));
  // Windows' own tar reads ZIP and refuses paths that leave the folder
  execFileSync(path.join(process.env.SystemRoot, 'System32', 'tar.exe'), ['-xf', dir, '-C', temp]);
  dir = temp;
}
const files = {};
let total = 0;
(function walk(d) {
  for (const e of fs.readdirSync(d, { withFileTypes: true })) {
    const p = path.join(d, e.name);
    if (e.isDirectory()) walk(p);
    else if (e.isFile()) { // links are left out
      const b = fs.readFileSync(p);
      if ((total += b.length) > MAX) throw new Error('Виджет больше 12 МБ');
      files[path.relative(dir, p).replace(/\\/g, '/')] = b;
    }
  }
})(dir);
if (temp) fs.rmSync(temp, { recursive: true, force: true });
for (const need of ['manifest.json', 'index.html']) if (!files[need]) throw new Error('Это не виджет iCUE: нет ' + need);

const text = (name) => files[name].toString('utf8').replace(/^\uFEFF/, '');
const manifest = JSON.parse(text('manifest.json'));
if (!/^[a-z0-9.-]{1,100}$/.test(manifest.id)) throw new Error('Неверный id виджета');
const translations = files['translation.json'] ? JSON.parse(text('translation.json')) : {};

// --- One page out of many files -----------------------------------------------------------
const outside = (p) => /^([a-z][\w+.-]*:|\/\/|#)/i.test(p);
const find = (p, from = '') => {
  if (outside(p)) return null;
  const key = path.posix.normalize(path.posix.join(from, decodeURI(p.split(/[?#]/)[0]))).replace(/^(\.\/|\/)+/, '');
  if (!files[key]) notes.push('нет файла ' + key);
  return files[key] ? key : null;
};
const type = (key) => TYPES[path.extname(key).toLowerCase()] || 'application/octet-stream';
const dataUrl = (key) => `data:${type(key)};base64,${files[key].toString('base64')}`;
const css = (key) => text(key).replace(/url\(\s*(['"]?)([^'")]+)\1\s*\)/g, (all, q, p) => {
  const k = find(p, path.posix.dirname(key));
  return k ? `url("${dataUrl(k)}")` : all;
}).replace(/@import\s+(?:url\()?["']?([^"')]+)["']?\)?\s*;/g, (all, p) => { const k = find(p, path.posix.dirname(key)); return k ? css(k) : all; });
const unescape = (s) => s.replace(/&(quot|apos|lt|gt|amp|#(\d+)|#x([\da-f]+));/gi, (all, n, dec, hex) =>
  dec ? String.fromCodePoint(dec) : hex ? String.fromCodePoint(parseInt(hex, 16)) : { quot: '"', apos: "'", lt: '<', gt: '>', amp: '&' }[n.toLowerCase()]);
const attributes = (tag) => Object.fromEntries([...tag.matchAll(/([\w-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g)].map((m) => [m[1].toLowerCase(), unescape(m[2] ?? m[3])]));

let html = text('index.html');
const properties = [...html.matchAll(/<meta\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi)].map((m) => attributes(m[0]))
  .filter((a) => a.name === 'x-icue-property' && /^[A-Za-z_]\w*$/.test(a.content || ''))
  .map((a) => ({ name: a.content, type: a['data-type'], label: a['data-label'], default: a['data-default'], values: a['data-values'], min: a['data-min'] }));

html = html.replace(/<link\b(?:[^>"']|"[^"]*"|'[^']*')*>/gi, (tag) => {
  const a = attributes(tag);
  if (!/stylesheet/i.test(a.rel || '')) return /icon/i.test(a.rel || '') ? '' : tag;
  const k = find(a.href || '');
  return k ? `<style>${css(k).replace(/<\/style/gi, '<\\/style')}</style>` : tag;
});
html = html.replace(/<script\b((?:[^>"']|"[^"]*"|'[^']*')*)>([\s\S]*?)<\/script>/gi, (all, attrs, body) => {
  const a = attributes(attrs);
  if (a.type === 'module') notes.push('использует модули JavaScript: импорт своих файлов пока не поддерживается');
  if (!a.src) return all;
  const k = find(a.src);
  return k ? `<script${a.type === 'module' ? ' type="module"' : ''}>${text(k).replace(/<\/script/gi, '<\\/script')}</script>` : all;
});
// pictures and media written directly in the markup, outside of scripts and styles
html = html.split(/(<script\b[\s\S]*?<\/script>|<style\b[\s\S]*?<\/style>)/i).map((part, i) => (i % 2 ? part
  : part.replace(/\b(src|href|poster)\s*=\s*(["'])([^"']+)\2/gi, (all, n, q, p) => { const k = !outside(p) && find(p); return k ? `${n}=${q}${dataUrl(k)}${q}` : all; }))).join('');

// Modules listed in the manifest are visible to the settings expressions under their file name
// (modules/Timezones.mjs -> Timezones.something()). They become plain functions here.
const modules = [];
for (const file of manifest.modules || []) {
  const key = find(file);
  if (!key) continue;
  let code = text(key);
  if (/^\s*import\b/m.test(code)) { notes.push(`модуль ${key} подключает другие модули: не поддерживается`); continue; }
  const names = {};
  code = code.replace(/^(\s*)export\s+default\s+/gm, (all, s) => { names.default = '__default'; return s + 'const __default = '; })
    .replace(/^(\s*)export\s+((?:async\s+)?function\*?|class|const|let|var)\s+([\w$]+)/gm, (all, s, kind, n) => { names[n] = n; return `${s}${kind} ${n}`; })
    .replace(/^\s*export\s*\{([^}]*)\}\s*;?/gm, (all, list) => {
      for (const part of list.split(',')) { const [a, b] = part.trim().split(/\s+as\s+/); if (a) names[b || a] = a; }
      return '';
    });
  modules.push({ name: path.posix.basename(key).replace(/\.\w+$/, ''), code: `${code}\nreturn { ${Object.entries(names).map(([k, v]) => `${JSON.stringify(k)}: ${v}`).join(', ')} };` });
}

// fonts that are built into iCUE itself: take the nearest one of the tablet
html = html.replace(/url\(\s*["']?qrc:\/fonts\/([\w-]+)\.\w+["']?\s*\)(\s*format\([^)]*\))?/g, (all, n) => (/bold/i.test(n) ? 'local("Open Sans Bold"), local("Roboto Bold"), local("Roboto-Bold")' : 'local("Open Sans"), local("Roboto"), local("Roboto-Regular")'));

// --- Plugins and permissions ------------------------------------------------------------------
const wanted = (manifest.required_plugins || []).map((s) => { const n = String(s).split(':')[0].split('.').pop().toLowerCase(); return n[0].toUpperCase() + n.slice(1); });
const missing = wanted.filter((n) => !KNOWN[n]);

// Files the widget wants to watch; without --allow-files it does not get them
const paths = (manifest.permissions || []).filter((p) => (p.type === 'file' || p.type === 'folder') && typeof p.path === 'string').map(({ type, path }) => ({ type, path }));

/** Entry in widgets.json, which the bridge checks. A widget keeps its key when installed again. */
function grant() {
  const file = path.join(process.env.LOCALAPPDATA, 'Tableston', 'widgets.json');
  const all = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
  const key = Object.keys(all).find((k) => all[k].id === manifest.id) || require('crypto').randomBytes(32).toString('hex');
  all[key] = { id: manifest.id, plugins: wanted.filter((n) => KNOWN[n]), files: opt.files ? paths : [] };
  fs.writeFileSync(file, JSON.stringify(all, null, 2));
  return key;
}

(async () => {
  const state = await (await fetch(PANEL + '/api/state')).json().catch(() => ({}));
  const rest = Object.fromEntries(Object.entries(files).filter(([k]) => !/^(index\.html|manifest\.json)$/.test(k)).map(([k, b]) => [k, { type: type(k), data: b.toString('base64') }]));
  const widget = { uniqueId: 'tableston-' + manifest.id, key: opt.out && !opt.key ? undefined : grant(), language: 'ru', properties, settings: opt.set, translations, modules, files: rest, plugins: wanted, state: { pc: state.pc, media: state.media } };
  const json = JSON.stringify(widget).replace(/</g, '\\u003c').replace(/[\u2028\u2029]/g, (c) => '\\u' + c.charCodeAt(0).toString(16));
  const runtime = fs.readFileSync(path.join(__dirname, 'runtime.js'), 'utf8').replace(/<\/script/gi, '<\\/script').replace('(__WIDGET__)', () => `(${json})`);
  const first = `<script>${runtime}</script>`;
  html = /<head[^>]*>/i.test(html) ? html.replace(/<head[^>]*>/i, (h) => h + first) : first + html;

  const level = missing.length ? 'частично' : 'поддерживается';
  console.log(`${manifest.name} ${manifest.version} (${manifest.author}): ${level}`);
  for (const n of wanted) console.log(`  ${KNOWN[n] ? 'есть' : PARTLY[n] ? 'часть' : 'НЕТ '}  ${n}${KNOWN[n] || PARTLY[n] ? ' – ' + (KNOWN[n] || PARTLY[n]) : ''}`);
  if (paths.length) console.log(opt.files ? '  доступ к файлам разрешён' : '  доступ к файлам НЕ разрешён (--allow-files)');
  for (const p of manifest.permissions || []) console.log('  просит доступ: ' + JSON.stringify(p));
  for (const n of new Set(notes)) console.log('  замечание: ' + n);
  console.log('  настройки: ' + (properties.map((p) => `${p.name} (${p.type})`).join(', ') || 'нет'));

  if (opt.out) { fs.writeFileSync(opt.out, html); return; }
  const cfg = JSON.parse(fs.readFileSync(opt.config, 'utf8').replace(/^\uFEFF/, ''));
  for (const [id, label, icon, key] of [['icue-playpause', 'Пауза', '⏯️', 'playpause'], ['icue-next', 'Дальше', '⏭️', 'next'], ['icue-prev', 'Назад', '⏮️', 'prev']])
    if (!cfg.shortcuts.some((s) => s.id === id)) cfg.shortcuts.push({ id, label, icon, cmd: 'builtin:keys', args: key, toggle: false, subPageHold: false });
  const pageId = 'icue-' + manifest.id.replace(/[^a-z0-9]+/g, '-').slice(0, 40);
  let page = cfg.pages.find((p) => p.id === pageId);
  if (!page) cfg.pages.push(page = { id: pageId, title: manifest.name.slice(0, 30), icon: '🧩', enabled: true, upright: true, widgets: [{ id: 'widget', type: 'html', x: 0, y: 0, w: 12, h: 6, upright: { x: 0, y: 0, w: 6, h: 12 }, options: {} }] });
  page.widgets[0].options = { ...page.widgets[0].options, html, swipe: true };
  fs.writeFileSync(opt.config, JSON.stringify(cfg, null, 2));
  console.log(`Страница «${page.title}» готова, ${Math.round(html.length / 1024)} КБ`);
})();
