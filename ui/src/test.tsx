import { useState } from 'react';
import type { Quality, Report, Run } from './api';
import type { PageProps } from './pages';
import { Card, Row } from './parts';
import { t } from './text';

export const ISSUES = 'https://github.com/rogalKraft/tableston/issues/new';
const QUALITY: Record<Quality, string> = { low: 'Экономное', auto: 'Обычное', high: 'Высокое', max: 'Максимум' };
const name = (r: { codec: string; width: number; height: number }) => `${r.codec === 'hevc' ? 'HEVC' : 'H.264'} ${r.width}×${r.height}`;
const delay = (r: Run) => (r.round_trip_ms === undefined || r.decode_ms === undefined ? undefined : r.round_trip_ms / 2 + r.decode_ms);

/** The text that may be sent: English and plain, only models, versions and measurements. */
function text(r: Report, via: string | null) {
  const n = (v: number | undefined) => (v === undefined ? '-' : String(v));
  return [
    `Tableston ${r.version}, app ${r.tablet.app}, Windows build ${r.windows}`,
    `PC: ${r.pc.cpu}, ${r.pc.cores}/${r.pc.threads} cores/threads, ${r.pc.ram} GB, ${r.pc.gpus.join(' + ')}`,
    `Tablet: ${r.tablet.model}, ${r.tablet.width}x${r.tablet.height} @ ${r.tablet.hz} Hz, ${via === 'usb' ? 'USB' : 'Wi-Fi'}`,
    `In use: ${r.now.codec} by ${r.now.encoder}, ${r.now.width}x${r.now.height} @ ${r.now.fps}${r.now.cpu_colour ? ', colours by the processor' : ''}`,
    `Touch to picture: ${r.presses ? `${r.presses.median} ms (${r.presses.min}-${r.presses.max}, ${r.presses.count}/${r.presses.of})` : 'not measured'}`,
    `Proposal: ${r.best ? `${r.best.codec} by ${r.best.encoder}, ${r.best.width}x${r.best.height}, quality ${r.best.quality}${r.best.smooth ? '' : ', not smooth'}` : 'none'}`,
    '',
    '| Codec | Encoder | Size | Quality | Max fps | Sent | Shown | Decode ms | Round trip ms (max) | Mbit/s | CPU % | Error |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|',
    ...r.runs.map((x) => `| ${x.codec} | ${x.encoder} | ${x.width}x${x.height} | ${x.quality} | ${n(x.max_fps)} | ${n(x.sent_fps)} | ${n(x.shown_fps)} | ${n(x.decode_ms)} | ${n(x.round_trip_ms)} (${n(x.round_trip_max_ms)}) | ${n(x.sent_mbit)} | ${n(x.cpu)} | ${(x.error ?? '').replaceAll('|', '/')} |`),
  ].join('\n');
}

export function TestCard({ state, host, act }: PageProps) {
  const { running, step, of, error, report } = host.test;
  const [copied, setCopied] = useState(false);
  const [applied, setApplied] = useState(false);
  const ready = host.connected && host.settings.monitor && !host.load.running;
  const start = (label: string) => (
    <button type="button" disabled={!ready} onClick={() => { setCopied(false); setApplied(false); void act('test'); }}>{t(label)}</button>
  );
  const body = report ? text(report, state.tablet?.via ?? null) : '';
  const title = report ? `Test: ${report.pc.cpu}, ${report.tablet.model}` : '';
  return (
    <Card title={t('Проверка связки ПК и планшета')} note={t('Две-три минуты планшет показывает тестовую картинку, а Tableston пробует все кодеки, размеры и качество и предлагает лучшее. Результат остаётся на этом ПК, пока вы сами его не отправите.')}>
      {error && <p className="error" role="alert">{error}</p>}
      {running ? <p className="status" role="status"><b>{t('Идёт проверка')}{of > 0 && ` ${step}/${of}`}.</b> {t('Не трогайте планшет, картинка вернётся сама.')}</p>
        : !report && <Row label={ready ? '' : t(host.load.running ? 'Уже идёт другая проверка.' : host.connected ? 'Проверяется картинка монитора. Включите его в разделе «Планшет».' : 'Сначала подключите планшет.')}>{start('Начать проверку')}</Row>}
      {report && !running && (
        <>
          {report.best && (
            <Row label={`${t('Лучше всего')}: ${name(report.best)}`}
              hint={`${report.best.encoder === 'x264' ? t('процессор') : report.best.encoder}, ${t('Качество').toLowerCase()}: ${t(QUALITY[report.best.quality]).toLowerCase()}. ${t(report.best.smooth ? 'Самая чёткая картинка, которая идёт плавно.' : 'Плавно не получилось ни в одном варианте, этот ближе всех.')}`}>
              <button type="button" className="primary" disabled={applied} onClick={() => { setApplied(true); void act('test-apply'); }}>{t(applied ? 'Применено' : 'Применить')}</button>
            </Row>
          )}
          <table className="results">
            <thead><tr><th>{t('Кодек')}</th><th>{t('На планшете')}</th><th>{t('Предел ПК')}</th><th>{t('Задержка')}</th></tr></thead>
            <tbody>
              {report.runs.map((r) => (
                <tr key={r.encoder + name(r) + r.quality}>
                  <td>{name(r)}<small>{r.encoder === 'x264' ? t('процессор') : r.encoder}{r.quality !== 'auto' && `, ${t(QUALITY[r.quality]).toLowerCase()}`}</small></td>
                  {r.error ? <td colSpan={3}>{t('не работает')}<small>{r.error}</small></td> : (
                    <>
                      <td>{r.shown_fps ?? '–'} {t('кадр/с')}</td>
                      <td>{r.max_fps ?? '–'} {t('кадр/с')}</td>
                      <td>{delay(r)?.toFixed(0) ?? '–'} {t('мс')}</td>
                    </>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
          <Row label={t('От касания до картинки')} hint={t('Весь путь: касание, ПК, кодирование, планшет.')}>
            <span className="value">{report.presses ? `${report.presses.median.toFixed(0)} ${t('мс')} (${report.presses.min.toFixed(0)}–${report.presses.max.toFixed(0)})` : t('не измерено')}</span>
          </Row>
          <p className="note">{t('Задержка – путь до планшета и декодирование, без кодирования на ПК.')}</p>
          <details><summary>{t('Посмотреть отчёт')}</summary><pre className="report">{body}</pre></details>
          <Row label="" hint={t('Откроется страница GitHub с готовым текстом. Отчёт увидят все. В нём только модели, версии и замеры, без имён и адресов.')}>
            {start('Повторить')}
            <button type="button" onClick={() => void navigator.clipboard.writeText(body).then(() => setCopied(true))}>{t(copied ? 'Скопировано' : 'Скопировать отчёт')}</button>
            <a className="button" target="_blank" rel="noreferrer" href={`${ISSUES}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`}>{t('Отправить на GitHub')}</a>
          </Row>
        </>
      )}
    </Card>
  );
}
