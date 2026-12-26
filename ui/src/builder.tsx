import { useCallback, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import page from '../../widgets/builder/index.html?raw';
import player from '../../widgets/builder/scripts/app.js?raw';
import look from '../../widgets/builder/styles/style.css?raw';
import type { Theme } from './api';
import { Card, Choice, Row, Slider, Toggle } from './parts';
import { SENSORS } from './sensors';
import { language, t } from './text';

type Kind = 'text' | 'clock' | 'sensor' | 'media' | 'button' | 'weather' | 'image' | 'timer';
interface Place { x: number; y: number; w: number; h: number }
interface Part extends Place { id: string; type: Kind; [more: string]: string | number | boolean | undefined }
export interface Design { id?: string; name: string; version?: number; look: 'cards' | 'one' | 'clear'; parts: Part[] }
interface Target { id: string; title?: string; icon?: string }
interface Choices { keys: Target[]; pages: Target[] }

const COLS = 12, ROWS = 6;
/** the page of a widget on the tablet, held level */
const WIDTH = 1138, HEIGHT = 711;
const HEADERS = { 'X-Tableston': '1' };
const DRAFT = 'tableston-draft';

const KINDS: { type: Kind; title: string; w: number; h: number; more?: Record<string, string | number | boolean> }[] = [
  { type: 'sensor', title: 'Датчик', w: 3, h: 2, more: { sensor: 'cpu-load', view: 'ring' } },
  { type: 'clock', title: 'Часы', w: 4, h: 2 },
  { type: 'media', title: 'Музыка', w: 6, h: 2 },
  { type: 'button', title: 'Кнопка', w: 2, h: 2, more: { does: 'key', to: '' } },
  { type: 'weather', title: 'Погода', w: 4, h: 2 },
  { type: 'timer', title: 'Таймер', w: 3, h: 2, more: { minutes: 25 } },
  { type: 'text', title: 'Текст', w: 4, h: 1 },
  { type: 'image', title: 'Картинка', w: 3, h: 3 },
];
const titleOf = (p: Part) => t(KINDS.find((k) => k.type === p.type)?.title ?? p.type);
const sensorName = (id: string) => t(SENSORS.find(([s]) => s === id)?.[1] ?? id);
/** colours of the theme, so that a widget follows it */
const COLOURS: [string, string][] = [['accent', 'Основной'], ['text', 'Светлый'], ['clay', 'Глина'], ['good', 'Зелёный'], ['soft', 'Приглушённый']];

const TEMPLATES: { title: string; hint: string; parts: () => Omit<Part, 'id'>[] }[] = [
  { title: 'Состояние ПК', hint: 'Процессор, видеокарта, память и график', parts: () => [
    { type: 'sensor', x: 0, y: 0, w: 4, h: 3, sensor: 'cpu-load', view: 'ring', label: sensorName('cpu-load') },
    { type: 'sensor', x: 4, y: 0, w: 4, h: 3, sensor: 'gpu-load', view: 'ring', label: sensorName('gpu-load'), colour: 'clay' },
    { type: 'sensor', x: 8, y: 0, w: 4, h: 3, sensor: 'ram-load', view: 'ring', label: sensorName('ram-load'), colour: 'good' },
    { type: 'sensor', x: 0, y: 3, w: 8, h: 3, sensor: 'gpu-load', view: 'chart', label: sensorName('gpu-load'), colour: 'clay' },
    { type: 'sensor', x: 8, y: 3, w: 4, h: 3, sensor: 'gpu-temp', view: 'number', label: sensorName('gpu-temp') },
  ] },
  { title: 'Музыка и часы', hint: 'Обложка, кнопки, время и погода', parts: () => [
    { type: 'media', x: 0, y: 0, w: 8, h: 4 },
    { type: 'clock', x: 8, y: 0, w: 4, h: 2 },
    { type: 'weather', x: 8, y: 2, w: 4, h: 2 },
    { type: 'sensor', x: 0, y: 4, w: 6, h: 2, sensor: 'cpu-load', view: 'bar', label: sensorName('cpu-load') },
    { type: 'sensor', x: 6, y: 4, w: 6, h: 2, sensor: 'gpu-load', view: 'bar', label: sensorName('gpu-load'), colour: 'clay' },
  ] },
  { title: 'Работа', hint: 'Таймер, часы и кнопки', parts: () => [
    { type: 'timer', x: 0, y: 0, w: 6, h: 4, minutes: 25 },
    { type: 'clock', x: 6, y: 0, w: 6, h: 4 },
    ...[0, 3, 6, 9].map((x) => ({ type: 'button' as const, x, y: 4, w: 3, h: 2, does: 'key', to: '' })),
  ] },
];

const meets = (a: Place, b: Place) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
const fits = (p: Place, parts: Part[], self?: string) => p.w > 0 && p.h > 0 && p.x >= 0 && p.y >= 0 && p.x + p.w <= COLS && p.y + p.h <= ROWS && !parts.some((o) => o.id !== self && meets(p, o));
const newId = () => Math.random().toString(36).slice(2, 8);

/** The first free place, smaller if there is none of the wanted size. */
function room(parts: Part[], w: number, h: number): Place | null {
  for (let size = w * h; size > 0; size--) {
    for (let hh = h; hh > 0; hh--) {
      const ww = size / hh;
      if (!Number.isInteger(ww) || ww > w) continue;
      for (let y = 0; y + hh <= ROWS; y++) for (let x = 0; x + ww <= COLS; x++) if (fits({ x, y, w: ww, h: hh }, parts)) return { x, y, w: ww, h: hh };
    }
  }
  return null;
}

export const emptyDesign = (): Design => ({ name: '', look: 'cards', parts: [] });
export function draft(): Design | null {
  try {
    const d = JSON.parse(localStorage.getItem(DRAFT) ?? 'null') as Design | null;
    return d && Array.isArray(d.parts) && d.parts.length ? d : null;
  } catch {
    return null;
  }
}

/** The player of the finished widget in a frame without any rights; it gets each design as a message. */
const FRAME = page.replace('__DESIGN__', 'null').replace(/<link rel="icon"[^>]*>/, '')
  .replace(/<link rel="stylesheet"[^>]*>/, () => `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:"><style>${look}</style>`)
  .replace(/<script src="[^"]*"><\/script>/, () => `<script>window.PREVIEW = true</script><script>${player}</script>`);

function Preview({ design, theme }: { design: Design; theme: Theme }) {
  const frame = useRef<HTMLIFrameElement>(null);
  const send = useCallback(() => frame.current?.contentWindow?.postMessage({ design, theme: theme.colors, language }, '*'), [design, theme.id]);
  useEffect(() => {
    send();
    const hear = (e: MessageEvent) => { if (e.source === frame.current?.contentWindow && e.data === 'ready') send(); };
    addEventListener('message', hear);
    return () => removeEventListener('message', hear);
  }, [send]);
  return <iframe ref={frame} sandbox="allow-scripts" srcDoc={FRAME} title={t('Предпросмотр')} tabIndex={-1} />;
}

/** A picture no larger than a tablet can show. */
async function shrink(file: File): Promise<string> {
  const url = URL.createObjectURL(file);
  try {
    const i = new Image();
    i.src = url;
    await i.decode();
    const [w, h] = [i.naturalWidth || 800, i.naturalHeight || 800], k = Math.min(1, 1400 / Math.max(w, h));
    const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(w * k));
    c.height = Math.max(1, Math.round(h * k));
    c.getContext('2d')!.drawImage(i, 0, 0, c.width, c.height);
    return c.toDataURL('image/webp', 0.86);
  } finally {
    URL.revokeObjectURL(url);
  }
}

function Field({ label, hint, value, max, placeholder, onChange }: { label: string; hint?: string; value: string; max: number; placeholder?: string; onChange: (v: string) => void }) {
  const id = `field-${label}`;
  return <Row label={label} hint={hint} labelFor={id}><input id={id} type="text" value={value} maxLength={max} placeholder={placeholder} spellCheck={false} onChange={(e) => onChange(e.target.value)} /></Row>;
}

/** Everything that can be set on the chosen element. */
function Inspector({ part, choices, set }: { part: Part; choices: Choices | null; set: (more: Partial<Part>, field?: string) => void }) {
  const [error, setError] = useState('');
  const text = (k: string) => String(part[k] ?? '');
  const colour = (
    <Row label={t('Цвет')}>
      <div className="paints" role="radiogroup" aria-label={t('Цвет')}>
        {COLOURS.map(([c, name]) => (
          <label key={c} title={t(name)} style={{ ['--paint' as string]: `var(--${c})` }}><input type="radio" name="paint" aria-label={t(name)} checked={(part.colour ?? 'accent') === c} onChange={() => set({ colour: c })} /><i /></label>
        ))}
      </div>
    </Row>
  );
  switch (part.type) {
    case 'text':
      return (
        <>
          <textarea aria-label={t('Текст')} rows={2} maxLength={500} value={text('text')} placeholder={t('Напишите что-нибудь')} onChange={(e) => set({ text: e.target.value }, 'text')} />
          <Row label={t('Размер')}><Choice label={t('Размер')} value={text('size') || 'm'} options={[['s', t('Мелкий')], ['m', t('Средний')], ['l', t('Крупный')]]} onChange={(size) => set({ size })} /></Row>
          <Row label={t('Расположение')}><Choice label={t('Расположение')} value={text('align') || 'left'} options={[['left', t('Слева')], ['center', t('По центру')], ['right', t('Справа')]]} onChange={(align) => set({ align })} /></Row>
        </>
      );
    case 'clock':
      return (
        <>
          <Toggle label={t('Дата')} on={part.date !== false} onChange={(date) => set({ date })} />
          <Toggle label={t('Секунды')} on={part.seconds === true} onChange={(seconds) => set({ seconds })} />
          <Toggle label={t('12 часов')} on={part.h12 === true} onChange={(h12) => set({ h12 })} />
        </>
      );
    case 'sensor': {
      const scale = /power|fan/.test(text('sensor'));
      return (
        <>
          <Row label={t('Датчик')} labelFor="sensor">
            <select id="sensor" value={text('sensor')} onChange={(e) => set({ sensor: e.target.value, max: undefined, ...(part.label === sensorName(text('sensor')) && { label: sensorName(e.target.value) }) })}>{SENSORS.map(([s, n]) => <option key={s} value={s}>{t(n)}</option>)}</select>
          </Row>
          <Row label={t('Вид')}><Choice label={t('Вид')} value={text('view') || 'number'} options={[['ring', t('Кольцо')], ['number', t('Число')], ['bar', t('Полоса')], ['chart', t('График')]]} onChange={(view) => set({ view })} /></Row>
          <Field label={t('Подпись')} value={text('label')} max={60} onChange={(label) => set({ label }, 'label')} />
          {scale && part.view !== 'number' && <Slider label={t('Верх шкалы')} value={Number(part.max) || (text('sensor').includes('fan') ? 3000 : 300)} min={50} max={text('sensor').includes('fan') ? 5000 : 800} step={50} unit="" onChange={(max) => set({ max })} />}
          {colour}
        </>
      );
    }
    case 'media':
      return (
        <>
          <Toggle label={t('Обложка')} on={part.cover !== false} onChange={(cover) => set({ cover })} />
          <Toggle label={t('Кнопки')} on={part.keys !== false} onChange={(keys) => set({ keys })} />
          {colour}
        </>
      );
    case 'button': {
      const does = text('does') || 'key', list = does === 'page' ? choices?.pages : choices?.keys;
      const known = list?.find((k) => k.id === part.to);
      const go = (id: string) => {
        const next = list?.find((k) => k.id === id);
        // the name and the picture come along, unless the user has written something else
        set({ to: id, ...((!part.label || part.label === known?.title) && { label: next?.title ?? '' }), ...((!part.icon || part.icon === known?.icon) && { icon: next?.icon ?? '' }) });
      };
      return (
        <>
          <Row label={t('Что делает')}><Choice label={t('Что делает')} value={does} options={[['key', t('Ярлык панели')], ['page', t('Открывает страницу')], ['link', t('Открывает сайт на ПК')]]} onChange={(d) => set({ does: d, to: '' })} /></Row>
          {does === 'link' ? <Field label={t('Адрес')} value={text('to')} max={500} placeholder="https://" hint={text('to') && !/^https?:\/\/./i.test(text('to')) ? t('Адрес начинается с https://') : undefined} onChange={(to) => set({ to }, 'to')} />
            : (
              <Row label={t(does === 'page' ? 'Страница' : 'Ярлык')} hint={does === 'key' ? t('Свои ярлыки создаются в разделе «Панель».') : undefined} labelFor="target">
                <select id="target" value={text('to')} onChange={(e) => go(e.target.value)}><option value="">{t('Выберите')}</option>{list?.map((k) => <option key={k.id} value={k.id}>{k.icon} {k.title}</option>)}</select>
              </Row>
            )}
          <Field label={t('Надпись')} value={text('label')} max={40} onChange={(label) => set({ label }, 'label')} />
          <Field label={t('Значок')} hint={t('Эмодзи. Клавиатура эмодзи: Win + точка.')} value={text('icon')} max={12} onChange={(icon) => set({ icon }, 'icon')} />
          {colour}
        </>
      );
    }
    case 'weather':
      return <><Toggle label={t('Самая низкая и высокая за день')} on={part.range !== false} onChange={(range) => set({ range })} /><p className="note">{t('Город задаётся в разделе «Панель».')}</p></>;
    case 'image':
      return (
        <>
          <Row label={t('Картинка')} hint={error || undefined}>
            <label className="button">{t('Выбрать файл')}<input type="file" accept="image/*" aria-label={t('Картинка')} onChange={(e) => {
              const f = e.target.files?.[0];
              e.target.value = '';
              setError('');
              if (f) shrink(f).then((picture) => set({ picture }), () => setError(t('Этот файл не открывается как картинка.')));
            }} /></label>
          </Row>
          <Row label={t('Как вписать')}><Choice label={t('Как вписать')} value={text('fit') || 'fill'} options={[['fill', t('Заполнить')], ['whole', t('Целиком')]]} onChange={(fit) => set({ fit })} /></Row>
        </>
      );
    case 'timer':
      return (
        <>
          <Slider label={t('Время')} value={Number(part.minutes) || 5} min={1} max={120} step={1} unit={` ${t('мин')}`} onChange={(minutes) => set({ minutes })} />
          <Field label={t('Подпись')} value={text('label')} max={40} onChange={(label) => set({ label }, 'label')} />
          {colour}
        </>
      );
  }
}

/** The grid over the preview: elements are moved and stretched here, with the mouse, a finger or the arrow keys. */
function Handles({ design, chosen, choose, place, remove }: { design: Design; chosen: string; choose: (id: string) => void; place: (id: string, to: Place, done: boolean) => void; remove: (id: string) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: string; from: Place; now: Place; x: number; y: number; stretch: boolean } | null>(null);
  const down = (e: PointerEvent, p: Part, stretch: boolean) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    choose(p.id);
    e.currentTarget.setPointerCapture(e.pointerId);
    const { x, y, w, h } = p;
    drag.current = { id: p.id, from: { x, y, w, h }, now: { x, y, w, h }, x: e.clientX, y: e.clientY, stretch };
  };
  const move = (e: PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const r = box.current!.getBoundingClientRect(), f = d.from;
    const dx = Math.round(((e.clientX - d.x) / r.width) * COLS), dy = Math.round(((e.clientY - d.y) / r.height) * ROWS);
    const keep = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));
    const to = d.stretch ? { ...f, w: keep(f.w + dx, 1, COLS - f.x), h: keep(f.h + dy, 1, ROWS - f.y) } : { ...f, x: keep(f.x + dx, 0, COLS - f.w), y: keep(f.y + dy, 0, ROWS - f.h) };
    if ((to.x === d.now.x && to.y === d.now.y && to.w === d.now.w && to.h === d.now.h) || !fits(to, design.parts, d.id)) return;
    d.now = to;
    place(d.id, to, false);
  };
  const up = () => {
    const d = drag.current;
    drag.current = null;
    if (d) place(d.id, d.now, true);
  };
  const key = (e: KeyboardEvent, p: Part) => {
    const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (e.key === 'Delete') { e.preventDefault(); remove(p.id); }
    if (!step) return;
    e.preventDefault();
    const to = e.shiftKey ? { x: p.x, y: p.y, w: p.w + step[0], h: p.h + step[1] } : { x: p.x + step[0], y: p.y + step[1], w: p.w, h: p.h };
    if (fits(to, design.parts, p.id)) place(p.id, to, true);
  };
  return (
    <div className="handles" ref={box} onPointerDown={() => choose('')}>
      {design.parts.map((p) => (
        <button type="button" key={p.id} aria-pressed={p.id === chosen} aria-label={`${titleOf(p)}, ${p.w} × ${p.h}`} style={{ gridArea: `${p.y + 1} / ${p.x + 1} / span ${p.h} / span ${p.w}` }}
          onPointerDown={(e) => down(e, p, false)} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onFocus={() => choose(p.id)} onKeyDown={(e) => key(e, p)}>
          {p.id === chosen && <i onPointerDown={(e) => down(e, p, true)} onPointerMove={move} onPointerUp={up} onPointerCancel={up} />}
        </button>
      ))}
    </div>
  );
}

export function Builder({ start, theme, onSaved, onClose }: { start: Design; theme: Theme; onSaved: (page: string) => void; onClose: () => void }) {
  const [design, setDesign] = useState(start);
  const [past, setPast] = useState<Design[]>([]);
  const [chosen, setChosen] = useState('');
  const [choices, setChoices] = useState<Choices | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [scale, setScale] = useState(0.6);
  const stage = useRef<HTMLDivElement>(null);
  const last = useRef(''); // typing in one field is one step back
  const before = useRef<Design | null>(null); // while an element is dragged

  useEffect(() => { void fetch('api/builder', { headers: HEADERS, cache: 'no-store' }).then(async (r) => { if (r.ok) setChoices((await r.json()) as Choices); }).catch(() => {}); }, []);
  useEffect(() => {
    const o = new ResizeObserver(([e]) => setScale(e.contentRect.width / WIDTH));
    o.observe(stage.current!);
    return () => o.disconnect();
  }, []);
  // nothing is lost when the window is closed or another section is opened
  useEffect(() => {
    if (design === start) return;
    const timer = setTimeout(() => { try { localStorage.setItem(DRAFT, JSON.stringify(design)); } catch { /* the pictures are too large for a draft */ } }, 300);
    return () => clearTimeout(timer);
  }, [design]);

  const change = (next: Design, field = '') => {
    if (!field || field !== last.current) setPast((p) => [...p.slice(-49), design]);
    last.current = field;
    setError('');
    setDesign(next);
  };
  const undo = () => {
    const to = past.at(-1);
    if (!to) return;
    last.current = '';
    setPast(past.slice(0, -1));
    setDesign(to);
  };
  useEffect(() => {
    const key = (e: globalThis.KeyboardEvent) => {
      if (e.ctrlKey && e.code === 'KeyZ' && !(e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement)) { e.preventDefault(); undo(); }
    };
    addEventListener('keydown', key);
    return () => removeEventListener('keydown', key);
  });

  const part = design.parts.find((p) => p.id === chosen);
  const add = (type: Kind, more: Partial<Part> = {}) => {
    const k = KINDS.find((x) => x.type === type)!;
    const at = room(design.parts, k.w, k.h);
    if (!at) return setError(t('Нет свободного места. Уменьшите или уберите что-нибудь.'));
    const p: Part = { id: newId(), type, ...at, ...k.more, ...(type === 'sensor' && { label: sensorName('cpu-load') }), ...more };
    change({ ...design, parts: [...design.parts, p] });
    setChosen(p.id);
  };
  const set = (more: Partial<Part>, field?: string) => change({ ...design, parts: design.parts.map((p) => (p.id === chosen ? ({ ...p, ...more } as Part) : p)) }, field && `${chosen}.${field}`);
  const place = (id: string, to: Place, done: boolean) => {
    const next = { ...design, parts: design.parts.map((p) => (p.id === id ? { ...p, ...to } : p)) };
    if (!done) { before.current ??= design; setDesign(next); return; }
    const old = before.current ?? design, was = old.parts.find((p) => p.id === id)!;
    before.current = null;
    last.current = '';
    if (was.x === to.x && was.y === to.y && was.w === to.w && was.h === to.h) return;
    setPast((p) => [...p.slice(-49), old]);
    setDesign(next);
  };
  const remove = (id: string) => { change({ ...design, parts: design.parts.filter((p) => p.id !== id) }); setChosen(''); };

  const save = async () => {
    setBusy(true);
    setError('');
    try {
      const r = await fetch('api/design', { method: 'POST', headers: { ...HEADERS, 'Content-Type': 'application/json' }, body: JSON.stringify({ ...design, name: design.name.trim() || t('Мой виджет') }) });
      const a = (await r.json()) as { page?: string; error?: string };
      if (r.ok && a.page) { localStorage.removeItem(DRAFT); return onSaved(a.page); }
      setError(a.error ?? '');
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };

  return (
    <div className="builder">
      <header>
        <h1>{t(design.id ? 'Свой виджет' : 'Новый виджет')}</h1>
        <div className="row-control">
          <button type="button" disabled={!past.length} onClick={undo}>{t('Вернуть')}</button>
          <button type="button" onClick={onClose}>{t('Закрыть')}</button>
          <button type="button" className="primary" disabled={busy || !design.parts.length} onClick={() => void save()}>{t(busy ? 'Минуту …' : design.id ? 'Сохранить' : 'Поставить на планшет')}</button>
        </div>
      </header>
      {error && <p className="error" role="alert">{error}</p>}
      <div className="bench">
        <div className="work">
          <div className="add" role="group" aria-label={t('Добавить')}>{KINDS.map((k) => <button type="button" key={k.type} onClick={() => add(k.type)}><span aria-hidden="true">+</span> {t(k.title)}</button>)}</div>
          <div className="glass" ref={stage} style={{ height: HEIGHT * scale }}>
            <div style={{ width: WIDTH, height: HEIGHT, transform: `scale(${scale})` }}>
              <Preview design={design} theme={theme} />
              <Handles design={design} chosen={chosen} choose={setChosen} place={place} remove={remove} />
            </div>
            {design.parts.length === 0 && (
              <div className="templates">
                <b>{t('Добавьте элемент сверху или начните с готового')}</b>
                <div>{TEMPLATES.map((x) => <button type="button" key={x.title} onClick={() => change({ ...design, name: design.name || t(x.title), parts: x.parts().map((p) => ({ ...p, id: newId() }) as Part) })}>{t(x.title)}<small>{t(x.hint)}</small></button>)}</div>
              </div>
            )}
          </div>
          <p className="note">{t('Перетащите элемент, чтобы передвинуть, потяните за угол, чтобы изменить размер. С клавиатуры: стрелки, вместе с Shift – размер, Delete – убрать. Цифры в предпросмотре для примера.')}</p>
        </div>
        <div className="tools">
          {part ? (
            <Card title={titleOf(part)} key={part.id}>
              <Inspector part={part} choices={choices} set={set} />
              <div className="row-control answers">
                <button type="button" onClick={() => { const { id: _, x: _x, y: _y, w: _w, h: _h, type, ...more } = part; add(type, more as Partial<Part>); }}>{t('Ещё такой же')}</button>
                <button type="button" onClick={() => remove(part.id)}>{t('Убрать')}</button>
              </div>
            </Card>
          ) : (
            <Card title={t('Виджет')}>
              <Field label={t('Название')} value={design.name} max={30} placeholder={t('Мой виджет')} onChange={(name) => change({ ...design, name }, 'name')} />
              <Row label={t('Фон')}><Choice label={t('Фон')} value={design.look} options={[['cards', t('Карточки')], ['one', t('Одна карточка')], ['clear', t('Без фона')]]} onChange={(l) => change({ ...design, look: l })} /></Row>
              <p className="note">{t('Нажмите на элемент, чтобы настроить его. Цвета берутся из темы.')}</p>
            </Card>
          )}
        </div>
      </div>
    </div>
  );
}
