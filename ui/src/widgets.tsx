import { useCallback, useEffect, useRef, useState } from 'react';
import type { PageProps } from './pages';
import { Card, Choice, Row, Slider, Toggle } from './parts';
import { t } from './text';

interface Property { name: string; type: string; label?: string; default?: string; values?: string; min?: string; max?: string; step?: string }
interface Widget {
  page: string;
  title: string;
  enabled: boolean;
  old?: boolean;
  properties: Property[];
  settings: Record<string, unknown>;
  translations: unknown;
  modules: { name: string; code: string }[];
  groups?: { title?: string; info?: string; properties?: string[] }[] | null;
}
interface Known { label: string; value: unknown; options: { key: string; value: string }[]; min: number; max: number; step: number }
interface Question { token: string; about: string; files: boolean }

const HEADERS = { 'X-Tableston': '1' };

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

const SENSORS: [string, string][] = [
  ['cpu-load', 'Процессор, загрузка'], ['cpu-temp', 'Процессор, температура'], ['cpu-power', 'Процессор, мощность'], ['gpu-load', 'Видеокарта, загрузка'], ['gpu-temp', 'Видеокарта, температура'],
  ['gpu-power', 'Видеокарта, мощность'], ['gpu-fan', 'Видеокарта, вентилятор'], ['gpu-memory', 'Видеокарта, память'], ['ram-load', 'Память'],
];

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

/** The colour field reports every shade while the pointer moves; only the last one is sent. */
function Colour({ id, value, onChange }: { id: string; value: string; onChange: (v: string) => void }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  useEffect(() => {
    if (now === value) return;
    const timer = setTimeout(() => onChange(now), 400);
    return () => clearTimeout(timer);
  }, [now]);
  return <input id={id} type="color" value={/^#[0-9a-f]{6}/i.test(now) ? now.slice(0, 7) : '#ffffff'} onChange={(e) => setNow(e.target.value)} />;
}

function TextField({ id, wide, value, onChange }: { id: string; wide: boolean; value: string; onChange: (v: string) => void }) {
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const send = () => { if (now !== value) onChange(now); };
  return <input id={id} type="text" value={now} maxLength={2000} onChange={(e) => setNow(e.target.value)} spellCheck={false} className={wide || value.length > 24 ? 'long' : undefined} onBlur={send} onKeyDown={(e) => { if (e.key === 'Enter') send(); }} />;
}

export function WidgetsPage({ act }: PageProps) {
  const [widgets, setWidgets] = useState<Widget[] | null>(null);
  const [open, setOpen] = useState('');
  const [removing, setRemoving] = useState('');
  const [question, setQuestion] = useState<Question | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);

  const load = useCallback(async () => {
    const r = await fetch('api/widgets', { headers: HEADERS, cache: 'no-store' });
    if (r.ok) setWidgets((await r.json()) as Widget[]);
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
      if (r.ok) setQuestion(a); else setError(a.error ?? '');
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const install = async (allow: boolean) => {
    const token = question!.token;
    setQuestion(null);
    setBusy(true);
    const done = (await act('widget-install', allow, token)) as { page?: string } | null;
    await load();
    // most widgets need to be told something first
    if (done?.page) setOpen(done.page);
    setBusy(false);
  };
  const change = async (w: Widget, name: string, value: unknown) => {
    setWidgets((all) => all!.map((x) => (x.page === w.page ? { ...x, settings: { ...x.settings, [name]: value } } : x)));
    await act('widget-set', { name, value }, w.page);
  };

  return (
    <>
      <h1>{t('Виджеты')}</h1>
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
          <div className="row-control answers">
            {question.files ? (
              <>
                <button type="button" className="primary" onClick={() => void install(false)}>{t('Установить без доступа к файлам')}</button>
                <button type="button" onClick={() => void install(true)}>{t('Установить и разрешить файлы')}</button>
              </>
            ) : <button type="button" className="primary" onClick={() => void install(false)}>{t('Установить')}</button>}
            <button type="button" onClick={() => setQuestion(null)}>{t('Отмена')}</button>
          </div>
        </Card>
      )}
      {widgets?.length === 0 && !question && <p className="note">{t('Пока ни одного виджета.')}</p>}
      {widgets?.map((w) => (
        <Card key={w.page}>
          <Row label={w.title} hint={t(w.enabled ? 'Страница на планшете' : 'Спрятан')}>
            <button type="button" aria-expanded={open === w.page} onClick={() => setOpen(open === w.page ? '' : w.page)}>{t('Настроить')}</button>
            <input type="checkbox" role="switch" className="switch" aria-label={t('Показывать на планшете')} checked={w.enabled}
              onChange={(e) => { const on = e.target.checked; setWidgets((all) => all!.map((x) => (x.page === w.page ? { ...x, enabled: on } : x))); void act('widget-show', on, w.page); }} />
          </Row>
          {w.old && <p className="error">{t('Установлен старой версией Tableston и может не работать. Добавьте его файл ещё раз, настройки останутся.')}</p>}
          {open === w.page && (
            <>
              <Settings widget={w} change={(n, v) => void change(w, n, v)} />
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
