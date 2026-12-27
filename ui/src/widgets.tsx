import { useCallback, useEffect, useRef, useState } from 'react';
import { Builder, draft, emptyDesign, type Design } from './builder';
import { DiscordSetup } from './discord';
import type { PageProps } from './pages';
import { Card, Choice, Row, Slider, Toggle } from './parts';
import { SENSORS } from './sensors';
import { t } from './text';

interface Property { name: string; type: string; label?: string; default?: string; values?: string; min?: string; max?: string; step?: string; filters?: string }
interface Access { files: boolean; near: boolean }
interface Widget {
  page: string;
  title: string;
  enabled: boolean;
  /** title of the page it is a block of; none: it has a page of its own */
  on?: string | null;
  old?: boolean;
  /** made with our builder, can be opened there */
  built?: boolean;
  wants?: Access | null;
  access?: Access;
  properties: Property[];
  settings: Record<string, unknown>;
  translations: unknown;
  modules: { name: string; code: string }[];
  groups?: { title?: string; info?: string; properties?: string[] }[] | null;
}
interface Known { label: string; value: unknown; options: { key: string; value: string }[]; min: number; max: number; step: number }
interface Block { id: string; type: string; x: number; y: number; w: number; h: number; divides: boolean }
interface PanelPage { id: string; title: string; enabled: boolean; room: boolean; blocks: Block[] }
interface Own { name: string; title: string; page: string; installed: boolean }
interface Question extends Access { token: string; about: string }

const HEADERS = { 'X-Tableston': '1' };

/** What our own widgets are for; their names come from the PC program. */
const OWN: Record<string, string> = {
  obs: 'Сцены, звук, эфир и запись с живой картинкой. Нужен OBS 28 или новее.',
  discord: 'Голосовой канал, кто говорит, микрофон, чат и звуки. Подключение займёт пару минут.',
};

/**
 * Labels, defaults and lists of a widget are little programs by its author. They run in a frame
 * without any rights: no network, no storage, no way to this page but one message.
 */
const EVALUATOR = `<!doctype html><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval'"><script>
addEventListener('message', (e) => {
  const { widget, language } = e.data, W = widget.translations || {};
  const tr = (k) => W[language]?.translation?.[k] ?? W.en?.translation?.[k] ?? k;
  const plugins = { Sensorsdataprovider: { getDefaultSensorIdBlock: (type) => ({ temperature: 'gpu-temp', load: 'cpu-load', power: 'gpu-power', fan: 'gpu-fan' })[type] ?? 'cpu-load' } };
  window.iCUE = { iCUELanguage: language, fpsLimit: 30, isPreview: false, defaultTemperatureUnit: () => '\u00B0C', default24HourFormat: () => '24h',
    defaultTimeZone: () => Intl.DateTimeFormat().resolvedOptions().timeZone, allTimeZones: () => Intl.supportedValuesOf('timeZone').map((z) => ({ key: z, value: z })) };
  for (const m of widget.modules || []) try { window[m.name] = new Function('tr', m.code)(tr); } catch {}
  const run = (s) => { if (s == null) return undefined; try { return new Function('tr', 'plugins', 'return (' + s + ')')(tr, plugins); } catch { return s; } };
  const text = (v) => String(v?.value ?? v?.label ?? v?.name ?? v?.key ?? v);
  const out = {};
  for (const p of widget.properties) {
    const options = [].concat(run(p.values) ?? []).map((v) => ({ key: String(v?.key ?? v), value: text(v) }));
    const num = (s, or) => { const n = Number(run(s)); return s == null || !isFinite(n) ? or : n; };
    out[p.name] = { label: text(run(p.label) ?? p.name), value: run(p.default) ?? options[0]?.key, options, min: num(p.min, 0), max: num(p.max, 100), step: num(p.step, 1) };
  }
  // names of groups cannot be names of settings: those have no colon
  (widget.groups || []).forEach((g, i) => { out['group:' + i] = { label: g.title ? text(run(g.title)) : '', value: g.info ? text(run(g.info)) : '', options: [], min: 0, max: 0, step: 0 }; });
  e.source.postMessage(JSON.parse(JSON.stringify(out)), '*');
});
parent.postMessage('ready', '*');
</script>`;

function useEvaluated(widget: Widget) {
  const frame = useRef<HTMLIFrameElement>(null);
  const [known, setKnown] = useState<Record<string, Known> | null>(null);
  useEffect(() => {
    const hear = (e: MessageEvent) => {
      if (e.source !== frame.current?.contentWindow) return;
      if (e.data === 'ready') frame.current!.contentWindow!.postMessage({ widget, language: document.documentElement.lang }, '*');
      else if (e.data && typeof e.data === 'object') setKnown(e.data as Record<string, Known>);
    };
    addEventListener('message', hear);
    return () => removeEventListener('message', hear);
    // the page of a widget only changes by installing it again
  }, [widget.page]);
  return { known, frame: <iframe ref={frame} hidden sandbox="allow-scripts" srcDoc={EVALUATOR} title="" /> };
}

function Settings({ widget, change }: { widget: Widget; change: (name: string, value: unknown) => void }) {
  const { known, frame } = useEvaluated(widget);
  const row = (p: Property) => {
    if (!known) return null;
    const k = known[p.name];
    if (!k) return null;
    const value = p.name in widget.settings ? widget.settings[p.name] : k.value;
    const set = (v: unknown) => change(p.name, v);
    const id = `${widget.page}-${p.name}`;
    switch (p.type) {
          case 'switch':
            return <Toggle key={p.name} label={k.label} on={value === true} onChange={set} />;
          case 'slider':
            return <Slider key={p.name} label={k.label} value={Number(value ?? k.min)} min={k.min} max={k.max} step={k.step} unit="" onChange={set} />;
          case 'color':
            return <Row key={p.name} label={k.label} labelFor={id}><Colour id={id} value={String(value ?? '#ffffff')} onChange={set} /></Row>;
          case 'textfield':
            return <Row key={p.name} label={k.label} labelFor={id}><TextField id={id} wide={/url|link|key|адрес|ссылк|ключ/i.test(`${p.name} ${k.label}`)} value={String(value ?? '')} onChange={set} /></Row>;
          case 'tab-buttons':
            return <Row key={p.name} label={k.label}><Choice label={k.label} value={String(value)} options={k.options.map((o) => [o.key, o.value])} onChange={set} /></Row>;
          case 'combobox':
          case 'search-combobox':
            return <Row key={p.name} label={k.label} labelFor={id}><select id={id} value={String(value)} onChange={(e) => set(e.target.value)}>{k.options.map((o) => <option key={o.key} value={o.key}>{o.value}</option>)}</select></Row>;
          case 'sensors-combobox':
            return <Row key={p.name} label={k.label} labelFor={id}><select id={id} value={String(value)} onChange={(e) => set(e.target.value)}>{SENSORS.map(([s, n]) => <option key={s} value={s}>{t(n)}</option>)}</select></Row>;
          case 'media-selector':
            return <Picture key={p.name} label={k.label} page={widget.page} name={p.name} chosen={Array.isArray(value)} onChange={set} />;
          case 'sensors-factory':
            return <Sensors key={p.name} label={k.label} value={value} onChange={set} />;
          default:
            return <Row key={p.name} label={k.label} hint={t('Пока не настраивается')}>{null}</Row>;
    }
  };
  // the author's groups first, then whatever they left out
  const groups = (widget.groups ?? []).map((g, i) => ({ ...known?.[`group:${i}`], rows: (g.properties ?? []).flatMap((n) => widget.properties.filter((p) => p.name === n)) })).filter((g) => g.rows.length);
  const rest = widget.properties.filter((p) => !groups.some((g) => g.rows.includes(p)));
  return (
    <div className="settings">
      {frame}
      {known && groups.map((g, i) => (
        <details key={i} open={groups.length < 3 || i === 0}>
          <summary>{g.label || t('Настройки')}</summary>
          {g.value ? <p className="note">{String(g.value)}</p> : null}
          {g.rows.map(row)}
        </details>
      ))}
      {known && rest.map(row)}
      {widget.properties.length === 0 && <p className="note">{t('У этого виджета нет настроек.')}</p>}
    </div>
  );
}

/** Size of a picture or video as the browser sees it; null if it cannot show it. */
async function sizeOf(file: File): Promise<[number, number] | null> {
  const url = URL.createObjectURL(file);
  try {
    if (file.type.startsWith('video/')) {
      const v = document.createElement('video');
      v.src = url;
      await new Promise((ok, no) => { v.onloadedmetadata = ok; v.onerror = no; });
      return [v.videoWidth, v.videoHeight];
    }
    const i = new Image();
    i.src = url;
    await i.decode();
    return [i.naturalWidth || 1000, i.naturalHeight || 1000]; // drawings may have no size
  } catch {
    return null;
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** The file goes to the PC program; the setting is its name there and its size: runtime.js makes the rest. */
function Picture({ label, page, name, chosen, onChange }: { label: string; page: string; name: string; chosen: boolean; onChange: (v: unknown) => void }) {
  const [error, setError] = useState('');
  const choose = async (file: File | undefined) => {
    if (!file) return;
    setError('');
    const size = await sizeOf(file);
    if (!size) return setError('Этот файл не открывается как картинка.');
    if (file.size > 32 * 1024 * 1024) return setError('Файл больше 32 МБ.');
    const kind = file.name.split('.').pop() ?? '';
    const r = await fetch(`api/media?${page}&${name}&${encodeURIComponent(kind)}`, { method: 'POST', headers: { ...HEADERS, 'Content-Type': 'application/octet-stream' }, body: file });
    if (r.ok) onChange([await r.json(), ...size]); else setError('Не получилось сохранить картинку.');
  };
  return (
    <Row label={label} hint={error ? t(error) : chosen ? t('Выбрана') : undefined}>
      <label className="button">{t('Выбрать файл')}
        <input type="file" aria-label={label} accept="image/png,image/jpeg,image/gif,image/webp,image/svg+xml,video/mp4,video/webm" onChange={(e) => { void choose(e.target.files?.[0]); e.target.value = ''; }} />
      </label>
      {chosen && <button type="button" onClick={() => onChange('')}>{t('Убрать')}</button>}
    </Row>
  );
}

interface Sensor { sensorId: string; color: string }

function Sensors({ label, value, onChange }: { label: string; value: unknown; onChange: (v: Sensor[]) => void }) {
  // the author's default is one sensor, without a colour
  const all: Sensor[] = Array.isArray(value) ? (value as Sensor[]) : typeof value === 'string' && value ? [{ sensorId: value, color: '#f0a060' }] : [];
  const put = (i: number, s: Partial<Sensor>) => onChange(all.map((x, n) => (n === i ? { ...x, ...s } : x)));
  const free = SENSORS.find(([s]) => !all.some((x) => x.sensorId === s));
  return (
    <div className="sensors" role="group" aria-label={label}>
      <Row label={label}><button type="button" disabled={!free} onClick={() => onChange([...all, { sensorId: free![0], color: '#f0a060' }])}>{t('Добавить датчик')}</button></Row>
      {all.map((s, i) => (
        <div className="row-control" key={i}>
          <select aria-label={t('Датчик')} value={s.sensorId} onChange={(e) => put(i, { sensorId: e.target.value })}>{SENSORS.map(([id, n]) => <option key={id} value={id}>{t(n)}</option>)}</select>
          <Colour id={`sensor-${i}`} name={t('Цвет')} value={s.color} onChange={(color) => put(i, { color })} />
          <button type="button" onClick={() => onChange(all.filter((_, n) => n !== i))}>{t('Убрать')}</button>
        </div>
      ))}
    </div>
  );
}

/** Blocks of the panel that come up most; others show the name PhoneBox has for them. */
const BLOCKS: Record<string, string> = {
  clock: 'Часы', analog: 'Часы', worldclock: 'Мировое время', media: 'Музыка', 'ai-block': 'Лимиты ИИ', quotas: 'Лимиты ИИ', sessions: 'Сеансы ИИ', shortcuts: 'Ярлыки', 'monitor-keys': 'Кнопки монитора', chart: 'График', meters: 'Датчики', gauge: 'Датчик', stat: 'Датчик',
  processes: 'Процессы', forecast: 'Прогноз', weather: 'Погода', calendar: 'Календарь', agenda: 'Дела', pomodoro: 'Помидор', timer: 'Таймер', note: 'Заметка', checklist: 'Список дел', volume: 'Громкость', github: 'GitHub', photos: 'Фото', image: 'Картинка', html: 'Свой блок',
};

/** The pages of the panel as they lie on the tablet: our own blocks and widgets of iCUE in one grid. */
function PanelMap({ pages, widgets, moving, onBlock, onRoom }: { pages: PanelPage[]; widgets: Widget[]; moving?: string; onBlock: (page: PanelPage, block: Block) => void; onRoom?: (page: PanelPage) => void }) {
  const title = (b: Block) => widgets.find((w) => w.page === b.id)?.title ?? t(BLOCKS[b.id] ?? BLOCKS[b.type] ?? b.type);
  return (
    <div className="map">
      {pages.map((p) => (
        <section key={p.id} aria-label={p.title} className={p.enabled ? '' : 'hidden-page'}>
          <h3>{p.title}</h3>
          <div className="screen">
            {p.blocks.map((b) => {
              const theirs = widgets.some((w) => w.page === b.id);
              return <button type="button" key={b.id} className={`${theirs ? 'theirs' : ''} ${b.id === moving ? 'moving' : ''}`} style={{ gridArea: `${b.y + 1} / ${b.x + 1} / span ${b.h} / span ${b.w}` }}
                disabled={moving ? b.id === moving || !b.divides : !theirs} onClick={() => onBlock(p, b)}>{title(b)}</button>;
            })}
          </div>
          {onRoom && p.room && <button type="button" onClick={() => onRoom(p)}>{t('На свободное место')}</button>}
        </section>
      ))}
    </div>
  );
}

/** What a widget wants beyond its own page; nothing is on until the user says so. */
function Permissions({ wants, access, onChange }: { wants: Access; access: Access; onChange: (a: Access) => void }) {
  return (
    <>
      {wants.near && <Toggle label={t('Связь с программами и устройствами')} hint={t('Виджет сможет обращаться к программам на этом ПК и к устройствам в домашней сети. Без этого он, скорее всего, не заработает.')} on={access.near} onChange={(near) => onChange({ ...access, near })} />}
      {wants.files && <Toggle label={t('Чтение файлов')} hint={t('Только тех файлов и папок, которые виджет назвал при установке.')} on={access.files} onChange={(files) => onChange({ ...access, files })} />}
    </>
  );
}

/** The colour field reports every shade while the pointer moves; only the last one is sent. */
function Colour({ id, name, value, onChange }: { id: string; name?: string; value: string; onChange: (v: string) => void }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  useEffect(() => {
    if (now === value) return;
    const timer = setTimeout(() => onChange(now), 400);
    return () => clearTimeout(timer);
  }, [now]);
  return <input id={id} type="color" aria-label={name} value={/^#[0-9a-f]{6}/i.test(now) ? now.slice(0, 7) : '#ffffff'} onChange={(e) => setNow(e.target.value)} />;
}

function TextField({ id, wide, value, onChange }: { id: string; wide: boolean; value: string; onChange: (v: string) => void }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const send = () => { if (now !== value) onChange(now); };
  return <input id={id} type="text" value={now} maxLength={2000} onChange={(e) => setNow(e.target.value)} spellCheck={false} className={wide || value.length > 24 ? 'long' : undefined} onBlur={send} onKeyDown={(e) => { if (e.key === 'Enter') send(); }} />;
}

export function WidgetsPage({ state, act }: PageProps) {
  const [widgets, setWidgets] = useState<Widget[] | null>(null);
  const [own, setOwn] = useState<Own[]>([]);
  const [pages, setPages] = useState<PanelPage[]>([]);
  const [moving, setMoving] = useState('');
  const [open, setOpen] = useState('');
  const [removing, setRemoving] = useState('');
  const [question, setQuestion] = useState<Question | null>(null);
  const [allowed, setAllowed] = useState<Access>({ files: false, near: false });
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);
  const [building, setBuilding] = useState<Design | null>(null);
  const [saved, setSaved] = useState('');

  const load = useCallback(async () => {
    const r = await fetch('api/widgets', { headers: HEADERS, cache: 'no-store' });
    if (r.ok) setWidgets((await r.json()) as Widget[]);
    const o = await fetch('api/own-widgets', { headers: HEADERS, cache: 'no-store' });
    if (o.ok) setOwn((await o.json()) as Own[]);
    const p = await fetch('api/panel-pages', { headers: HEADERS, cache: 'no-store' });
    if (p.ok) setPages((await p.json()) as PanelPage[]);
  }, []);
  useEffect(() => { void load(); }, [load]);

  const choose = async (file: File | undefined) => {
    if (!file) return;
    setError('');
    setQuestion(null);
    setBusy(true);
    try {
      const r = await fetch('api/widget', { method: 'POST', headers: { ...HEADERS, 'Content-Type': 'application/octet-stream' }, body: file });
      const a = (await r.json()) as Question & { error?: string };
      setAllowed({ files: false, near: false });
      if (r.ok) setQuestion(a); else setError(a.error ?? '');
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const install = async () => {
    const token = question!.token;
    setQuestion(null);
    setBusy(true);
    const done = (await act('widget-install', allowed, token)) as { page?: string } | null;
    await load();
    // most widgets need to be told something first
    if (done?.page) setOpen(done.page);
    setBusy(false);
  };
  const add = async (name: string) => {
    setBusy(true);
    const done = (await act('widget-own', true, name)) as { page?: string } | null;
    await load();
    if (done?.page) setOpen(done.page);
    setBusy(false);
  };
  const change = async (w: Widget, name: string, value: unknown) => {
    setWidgets((all) => all!.map((x) => (x.page === w.page ? { ...x, settings: { ...x.settings, [name]: value } } : x)));
    await act('widget-set', { name, value }, w.page);
  };

  const move = async (w: Widget, page: string | null, beside: string | null) => {
    setMoving('');
    await act('widget-place', { page, beside }, w.page);
    await load();
  };
  // pages with one widget of iCUE are in the list below anyway
  const shared = pages.filter((p) => !p.id.startsWith('icue-'));
  const allow = async (w: Widget, access: Access) => {
    setWidgets((all) => all!.map((x) => (x.page === w.page ? { ...x, access } : x)));
    await act('widget-access', access, w.page);
    await load(); // refused, or the page has been made anew
  };

  const rebuild = async (w: Widget) => {
    setError('');
    const r = await fetch(`api/design?${w.page}`, { headers: HEADERS, cache: 'no-store' });
    const d = (await r.json()) as Design & { error?: string };
    if (r.ok) setBuilding(d); else setError(d.error ?? '');
  };
  const unfinished = draft();

  if (building) {
    return <Builder start={building} theme={state.theme.now} onClose={() => setBuilding(null)} onSaved={(page) => { setBuilding(null); setOpen(page); void load(); }} />;
  }
  return (
    <>
      <h1>{t('Виджеты')}</h1>
      <Card>
        <Row label={t('Собрать свой виджет')} hint={t('Датчики, часы, музыка, кнопки и картинки на сетке. Без программирования.')}>
          {unfinished && <button type="button" onClick={() => setBuilding(unfinished)}>{t('Продолжить')}{unfinished.name && ` «${unfinished.name}»`}</button>}
          <button type="button" className="primary" onClick={() => setBuilding(emptyDesign())}>{t('Новый виджет')}</button>
        </Row>
      </Card>
      <label className={`drop ${over ? 'over' : ''}`} onDragOver={(e) => { e.preventDefault(); setOver(true); }} onDragLeave={() => setOver(false)}
        onDrop={(e) => { e.preventDefault(); setOver(false); void choose(e.dataTransfer.files[0]); }}>
        <input type="file" accept=".icuewidget" onChange={(e) => { void choose(e.target.files?.[0]); e.target.value = ''; }} />
        <b>{t(busy ? 'Минуту …' : 'Добавить виджет iCUE')}</b>
        <span>{t('Выберите файл .icuewidget или перетащите его сюда. Виджет станет отдельной страницей на планшете.')}</span>
      </label>
      {error && <p className="error" role="alert">{error}</p>}
      {question && (
        <Card title={t('Установить этот виджет?')}>
          <pre className="about">{question.about}</pre>
          <p className="note">{t('Виджеты – это чужие программы. Ставьте только те, которым доверяете.')}</p>
          <Permissions wants={question} access={allowed} onChange={setAllowed} />
          <div className="row-control answers">
            <button type="button" className="primary" onClick={() => void install()}>{t('Установить')}</button>
            <button type="button" onClick={() => setQuestion(null)}>{t('Отмена')}</button>
          </div>
        </Card>
      )}
      {own.some((o) => !o.installed) && (
        <Card title={t('Готовые виджеты')}>
          {own.filter((o) => !o.installed).map((o) => (
            <Row key={o.name} label={o.title} hint={OWN[o.name] ? t(OWN[o.name]) : undefined}><button type="button" disabled={busy} onClick={() => void add(o.name)}>{t('Добавить')}</button></Row>
          ))}
        </Card>
      )}
      {widgets && shared.length > 0 && !question && !moving && (
        <Card title={t('Страницы панели')} note={t('Наши блоки и виджеты iCUE на одной сетке. Блоки добавляются и меняют размер в разделе «Панель».')}>
          <PanelMap pages={shared.filter((p) => p.enabled)} widgets={widgets} onBlock={(_, b) => { setOpen(b.id); setTimeout(() => document.getElementById(`widget-${b.id}`)?.scrollIntoView({ block: 'center' }), 50); }} />
          <div className="row-control answers"><a className="button" href="#/panel">{t('Открыть редактор панели')}</a></div>
        </Card>
      )}
      {widgets?.length === 0 && !question && <p className="note">{t('Пока ни одного виджета.')}</p>}
      {widgets?.map((w) => (
        <Card key={w.page}>
          <Row label={w.title} hint={w.on ? `${t('Блок на странице')} «${w.on}»` : t(w.enabled ? 'Страница на планшете' : 'Спрятан')}>
            <button type="button" id={`widget-${w.page}`} aria-expanded={open === w.page} onClick={() => setOpen(open === w.page ? '' : w.page)}>{t('Настроить')}</button>
            {!w.on && <input type="checkbox" role="switch" className="switch" aria-label={t('Показывать на планшете')} checked={w.enabled}
              onChange={(e) => { const on = e.target.checked; setWidgets((all) => all!.map((x) => (x.page === w.page ? { ...x, enabled: on } : x))); void act('widget-show', on, w.page); }} />}
          </Row>
          {w.old && <p className="error">{t('Установлен старой версией Tableston и может не работать. Добавьте его файл ещё раз, настройки останутся.')}</p>}
          {open === w.page && (
            <>
              <Row label={t('Место на панели')} hint={t('Своя страница или блок рядом с часами, музыкой и другими.')}>
                <button type="button" aria-expanded={moving === w.page} onClick={() => setMoving(moving === w.page ? '' : w.page)}>{t(moving === w.page ? 'Отмена' : 'Изменить')}</button>
              </Row>
              {moving === w.page && (
                <div className="placing">
                  <p className="note">{t('Нажмите на блок, чтобы разделить с ним место пополам. Размеры потом меняются в разделе «Панель».')}</p>
                  {w.on && <button type="button" onClick={() => void move(w, null, null)}>{t('На свою страницу')}</button>}
                  <PanelMap pages={shared.filter((p) => p.enabled)} widgets={widgets} moving={w.page} onBlock={(p, b) => void move(w, p.id, b.id)} onRoom={(p) => void move(w, p.id, null)} />
                </div>
              )}
              {w.page === own.find((o) => o.name === 'discord')?.page && <DiscordSetup act={act} />}
              {w.wants && w.access && <Permissions wants={w.wants} access={w.access} onChange={(a) => void allow(w, a)} />}
              {w.built ? (
                <Row label={t('Собран в конструкторе')} hint={saved === w.page ? t('Файл лежит в загрузках. Его можно поставить на другой ПК.') : undefined}>
                  <button type="button" className="primary" onClick={() => void rebuild(w)}>{t('Открыть конструктор')}</button>
                  <button type="button" onClick={() => void act('widget-export', true, w.page).then((a) => { if (a) setSaved(w.page); })}>{t('Сохранить файлом')}</button>
                </Row>
              ) : <Settings widget={w} change={(n, v) => void change(w, n, v)} />}
              <div className="row-control answers">
                {removing === w.page ? (
                  <>
                    <span>{t('Удалить вместе с его данными?')}</span>
                    <button type="button" className="danger" onClick={() => void act('widget-remove', true, w.page).then(load)}>{t('Удалить')}</button>
                    <button type="button" onClick={() => setRemoving('')}>{t('Отмена')}</button>
                  </>
                ) : <button type="button" onClick={() => setRemoving(w.page)}>{t('Удалить виджет')}</button>}
              </div>
            </>
          )}
        </Card>
      ))}
    </>
  );
}
