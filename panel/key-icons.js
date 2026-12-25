// Рисует значки кнопок страницы «Монитор» и загружает их в PhoneBox.
// Нужен браузер, запущенный с --headless=new --remote-debugging-port=9333.
const PANEL = 'http://127.0.0.1:18765';
const ICONS = { 'mon-dictate': 'mic', 'mon-keyboard': 'keyboard', 'mon-cancel': 'x', 'mon-extend': 'monitor', 'mon-clone': 'image',
  'mon-speakers': 'volume-2', 'mon-tablet': 'smartphone', 'mon-paste': 'notebook-pen', 'mon-settings': 'settings' };
const sleep = ms => new Promise(r => setTimeout(r, ms));

(async () => {
  let tab;
  for (let i = 0; i < 20 && !tab; i++) {
    try { tab = (await (await fetch('http://127.0.0.1:9333/json')).json()).find(x => x.type === 'page'); } catch {}
    await sleep(500);
  }
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise(r => ws.onopen = r);
  let id = 0; const wait = {};
  ws.onmessage = e => { const m = JSON.parse(e.data); wait[m.id]?.(m.result); };
  const cmd = (method, params = {}) => new Promise(r => { wait[++id] = r; ws.send(JSON.stringify({ id, method, params })); });
  await cmd('Page.navigate', { url: PANEL + '/panel/' });
  await sleep(5000);
  for (const [key, name] of Object.entries(ICONS)) {
    const { result } = await cmd('Runtime.evaluate', { awaitPromise: true, returnByValue: true, expression: `(async () => {
      const src = [...document.scripts].find(s => s.type === 'module').src;
      const svg = (await import(src)).icon(${JSON.stringify(name)});
      const el = svg.matches?.('svg') ? svg : svg.querySelector('svg');
      el.setAttribute('xmlns', 'http://www.w3.org/2000/svg');
      el.setAttribute('width', 256); el.setAttribute('height', 256);
      el.setAttribute('stroke', '#f8ebdd'); el.setAttribute('stroke-width', 1.6); el.setAttribute('fill', 'none');
      const img = new Image();
      img.src = 'data:image/svg+xml,' + encodeURIComponent(el.outerHTML.replaceAll('currentColor', '#f8ebdd'));
      await img.decode();
      const c = document.createElement('canvas'); c.width = c.height = 256;
      c.getContext('2d').drawImage(img, 0, 0, 256, 256);
      return c.toDataURL('image/png');
    })()` });
    if (!result?.value) { console.log(key, 'не нарисован'); continue; }
    const png = Buffer.from(result.value.split(',')[1], 'base64');
    const version = (await (await fetch(PANEL + '/api/state')).json()).cfgVersion;
    const res = await fetch(`${PANEL}/api/settings/shortcut-icon?id=${key}`, { method: 'POST', headers: { 'Content-Type': 'image/png', 'X-Config-Version': version }, body: png });
    console.log(key, png.length, res.status, res.ok ? '' : await res.text());
  }
  ws.close();
})();