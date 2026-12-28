// The connection to Discord belongs to the panel of Tableston; window.tableston.discord leads to it.
'use strict';
const TEXT = {
  ru: {
    offTitle: 'Discord не подключён', off: 'На ПК: окно Tableston → «Виджеты» → Discord → «Настроить». Там всё по шагам.',
    waitTitle: 'Discord не отвечает', wait: 'Запустите Discord на ПК и, если он спросит, разрешите подключение. Подробнее: окно Tableston → «Виджеты» → Discord → «Настроить».', onlyTitle: 'Только в Tableston', only: 'Этому виджету нужна связь Tableston с Discord.', looking: 'Подключаюсь …',
    noCall: 'Вы не в голосовом канале', join: 'Выберите канал, чтобы войти', call: 'Звонок', voice: 'Каналы', chat: 'Чат', sounds: 'Звуки', share: 'Экран',
    mic: 'Микрофон', micOff: 'Микрофон выключен', sound: 'Звук', soundOff: 'Звук выключен', leave: 'Выйти', noControl: 'Управление выключено: окно Tableston → «Виджеты» → Discord → «Настроить».',
    noKey: 'Включён режим рации, но клавиша не назначена: вас не слышно', chatOff: 'Чат выключен. Включить: окно Tableston → «Виджеты» → Discord → «Настроить».', noChannels: 'Каналов нет', noMessages: 'Сообщений пока нет', pick: 'Выбрать канал', myVoice: 'Чат моего канала', open: 'Открыть на ПК', back: 'Назад',
    noSounds: 'Звуков нет', joinFirst: 'Войдите в голосовой канал', refused: 'Discord отказал', other: 'Другой сервер', file: 'вложение', shareOff: 'Показ экрана выключен. Включить: окно Tableston → «Виджеты» → Discord → «Настроить».', stop: 'Остановить показ', pickPc: 'Выбрать на ПК', sharing: 'Вы показываете', loading: 'Минуту …', now: 'Вы здесь',
  },
  en: {
    offTitle: 'Discord is not set up', off: 'On the PC: Tableston window → Widgets → Discord → Settings. Every step is there.',
    waitTitle: 'Discord does not answer', wait: 'Start Discord on the PC and allow the connection if it asks. More: Tableston window → Widgets → Discord → Settings.', onlyTitle: 'Only in Tableston', only: 'This widget needs the connection of Tableston to Discord.', looking: 'Connecting …',
    noCall: 'You are not in a voice channel', join: 'Choose a channel to join', call: 'Call', voice: 'Channels', chat: 'Chat', sounds: 'Sounds', share: 'Screen',
    mic: 'Microphone', micOff: 'Microphone is off', sound: 'Sound', soundOff: 'Sound is off', leave: 'Leave', noControl: 'Control is off: Tableston window → Widgets → Discord → Settings.',
    noKey: 'Push to talk is on without a key: nobody hears you', chatOff: 'Chat is off. Turn it on: Tableston window → Widgets → Discord → Settings.', noChannels: 'No channels', noMessages: 'No messages yet', pick: 'Choose a channel', myVoice: 'Chat of my channel', open: 'Open on the PC', back: 'Back',
    noSounds: 'No sounds', joinFirst: 'Join a voice channel first', refused: 'Discord refused', other: 'Other server', file: 'attachment', shareOff: 'Screen sharing is off. Turn it on: Tableston window → Widgets → Discord → Settings.', stop: 'Stop sharing', pickPc: 'Choose on the PC', sharing: 'You are sharing', loading: 'One moment …', now: 'You are here',
  },
};
const COLOURS = { back: '#1d120d', card: '#312119', raised: '#46301f', text: '#f8ebdd', soft: '#c9ab93', accent: '#f0a060', ink: '#2a170b', clay: '#b5623a', good: '#a9c08c' };
const ICONS = {
  mic: '<rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5.500 11a6.500 6.500 0 0 0 13 0M12 17.500V21"/>', micOff: '<path d="M9 9.500V11a3 3 0 0 0 4.500 2.600M15 11V6a3 3 0 0 0-5.700-1.300M5.500 11a6.500 6.500 0 0 0 10 5.500M18.500 11a6.400 6.400 0 0 1-.600 2.700M12 17.500V21M4 4l16 16"/>',
  ear: '<path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="13" width="4.500" height="7" rx="2"/><rect x="16.500" y="13" width="4.500" height="7" rx="2"/>', earOff: '<path d="M4 14v-2a8 8 0 0 1 2.300-5.600M9 4.600A8 8 0 0 1 20 12v2"/><rect x="3" y="13" width="4.500" height="7" rx="2"/><path d="M16.500 16.500V18a2 2 0 0 0 3 1.700M4 4l16 16"/>',
  leave: '<path d="M3 14.500c0-6 18-6 18 0v1.200a1.300 1.300 0 0 1-1.600 1.200l-3-.700a1.300 1.300 0 0 1-1-1.200v-1.600a13 13 0 0 0-6.800 0V15a1.300 1.300 0 0 1-1 1.200l-3 .700A1.300 1.300 0 0 1 3 15.700z"/>',
  hash: '<path d="M9.500 4 7.500 20M16.500 4l-2 16M4 9h16.500M3.500 15H20"/>', voice: '<path d="M4 10v4h3l5 4V6L7 10z"/><path d="M16 9a4 4 0 0 1 0 6M18.500 6.500a8 8 0 0 1 0 11"/>', open: '<path d="M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4"/>', back: '<path d="m14 6-6 6 6 6"/>', screen: '<rect x="3" y="5" width="18" height="12" rx="2.500"/><path d="M8.500 20.500h7"/>',
};
const $ = (s) => document.querySelector(s);
const el = (tag, cls, ...kids) => { const e = document.createElement(tag); if (cls) e.className = cls; e.append(...kids.filter((k) => k != null)); return e; };
const icon = (name) => { const s = el('span', 'icon'); s.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`; return s; };

let L = TEXT.en, link = null, data = null, tab = 'voice', visible = true, busy = '';
let chat = null, choosing = false, guild = '', sounds = null, share = null;
/** server -> open?, only what the user has touched; the page may be loaded anew at any time */
const unfolded = new Map((() => { try { return JSON.parse(localStorage.getItem('open')) || []; } catch { return []; } })());
function unfold(id, on) { unfolded.set(id, on); try { localStorage.setItem('open', JSON.stringify([...unfolded])); } catch { /* only until the next load */ } }

function away(title, text) { $('#app').hidden = true; $('#away').hidden = false; $('#away h1').textContent = title; $('#away p').textContent = text; }
let noteTimer;
function note(text) {
  let n = $('#note');
  if (!n) { n = el('div'); n.id = 'note'; n.setAttribute('role', 'status'); document.body.append(n); }
  n.textContent = text; n.hidden = false;
  clearTimeout(noteTimer); noteTimer = setTimeout(() => { n.hidden = true; }, 3500);
}

/** A round picture; the first letter until it is there, or instead of it. */
const pictures = new Map();
function face(kind, id, hash, name, cls = '') {
  const box = el('span', `face ${cls}`, (name || '?').trim().charAt(0).toUpperCase());
  if (!id || !hash) return box;
  const key = `${kind}/${id}/${hash}`;
  if (!pictures.has(key)) { const i = new Image(); i.src = link.picture(kind, id, hash); pictures.set(key, i); i.onerror = () => pictures.delete(key); }
  const known = pictures.get(key), show = () => { const i = new Image(); i.alt = ''; i.src = known.src; box.replaceChildren(i); };
  if (known.complete && known.naturalWidth) show(); else known.addEventListener('load', show, { once: true });
  return box;
}

async function order(path, name) {
  if (busy) return; // a double tap must not switch twice
  busy = name || path; draw();
  try {
    const r = await link.ask(path, 'POST');
    if (!r.ok) note(r.body.error || L.refused);
  } catch { note(L.refused); }
  await new Promise((ok) => setTimeout(ok, 400));
  await read(); busy = ''; draw();
}

// --- What the panel knows ------------------------------------------------------------------------

async function read() {
  try { const r = await link.ask(''); if (r.ok) data = r.body; else if (r.status >= 500) data = null; } catch { data = null; }
}
async function readSide() {
  const wanted = tab, forGuild = guild, was = choosing;
  try {
    if (tab === 'chat' && data?.chat) {
      const r = await link.ask('/chat' + (was ? `?picker=true${forGuild ? `&guild=${encodeURIComponent(forGuild)}` : ''}` : ''));
      if (r.ok && tab === wanted && guild === forGuild && choosing === was) chat = { ...r.body, forGuild };
    } else if (tab === 'sounds') {
      const r = await link.ask('/sounds');
      if (tab === wanted) sounds = r.ok ? (Array.isArray(r.body) ? r.body : Object.values(r.body).find(Array.isArray) || []) : [];
    } else if (tab === 'share' && data?.share) {
      const r = await link.ask('/share?apps=true');
      if (r.ok && tab === wanted) share = r.body;
    }
  } catch { /* the next time */ }
}

let watched = '', watchedAt = 0;
/** The panel looks who is in the channels only of servers somebody has open. */
function watch(ids) {
  const key = ids.filter(Boolean).sort().join(',');
  if (!key || (key === watched && Date.now() - watchedAt < 10000)) return;
  watched = key; watchedAt = Date.now();
  void link.ask(`/watch?guilds=${key}`, 'POST').catch(() => {});
}

// --- What is drawn -------------------------------------------------------------------------------

let drawn = {};
/** Redraws a part only when what it shows has changed: pictures would flicker, touches get lost. */
function part(name, value, make) {
  const key = JSON.stringify(value);
  if (drawn[name] === key) return;
  drawn[name] = key;
  make();
}

function draw() {
  if (!data) return away(L.looking, '');
  if (!data.enabled) return away(L.offTitle, L.off);
  const s = data.snapshot || {};
  if (!s.connected) return away(L.waitTitle, L.wait); // the reason is on the PC, in our own words
  $('#away').hidden = true; $('#app').hidden = false;
  const members = s.channelId ? s.members || [] : [];
  part('head', [s.channelName, s.channelKind, s.channelId], () => {
    $('#call h1').textContent = s.channelName || (s.channelId ? L.call : L.noCall);
    $('#call small').textContent = s.channelId ? (s.channelKind || '') : L.join;
  });
  part('people', members.map(({ speaking, ...m }) => m), () => {
    $('#people').replaceChildren(...members.map((m) => {
      const p = el('div', `person${m.muted ? ' muted' : ''}${m.deafened ? ' deaf' : ''}`, el('div', 'ring', face('user', m.id, m.avatar, m.name, 'large'), m.deafened || m.muted ? icon(m.deafened ? 'earOff' : 'micOff') : null), el('span', 'who', m.name));
      p.dataset.id = m.id;
      return p;
    }));
    $('#people').dataset.count = members.length > 12 ? 'many' : members.length > 4 ? 'some' : 'few';
  });
  for (const m of members) $(`.person[data-id="${CSS.escape(String(m.id))}"]`)?.classList.toggle('speaking', !!m.speaking);
  const warn = s.inputMode === 'PUSH_TO_TALK' && !s.pttKey ? L.noKey : !data.control ? L.noControl : '';
  $('#warn').hidden = !warn; $('#warn').textContent = warn;
  part('buttons', [s.muted, s.deafened, !!s.channelId, data.control, busy], () => {
    const button = (name, picture, label, on, cls = '') => {
      const b = el('button', `round ${cls}${on ? ' on' : ''}${busy === `/${name}` ? ' busy' : ''}`, icon(picture), el('span', null, label));
      b.disabled = !data.control || !!busy; b.setAttribute('aria-pressed', String(!!on));
      b.onclick = () => order(`/${name}`);
      return b;
    };
    $('#buttons').replaceChildren(...[button('mute', s.muted ? 'micOff' : 'mic', s.muted ? L.micOff : L.mic, s.muted), button('deafen', s.deafened ? 'earOff' : 'ear', s.deafened ? L.soundOff : L.sound, s.deafened), s.channelId ? button('leave', 'leave', L.leave, false, 'end') : null].filter(Boolean));
  });
  part('tabs', [tab, !!data.chatUnread, !!data.share], () => {
    $('#tabs').replaceChildren(...['voice', 'chat', 'sounds', ...(data.share ? ['share'] : [])].map((n) => {
      const b = el('button', n === tab ? 'on' : '', L[n], n === 'chat' && data.chatUnread && tab !== 'chat' ? el('i', 'dot') : null);
      b.setAttribute('role', 'tab'); b.setAttribute('aria-selected', String(n === tab));
      b.onclick = () => { tab = n; choosing = false; guild = ''; chat = sounds = share = null; drawn.side = ''; draw(); void readSide().then(draw); };
      return b;
    }));
  });
  ({ voice: drawChannels, chat: drawChat, sounds: drawSounds, share: drawShare })[tab](s);
}

function side(value, make, stick = false) {
  part('side', [tab, value], () => {
    const box = $('#list'), end = box.scrollHeight - box.scrollTop - box.clientHeight < 40, top = box.scrollTop;
    box.replaceChildren(...make());
    box.scrollTop = stick && end ? box.scrollHeight : top;
  });
}
const empty = (text) => [el('p', 'empty', text)];

function drawChannels(s) {
  const servers = new Map();
  for (const c of s.channels || []) { const id = c.guildId || c.guild || ''; if (!servers.has(id)) servers.set(id, []); servers.get(id).push(c); }
  const open = (id, list) => unfolded.get(id) ?? (servers.size === 1 || list.some((c) => c.id === s.channelId));
  watch([...servers].filter(([id, l]) => open(id, l)).map(([id]) => id));
  // who speaks changes all the time and is only a class
  const still = (s.channels || []).map((c) => (c.people?.length ? { ...c, people: c.people.map(({ speaking, ...m }) => m) } : c));
  side([still, s.channelId, [...unfolded], busy, data.control, data.joinControl], () => (servers.size ? [...servers].map(([id, list]) => {
    const g = list[0], on = open(id, list), people = list.reduce((n, c) => n + (c.people?.length || c.count || 0), 0);
    const head = el('button', 'server', face('guild', g.guildId, g.guildIcon, g.guild), el('b', null, g.guild || L.other), people ? el('small', null, String(people)) : null, icon('back'));
    head.setAttribute('aria-expanded', String(on));
    head.onclick = () => { unfold(id, !on); draw(); };
    const box = el('div', `block${on ? ' open' : ''}`, head);
    if (on) box.append(...list.map((c) => {
      const here = c.id === s.channelId, n = c.people?.length || c.count || 0;
      const b = el('button', `channel${here ? ' here' : ''}${busy === `join${c.id}` ? ' busy' : ''}`, icon('voice'), el('span', null, c.name), here ? el('small', null, L.now) : n ? el('small', null, String(n)) : null);
      b.disabled = here || !(data.joinControl ?? data.control) || !!busy;
      b.onclick = () => order(`/join?channel=${encodeURIComponent(c.id)}`, `join${c.id}`);
      return c.people?.length ? [b, inside(c.people)] : [b];
    }).flat());
    return box;
  }) : empty(L.noChannels)));
  for (const c of s.channels || []) for (const m of c.people || []) for (const e of document.querySelectorAll(`.guest[data-id="${CSS.escape(String(m.id))}"]`)) e.classList.toggle('speaking', !!m.speaking);
}

/** Who sits in a channel. */
const inside = (people) => {
  const box = el('ul', 'inside', ...people.map((m) => {
    const p = el('li', `guest${m.deafened ? ' deaf' : m.muted ? ' muted' : ''}`, face('user', m.id, m.avatar, m.name, 'little'), el('span', 'who', m.name), m.deafened || m.muted ? icon(m.deafened ? 'earOff' : 'micOff') : null);
    p.dataset.id = m.id;
    return p;
  }));
  return box;
};

const time = (ms) => { const d = new Date(ms), day = d.toDateString() === new Date().toDateString() ? '' : d.toLocaleDateString(document.documentElement.lang, { day: 'numeric', month: 'short' }) + ' '; return ms ? day + d.toLocaleTimeString(document.documentElement.lang, { hour: '2-digit', minute: '2-digit' }) : ''; };

function drawChat() {
  if (!data.chat) return side('off', () => empty(L.chatOff));
  const c = chat;
  if (!c) return side('wait', () => empty(L.loading));
  if (!c.enabled || !c.ready) return side(c, () => empty(c.enabled ? L.wait : L.chatOff));
  const again = () => { chat = null; draw(); void readSide().then(draw); };
  if (choosing) {
    return side([c.servers, c.channels, c.forGuild, guild], () => {
      const row = (kids, go, unread) => { const b = el('button', 'channel', ...kids, unread ? el('i', 'dot') : null); b.onclick = go; return b; };
      const pick = (id) => async () => { choosing = false; guild = ''; await link.ask(`/chat/choose?channel=${encodeURIComponent(id)}`, 'POST').catch(() => {}); again(); };
      if (!guild) return [row([icon('voice'), el('span', null, L.myVoice)], pick('voice')), ...(c.servers || []).map((g) => row([face('guild', g.id, g.icon, g.name), el('span', null, g.name)], () => { guild = g.id; again(); }, g.unread))];
      return [row([icon('back'), el('span', null, L.back)], () => { guild = ''; again(); }), ...(c.forGuild === guild ? c.channels || [] : []).map((ch) => row([icon('hash'), el('span', null, ch.name)], pick(ch.id), ch.unread))];
    });
  }
  side([c.channel, c.messages], () => {
    const head = el('button', 'server', icon(c.voice ? 'voice' : 'hash'), el('b', null, c.channel?.name || L.pick), c.channel?.guild ? el('small', null, c.channel.guild) : null);
    head.onclick = () => { choosing = true; again(); };
    const bar = el('div', 'chathead', head);
    if (c.channel && data.control) { const b = el('button', 'small', icon('open')); b.setAttribute('aria-label', L.open); b.onclick = () => link.ask('/chat/open', 'POST').then((r) => r.ok || note(L.refused)); bar.append(b); }
    const all = c.messages || [];
    return [bar, ...(all.length ? all.map((m, i) => {
      const same = i && all[i - 1].authorId === m.authorId && m.ts - all[i - 1].ts < 300000;
      const who = el('b', null, m.author, el('small', null, time(m.ts)));
      if (/^#[0-9a-f]{6}$/i.test(m.color || '')) who.style.color = `color-mix(in srgb, ${m.color} 70%, var(--text))`;
      const more = [m.attachments ? `${L.file}: ${m.attachments}` : '', m.text ? '' : m.embed || ''].filter(Boolean).join(' · ');
      return el('div', `message${same ? ' same' : ''}`, same ? el('span', 'face none') : face('user', m.authorId, m.avatar, m.author), el('div', null, same ? null : who, m.text ? el('p', null, m.text) : null, more ? el('small', null, more) : null));
    }) : empty(c.channel ? L.noMessages : L.pick))];
  }, true);
}

function drawSounds(s) {
  if (!s.channelId) return side('out', () => empty(L.joinFirst));
  if (!sounds) return side('wait', () => empty(L.loading));
  side([sounds, busy, data.control], () => (sounds.length ? [el('div', 'sounds', ...sounds.map((x) => {
    const b = el('button', busy === `sound${x.id}` ? 'busy' : '', x.emoji ? el('span', 'emoji', x.emoji) : icon('voice'), el('span', null, x.name));
    b.disabled = !data.control || !!busy;
    b.onclick = () => order(`/sound?id=${encodeURIComponent(x.id)}${x.guildId ? `&guild=${encodeURIComponent(x.guildId)}` : ''}`, `sound${x.id}`);
    return b;
  }))] : empty(L.noSounds)));
}

function drawShare(s) {
  if (!share) return side('wait', () => empty(L.loading));
  side([share, busy, s.channelId], () => {
    if (!share.enabled || !share.ready) return empty(share.enabled ? L.wait : L.shareOff);
    const button = (path, text, picture) => { const b = el('button', 'channel', icon(picture), el('span', null, text)); b.disabled = !!busy || !s.channelId; b.onclick = () => order(path).then(readSide).then(draw); return b; };
    if (share.active) return [el('p', 'empty', `${L.sharing} ${share.name || ''}`), button('/share/stop', L.stop, 'screen')];
    return [...(s.channelId ? [] : empty(L.joinFirst)), button('/share/pick', L.pickPc, 'open'), ...(share.apps || []).map((a) => button(`/share/app?pid=${a.pid}`, a.name, 'screen'))];
  });
}

function begin() {
  L = TEXT[String(window.iCUE?.iCUELanguage || navigator.language).slice(0, 2)] || TEXT.en;
  document.documentElement.lang = L === TEXT.ru ? 'ru' : 'en';
  for (const [k, v] of Object.entries({ ...COLOURS, ...window.tableston?.theme })) if (typeof v === 'string') document.documentElement.style.setProperty(`--${k}`, v);
  document.body.classList.toggle('nameless', window.showNames === false);
  if (['voice', 'chat', 'sounds'].includes(window.firstTab)) tab = window.firstTab;
  link = window.tableston?.discord;
  if (!link) return away(L.onlyTitle, L.only);
  away(L.looking, '');
  // the voices twice a second, so that the ring follows them; the rest slowly; nothing unseen
  let next = 0, sideNext = 0, asking = false, sideAsking = false;
  setInterval(() => {
    if (document.hidden || !visible) { next = sideNext = 0; return; }
    const now = Date.now();
    if (!asking && !busy && now >= next) { asking = true; read().then(() => { asking = false; next = Date.now() + (data?.snapshot?.channelId ? 450 : 2000); if (!busy) draw(); }); }
    if (!sideAsking && !busy && data?.snapshot?.connected && tab !== 'voice' && now >= sideNext) { sideAsking = true; readSide().then(() => { sideAsking = false; sideNext = Date.now() + (tab === 'sounds' ? 15000 : 2000); if (!busy) draw(); }); }
  }, 150);
  new IntersectionObserver((e) => { visible = e[e.length - 1].isIntersecting; }).observe(document.body);
}
window.icueEvents = { onICUEInitialized: begin };
if (window.iCUE_initialized) begin();
