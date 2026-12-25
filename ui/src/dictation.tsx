import { useCallback, useEffect, useState } from 'react';
import type { PageProps } from './pages';
import { Card, Choice, Row, Toggle } from './parts';
import { t } from './text';

interface Model { id: string; name: string; size: string; languages: string[]; installed: boolean }
interface Dictation {
  installed: boolean;
  bundled: boolean;
  running?: boolean;
  recording?: boolean;
  job: 'engine' | 'model' | null;
  error: string;
  model?: { id: string; name: string; language: string; installed: boolean; preparing: unknown; bytes: number; error: string | null };
  models?: Model[];
  microphones?: string[];
  settings?: { microphone: string | null; shortcut_mode: 'hold' | 'toggle'; dictation_hotkey: string; sound_effects: boolean; clean_up_what_i_say: boolean; pause_browser_media: boolean };
}

const KEYS: [string, string][] = [['left-option', 'Левый Alt'], ['right-option', 'Правый Alt'], ['right-control', 'Правый Ctrl'], ['f8', 'F8'], ['f9', 'F9'], ['f10', 'F10']];
const names = new Intl.DisplayNames([document.documentElement.lang], { type: 'language' });
const language = (code: string) => {
  if (code === 'auto') return t('Определять самой');
  let n = code;
  try { n = names.of(code.replace('_', '-')) ?? code; } catch { /* not a code of the standard, show it as it is */ }
  return n[0].toUpperCase() + n.slice(1);
};
const megabytes = (size: string) => (/GB/.test(size) ? parseFloat(size) * 1000 : parseFloat(size));

function useDictation(act: PageProps['act']) {
  const [d, setD] = useState<Dictation | null>(null);
  const load = useCallback(async () => {
    try {
      const r = await fetch('api/dictation', { headers: { 'X-Tableston': '1' }, cache: 'no-store' });
      if (r.ok) setD((await r.json()) as Dictation);
    } catch { /* the window says that Tableston does not answer */ }
  }, []);
  useEffect(() => {
    void load();
    const timer = setInterval(() => { if (!document.hidden) void load(); }, 1500);
    return () => clearInterval(timer);
  }, [load]);
  const tell = async (key: string, value?: unknown) => { await act('dictation', value ?? null, key); await load(); };
  return { d, tell };
}

function Progress({ d }: { d: Dictation }) {
  const total = megabytes(d.models?.find((m) => m.id === d.model?.id)?.size ?? '');
  const now = (d.model?.bytes ?? 0) / 1e6;
  return (
    <div role="status">
      <p className="note">{t(d.job === 'engine' ? 'Устанавливаю распознавание речи …' : 'Загружаю модель …')} {d.job === 'model' && now > 0 && `${Math.round(now)}${total ? ` / ${Math.round(total)}` : ''} ${t('МБ')}`}</p>
      <progress max={total || 1} value={d.job === 'model' && total && now ? Math.min(now, total) : undefined} />
    </div>
  );
}

export function DictationPage({ host, act }: PageProps) {
  const { d, tell } = useDictation(act);
  const [sample, setSample] = useState('');
  if (!d) return <h1>{t('Диктовка')}</h1>;

  if (!d.installed) {
    return (
      <>
        <h1>{t('Диктовка')}</h1>
        <Card title={t('Говорите вместо того, чтобы печатать')} note={t('Речь распознаётся на этом ПК и никуда не отправляется. Работает с микрофоном ПК и с микрофоном планшета. Нужно около 600 МБ на диске.')}>
          {d.job ? <Progress d={d} /> : <button type="button" className="primary big" disabled={!d.bundled} onClick={() => void tell('install')}>{t('Включить диктовку')}</button>}
          {!d.bundled && <p className="note">{t('В этой копии Tableston нет диктовки. Установите Tableston ещё раз.')}</p>}
          {d.error && <p className="error" role="alert">{d.error}</p>}
        </Card>
      </>
    );
  }

  const s = d.settings;
  const lang = d.model?.language ?? 'ru';
  const fitting = (d.models ?? []).filter((m) => m.languages.includes(lang) || m.id === d.model?.id);
  const languages = [...new Set((d.models ?? []).flatMap((m) => m.languages))].filter((l) => l !== 'auto').sort((a, b) => language(a).localeCompare(language(b)));
  const ready = !!d.running && !!d.model?.installed && !d.job;
  const keys = s && !KEYS.some(([k]) => k === s.dictation_hotkey) ? [[s.dictation_hotkey, s.dictation_hotkey] as [string, string], ...KEYS] : KEYS;
  const pickLanguage = (l: string) => {
    const best = [d.model?.id, ...(d.models ?? []).filter((m) => m.installed).map((m) => m.id), l === 'ru' ? 'gigaam_v3' : 'parakeet_v3', ...(d.models ?? []).map((m) => m.id)];
    const id = best.find((b) => d.models?.find((m) => m.id === b)?.languages.includes(l));
    if (id) void tell('model', { id, language: l });
  };

  return (
    <>
      <h1>{t('Диктовка')}</h1>
      {(d.error || d.model?.error) && <p className="error" role="alert">{d.error || d.model?.error}</p>}
      <Card title={t('Проверить')} note={t('Нажмите «Говорить», скажите что-нибудь и нажмите «Готово».')}>
        {d.job && <Progress d={d} />}
        <textarea id="sample" rows={3} value={sample} placeholder={t('Текст появится здесь')} onChange={(e) => setSample(e.target.value)} />
        <div className="row-control">
          {/* the text goes where the cursor is, so the button must not take the focus */}
          <button type="button" className={d.recording ? 'primary' : ''} disabled={!ready} onMouseDown={(e) => e.preventDefault()}
            onClick={() => { document.getElementById('sample')?.focus(); void tell('toggle'); }}>{t(d.recording ? 'Готово' : 'Говорить')}</button>
          {d.recording && <button type="button" onMouseDown={(e) => e.preventDefault()} onClick={() => void tell('cancel')}>{t('Отменить запись')}</button>}
          {!d.running && <button type="button" className="primary" onClick={() => void tell('start')}>{t('Запустить')}</button>}
        </div>
      </Card>
      <Card title={t('Распознавание')}>
        <Row label={t('Язык')} labelFor="language">
          <select id="language" value={lang} disabled={!!d.job || !d.running} onChange={(e) => pickLanguage(e.target.value)}>
            {languages.map((l) => <option key={l} value={l}>{language(l)}</option>)}
          </select>
        </Row>
        <Row label={t('Модель')} hint={t('Новая модель сначала загрузится, это делается один раз.')} labelFor="model">
          <select id="model" value={d.model?.id ?? ''} disabled={!!d.job || !d.running} onChange={(e) => void tell('model', { id: e.target.value, language: lang })}>
            {fitting.map((m) => <option key={m.id} value={m.id}>{m.name}{m.installed ? '' : ` – ${m.size}`}</option>)}
          </select>
        </Row>
        {s && <Toggle label={t('Убирать оговорки')} hint={t('Повторы и слова-паразиты не попадут в текст.')} on={s.clean_up_what_i_say} onChange={(v) => void tell('clean_up_what_i_say', v)} />}
      </Card>
      {s && (
        <Card title={t('Клавиша и микрофон')}>
          <Row label={t('Клавиша')} labelFor="hotkey">
            <select id="hotkey" value={s.dictation_hotkey} onChange={(e) => void tell('dictation_hotkey', e.target.value)}>
              {keys.map(([k, n]) => <option key={k} value={k}>{t(n)}</option>)}
            </select>
          </Row>
          <Row label={t('Как нажимать')}>
            <Choice label={t('Как нажимать')} value={s.shortcut_mode} onChange={(v) => void tell('shortcut_mode', v)} options={[['hold', t('Держать, пока говорю')], ['toggle', t('Нажать и нажать')]]} />
          </Row>
          <Row label={t('Микрофон ПК')} labelFor="microphone">
            <select id="microphone" value={s.microphone ?? ''} onChange={(e) => void tell('microphone', e.target.value || null)}>
              <option value="">{t('Как в Windows')}</option>
              {[...new Set([...(d.microphones ?? []), ...(s.microphone ? [s.microphone] : [])])].map((m) => <option key={m} value={m}>{m}</option>)}
            </select>
          </Row>
          <Toggle label={t('Звук начала и конца')} on={s.sound_effects} onChange={(v) => void tell('sound_effects', v)} />
          <Toggle label={t('Останавливать видео, пока говорю')} on={s.pause_browser_media} onChange={(v) => void tell('pause_browser_media', v)} />
        </Card>
      )}
      <Card title={t('С планшета')} note={t('Проведите от правого края и нажмите «Диктовка». Запись идёт с микрофона планшета, текст появляется на ПК там, где стоит курсор.')}>
        <Toggle label={t('Запускать и закрывать вместе с Tableston')} on={host.settings.dictation} onChange={(v) => void act('set', v, 'dictation')} />
        <Row label={t('Словарь, правила и история')} hint={t('Открываются в окне Hex, на котором работает диктовка.')}>
          <button type="button" disabled={!d.running} onClick={() => void tell('window')}>{t('Открыть')}</button>
        </Row>
      </Card>
    </>
  );
}
