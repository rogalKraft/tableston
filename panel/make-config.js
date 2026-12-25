// Настройки панели для первого запуска, их кладёт в себя установщик.
// node make-config.js <папка>
// base-config.json – то, что PhoneBox 0.13.0 создаёт сам при первом запуске, без ключей.
const fs = require('fs'), path = require('path'), { execFileSync } = require('child_process');
const out = process.argv[2];
const cfg = JSON.parse(fs.readFileSync(path.join(__dirname, 'base-config.json'), 'utf8'));

cfg.port = 18765;
cfg.deviceSerial = 'none'; // планшет подключает мост, а не PhoneBox
// планшет открывает панель через мост по HTTPS; ключи PhoneBox создаёт сам
cfg.lan = { ...cfg.lan, enabled: true, port: 8766, browserPanel: true };
cfg.updates = { ...cfg.updates, auto: false };

fs.mkdirSync(out, { recursive: true });
const file = path.join(out, 'config.json');
fs.writeFileSync(file, JSON.stringify(cfg, null, 2));
const env = { ...process.env, TABLESTON_RUN: '%TABLESTON-RUN%' }; // путь подставит Tableston
for (const args of [['apply.js', file, 'hearth'], ['add-monitor-page.js', file]])
  execFileSync(process.execPath, [path.join(__dirname, args[0]), ...args.slice(1)], { env, stdio: 'inherit' });
fs.rmSync(file + '.original', { force: true });
fs.copyFileSync(path.join(__dirname, 'hearth.jpg'), path.join(out, 'wallpaper.jpg'));
fs.cpSync(path.join(__dirname, 'icons'), path.join(out, 'icons'), { recursive: true });