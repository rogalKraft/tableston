import { useState } from 'react';
import type { LoadReport, LoadRun, State } from './api';
import type { PageProps } from './pages';
import { Card, Row } from './parts';
import { ISSUES } from './test';
import { t } from './text';

const SITUATION: Record<LoadRun['situation'], string> = {
  'as-is': 'Как сейчас', still: 'Монитор, всё стоит', moving: 'Монитор, всё движется', 'no-picture': 'Без картинки', off: 'Планшет выключен', again: 'Снова как сейчас',
};
const PLAIN: Record<LoadRun['situation'], string> = {
  'as-is': 'as it is', still: 'monitor, nothing moves', moving: 'monitor, everything moves', 'no-picture': 'no picture sent', off: 'tablet off', again: 'as it is again',
};

const mean = (v: (number | null)[]) => { const n = v.filter((x) => x !== null); return n.length ? n.reduce((a, b) => a + b, 0) / n.length : null; };

/** Percent of its frames the game loses to Tableston; null without a counter. */
export function lost(r: LoadReport) {
  const off = mean(r.runs.filter((x) => x.situation === 'off').map((x) => x.fps));
  const on = mean(r.runs.filter((x) => x.situation === 'as-is' || x.situation === 'again').map((x) => x.fps));
  return off && on ? Math.round((1 - on / off) * 100) : null;
}

/** English and plain. The names of other programs are only in the text that is copied, never in the one for GitHub. */
function text(r: LoadReport, tablet: State['tablet'], names: boolean) {
  const n = (v: number | null) => (v === null ? '-' : String(v));
  return [
    `Load ${r.game ? 'in a game' : 'without a game'}: Tableston ${r.version}, Windows build ${r.windows}`,
    `PC: ${r.pc.cpu}, ${r.pc.cores}/${r.pc.threads} cores/threads, ${r.pc.ram} GB, ${r.pc.gpus.join(' + ')}`,
    `Tablet: ${tablet?.model ?? '-'}, ${tablet?.via === 'usb' ? 'USB' : tablet?.via ? 'Wi-Fi' : '-'}, picture ${r.stream || '-'}${r.copy ? ', copy of the PC screen' : ''}`,
    '',
    '| Situation | Game fps | PC % | Tableston, % of a core | Encoder % | Its graphics % | All graphics % | MB | Frames/s | Round trip ms |',
    '|---|---|---|---|---|---|---|---|---|---|',
    ...r.runs.map((x) => `| ${PLAIN[x.situation]} | ${n(x.fps)} | ${x.pc} | ${x.ours} | ${n(x.encode)} | ${n(x.gpu)} | ${n(x.gpu_all)} | ${x.mb} | ${n(x.frames)} | ${n(x.round_trip_ms)} |`),
    ...(names ? ['', 'Busiest other programs, % of a core:', ...r.runs.map((x) => `${PLAIN[x.situation]}: ${x.others.map((o) => `${o.name} ${o.cpu}`).join(', ') || '-'}`)] : []),
  ].join('\n');
}

export function LoadCard({ state, host, act }: PageProps) {
  const { running, game, step, of, error, report } = host.load;
  const [copied, setCopied] = useState(false);
  const ready = host.connected && !host.test.running;
  const start = (what: 'plain' | 'game', label: string) => (
    <button type="button" disabled={!ready} onClick={() => { setCopied(false); void act('test-load', what); }}>{t(label)}</button>
  );
  const shared = report ? text(report, state.tablet, false) : '';
  const title = report ? `Load: ${report.pc.cpu}, ${report.pc.gpus.join(' + ')}` : '';
  const loss = report ? lost(report) : null;
  const last = report?.runs.at(-1);
  return (
    <Card title={t('Нагрузка на ПК')} note={t('Сколько процессора и видеокарты берёт Tableston. Он сравнивает работу с картинкой, без неё и с выключенным планшетом, планшет на это время отключится и вернётся сам.')}>
      {error && <p className="error" role="alert">{error}</p>}
      {running ? (
        <p className="status" role="status"><b>{t('Идёт замер')}{step > 0 && ` ${step}/${of}`}.</b> {t(!game ? 'Не трогайте ПК и планшет около полутора минут.' : step === 0 ? 'Вернитесь в игру: замер начнётся через 20 секунд.' : 'Оставайтесь в игре на одном месте.')}</p>
      ) : (
        <>
          <Row label={t('Обычный замер')} hint={ready ? t('Около полутора минут, закройте тяжёлые программы.') : t(host.connected ? 'Уже идёт другая проверка.' : 'Сначала подключите планшет.')}>{start('plain', 'Начать')}</Row>
          <Row label={t('Замер в игре')} hint={t('Запустите игру, нажмите «Начать» и вернитесь в неё за 20 секунд. Стойте на одном месте около двух минут: число сигналов – номер шага. FPS запишется сам, если работает MSI Afterburner или RivaTuner, иначе запоминайте его на каждом шаге.')}>{start('game', 'Начать')}</Row>
        </>
      )}
      {report && !running && (
        <>
          {report.game && (
            <Row label={t('Потеря FPS')} hint={t(loss === null ? 'FPS не виден: MSI Afterburner или RivaTuner не запущен.' : 'Сколько кадров игра теряет из-за Tableston. Два-три процента – обычный разброс.')}>
              <span className="value">{loss === null ? '–' : `${Math.max(0, loss)} %`}</span>
            </Row>
          )}
          <table className="results">
            <thead><tr><th>{t('Когда')}</th>{report.game && <th>FPS</th>}<th>Tableston</th><th>{t('Кодировщик')}</th><th>{t('Весь ПК')}</th></tr></thead>
            <tbody>
              {report.runs.map((r) => (
                <tr key={r.situation}>
                  <td>{t(SITUATION[r.situation])}</td>
                  {report.game && <td>{r.fps ?? '–'}</td>}
                  <td>{r.ours} %</td>
                  <td>{r.encode === null ? '–' : `${r.encode} %`}</td>
                  <td>{r.pc} %</td>
                </tr>
              ))}
            </tbody>
          </table>
          {last && last.others.length > 0 && (
            <Row label={t('Больше всего заняты другим')} hint={last.others.map((o) => `${o.name} ${o.cpu} %`).join(', ')}>{null}</Row>
          )}
          <p className="note">{t('Tableston и другие программы – в процентах одного ядра, весь ПК – всех ядер вместе. Кодировщик – отдельная часть видеокарты.')}</p>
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
