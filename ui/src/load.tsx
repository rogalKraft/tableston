import { useState } from 'react';
import type { LoadReport, LoadRun, State } from './api';
import type { PageProps } from './pages';
import { Card, Row } from './parts';
import { ISSUES } from './test';
import { t } from './text';

const SITUATION: Record<LoadRun['situation'], string> = {
  'as-is': 'Как сейчас', still: 'Монитор, всё стоит', moving: 'Монитор, всё движется', 'no-picture': 'Без картинки', copy: 'Копия экрана ПК', off: 'Планшет выключен', again: 'Снова как сейчас',
};
const PLAIN: Record<LoadRun['situation'], string> = {
  'as-is': 'as it is', still: 'monitor, nothing moves', moving: 'monitor, everything moves', 'no-picture': 'no picture sent', copy: 'screen of the PC captured too', off: 'tablet off', again: 'as it is again',
};

type Scene = NonNullable<LoadRun['scene']>;
const SCENES: [Scene, string, string][] = [
  ['graphics', 'Упор в видеокарту', 'graphics is the limit'], ['window', 'То же в окне', 'graphics, in a window'], ['processor', 'Упор в процессор', 'processor is the limit'],
];

const mean = (v: (number | null)[]) => { const n = v.filter((x) => x !== null); return n.length ? n.reduce((a, b) => a + b, 0) / n.length : null; };

/** Percent of its frames the game loses to Tableston; null without a counter. */
export function lost(runs: LoadRun[]) {
  const off = mean(runs.filter((x) => x.situation === 'off').map((x) => x.fps));
  const on = mean(runs.filter((x) => x.situation === 'as-is' || x.situation === 'again').map((x) => x.fps));
  return off && on ? Math.round((1 - on / off) * 100) : null;
}

/** The same for one run of a scene. */
function lostIn(all: LoadRun[], r: LoadRun) {
  const off = all.find((x) => x.scene === r.scene && x.situation === 'off')?.fps;
  return off && r.fps !== null && r.situation !== 'off' ? Math.round((1 - r.fps / off) * 100) : null;
}

/** English and plain. The names of other programs are only in the text that is copied, never in the one for GitHub. */
function text(r: LoadReport, tablet: State['tablet'], names: boolean) {
  const n = (v: number | null) => (v === null ? '-' : String(v));
  return [
    `Load ${{ game: 'in a game', scene: 'with the test scene' }[r.kind as string] ?? 'without a game'}: Tableston ${r.version}, Windows build ${r.windows}`,
    `PC: ${r.pc.cpu}, ${r.pc.cores}/${r.pc.threads} cores/threads, ${r.pc.ram} GB, ${r.pc.gpus.join(' + ')}`,
    `Tablet: ${tablet?.model ?? '-'}, ${tablet?.via === 'usb' ? 'USB' : tablet?.via ? 'Wi-Fi' : '-'}, picture ${r.stream || '-'}${r.copy ? ', copy of the PC screen' : ''}`,
    '',
    '| Situation | Game fps | Slowest 1 % fps | PC % | Tableston, % of a core | Encoder % | Its graphics % | All graphics % | MB | Frames/s | Round trip ms |',
    '|---|---|---|---|---|---|---|---|---|---|---|',
    ...r.runs.map((x) => `| ${x.scene ? `${SCENES.find((s) => s[0] === x.scene)?.[2]}: ` : ''}${PLAIN[x.situation]} | ${n(x.fps)} | ${n(x.low ?? null)} | ${x.pc} | ${x.ours} | ${n(x.encode)} | ${n(x.gpu)} | ${n(x.gpu_all)} | ${x.mb} | ${n(x.frames)} | ${n(x.round_trip_ms)} |`),
    ...(names ? ['', 'Busiest other programs, % of a core:', ...r.runs.map((x) => `${PLAIN[x.situation]}: ${x.others.map((o) => `${o.name} ${o.cpu}`).join(', ') || '-'}`)] : []),
  ].join('\n');
}

export function LoadCard({ state, host, act }: PageProps) {
  const { running, kind, step, of, error, report } = host.load;
  const [copied, setCopied] = useState(false);
  const ready = host.connected && !host.test.running;
  const start = (what: 'plain' | 'game' | 'scene', label: string) => (
    <button type="button" disabled={!ready} onClick={() => { setCopied(false); void act('test-load', what); }}>{t(label)}</button>
  );
  const shared = report ? text(report, state.tablet, false) : '';
  const title = report ? `Load: ${report.pc.cpu}, ${report.pc.gpus.join(' + ')}` : '';
  const loss = report ? lost(report.runs) : null;
  const last = report?.runs.at(-1);
  return (
    <Card title={t('Нагрузка на ПК')} note={t('Сколько процессора и видеокарты берёт Tableston. Он сравнивает работу с картинкой, без неё и с выключенным планшетом, планшет на это время отключится и вернётся сам.')}>
      {error && <p className="error" role="alert">{error}</p>}
      {running ? (
        <p className="status" role="status"><b>{t('Идёт замер')}{step > 0 && ` ${step}/${of}`}.</b> {t(kind === 'scene' ? 'Около трёх минут на экране ПК будет тестовая сцена. Закрыть её раньше: Esc.' : kind !== 'game' ? 'Не трогайте ПК и планшет около полутора минут.' : step === 0 ? 'Вернитесь в игру: замер начнётся через 20 секунд.' : 'Оставайтесь в игре на одном месте.')}</p>
      ) : (
        <>
          <Row label={t('Обычный замер')} hint={ready ? t('Около полутора минут, закройте тяжёлые программы.') : t(host.connected ? 'Уже идёт другая проверка.' : 'Сначала подключите планшет.')}>{start('plain', 'Начать')}</Row>
          <Row label={t('Замер с тестовой сценой')} hint={t('Вместо игры: сколько FPS теряется из-за Tableston. Около трёх минут главный экран занят спокойными волнами, играть и работать в это время нельзя.')}>{start('scene', 'Начать')}</Row>
          <Row label={t('Замер в игре')} hint={t('Запустите игру, нажмите «Начать» и вернитесь в неё за 20 секунд. Стойте на одном месте около двух минут: число сигналов – номер шага. FPS запишется сам, если работает MSI Afterburner или RivaTuner, иначе запоминайте его на каждом шаге.')}>{start('game', 'Начать')}</Row>
        </>
      )}
      {report && !running && (
        <>
          {report.kind === 'game' && (
            <Row label={t('Потеря FPS')} hint={t(loss === null ? 'FPS не виден: MSI Afterburner или RivaTuner не запущен.' : 'Сколько кадров игра теряет из-за Tableston. Два-три процента – обычный разброс.')}>
              <span className="value">{loss === null ? '–' : `${Math.max(0, loss)} %`}</span>
            </Row>
          )}
          {report.kind === 'scene' ? SCENES.filter(([s]) => report.runs.some((r) => r.scene === s)).map(([s, title]) => (
            <table className="results" key={s}>
              <thead><tr><th>{t(title)}</th><th>FPS</th><th>{t('Худший 1 %')}</th><th>{t('Потеря')}</th></tr></thead>
              <tbody>
                {report.runs.filter((r) => r.scene === s).map((r) => {
                  const l = lostIn(report.runs, r);
                  return <tr key={r.situation}><td>{t(SITUATION[r.situation])}</td><td>{r.fps ?? '–'}</td><td>{r.low ?? '–'}</td><td>{l === null ? '' : `${Math.max(0, l)} %`}</td></tr>;
                })}
              </tbody>
            </table>
          )) : <table className="results">
            <thead><tr><th>{t('Когда')}</th>{report.kind === 'game' && <th>FPS</th>}<th>Tableston</th><th>{t('Кодировщик')}</th><th>{t('Весь ПК')}</th></tr></thead>
            <tbody>
              {report.runs.map((r) => (
                <tr key={r.situation}>
                  <td>{t(SITUATION[r.situation])}</td>
                  {report.kind === 'game' && <td>{r.fps ?? '–'}</td>}
                  <td>{r.ours} %</td>
                  <td>{r.encode === null ? '–' : `${r.encode} %`}</td>
                  <td>{r.pc} %</td>
                </tr>
              ))}
            </tbody>
          </table>}
          {last && last.others.length > 0 && (
            <Row label={t('Больше всего заняты другим')} hint={last.others.map((o) => `${o.name} ${o.cpu} %`).join(', ')}>{null}</Row>
          )}
          <p className="note">{t(report.kind === 'scene' ? 'Потеря – по сравнению с выключенным планшетом. Два-три процента – обычный разброс. «Копия экрана ПК» – как в режиме повтора.' : 'Tableston и другие программы – в процентах одного ядра, весь ПК – всех ядер вместе. Кодировщик – отдельная часть видеокарты.')}</p>
          <details><summary>{t('Посмотреть отчёт')}</summary><pre className="report">{text(report, state.tablet, true)}</pre></details>
          <Row label="" hint={t('Откроется страница GitHub с готовым текстом. Отчёт увидят все, названий ваших программ в нём нет. Они есть в скопированном отчёте.')}>
            <button type="button" onClick={() => void navigator.clipboard.writeText(text(report, state.tablet, true)).then(() => setCopied(true))}>{t(copied ? 'Скопировано' : 'Скопировать отчёт')}</button>
            <a className="button" target="_blank" rel="noreferrer" href={`${ISSUES}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(shared)}`}>{t('Отправить на GitHub')}</a>
          </Row>
        </>
      )}
    </Card>
  );
}
