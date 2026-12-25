// Добавляет в PhoneBox страницу «Монитор» с кнопками управления экраном и звуком.
// node add-monitor-page.js <путь к config.json>
const fs = require('fs'), path = require('path');
const file = process.argv[2];
const cfg = JSON.parse(fs.readFileSync(file, 'utf8').replace(/^\uFEFF/, ''));

// Что делает каждая команда: bridge/src/actions.rs, свои – в %LOCALAPPDATA%\Tableston\actions.json
const EXE = process.env.TABLESTON_RUN || path.join(process.env.ProgramFiles, 'Tableston', 'tableston-run.exe');

const keys = [
  ['mon-dictate', 'Диктовка', '🎙️', '#e8935a', EXE, 'dictate'],
  ['mon-cancel', 'Отменить запись', '🔇', '#8f5f4a', EXE, 'dictate-cancel'],
  ['mon-keyboard', 'Клавиатура', '⌨️', '#c08a5a', EXE, 'keyboard'],
  ['mon-extend', 'Расширить', '🖥️', '#d9a35f', EXE, 'extend'],
  ['mon-clone', 'Дублировать', '🖼️', '#a8875f', EXE, 'clone'],
  ['mon-speakers', 'Звук: колонки', '🔊', '#9cb380', EXE, 'speakers'],
  ['mon-tablet', 'Звук: планшет', '📱', '#7fa3a8', EXE, 'tablet-sound'],
  ['mon-paste', 'Вставить снова', '📝', '#a58fb8', EXE, 'paste-last'],
  ['mon-settings', 'Экраны', '⚙️', '#8f7a66', 'ms-settings:display'],
].map(([id, label, icon, color, cmd, args]) => ({ id, label, icon, color, cmd, ...(args && { args }), iconStyle: 'tile', iconSize: 'l', toggle: false, subPageHold: false }));

const ids = keys.map(k => k.id);
cfg.shortcuts = cfg.shortcuts.filter(s => !s.id.startsWith('mon-')).concat(keys);

// Пустой список означает «все кнопки»: закрепляем прежние, чтобы новые не попали на старую страницу
const deck = cfg.pages.find(p => p.id === 'deck')?.widgets.find(w => w.type === 'shortcuts');
if (deck && !deck.options?.ids?.length) deck.options = { ...deck.options, ids: cfg.shortcuts.map(s => s.id).filter(i => !ids.includes(i)) };

if (!cfg.pages.some(p => p.id === 'monitor')) {
  cfg.pages.splice(1, 0, { id: 'monitor', title: 'Монитор', icon: '🖥️', enabled: true,
    widgets: [{ id: 'monitor-keys', type: 'shortcuts', x: 0, y: 0, w: 12, h: 6, options: { columns: 2, ids } }] });
}
const mon = cfg.pages.find(p => p.id === 'monitor').widgets.find(w => w.id === 'monitor-keys');
if (mon) { mon.options.columns = 2; mon.options.ids = ids; }
fs.writeFileSync(file, JSON.stringify(cfg, null, 2));
console.log('ok');