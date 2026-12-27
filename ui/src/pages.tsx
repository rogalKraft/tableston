import type { Act, Host, Mode, State, Tablet } from './api';
import { TestCard } from './test';
import { Card, Choice, Row, Slider, Toggle } from './parts';
import { t } from './text';

export interface PageProps { state: State; host: Host; act: Act }

const set = (act: Act, key: string) => (value: unknown) => void act('set', value, key);

// --- Home -----------------------------------------------------------------------------------

/** The tablet as it looks right now. Its parts can be clicked, like the buttons below it. */
function Drawing({ tablet, host, act }: { tablet: Tablet; host: Host; act: Act }) {
  const mode = tablet.mode ?? 'BOTH';
  const off = !tablet.via || host.paused;
  return (
    <div className={`tablet ${mode} ${off ? 'off' : ''}`}>
      <button type="button" className="pc" disabled={off} onClick={() => void act('mode', mode === 'MONITOR' ? 'BOTH' : 'MONITOR')}>
        <span>{t('экран ПК')}</span>
      </button>
      <button type="button" className="side" disabled={off} onClick={() => void act('mode', mode === 'PANEL' ? 'BOTH' : 'PANEL')}>
        <i /><i /><i /><span>{t('панель')}</span>
      </button>
    </div>
  );
}

function Steps({ host, tablet, act }: { host: Host; tablet: Tablet | null; act: Act }) {
  const cable = tablet?.cable ?? [];
  const waits = cable.includes('unauthorized');
  const asks = host.pending[0];
  // 1 debugging, 2 cable, 3 permission on the tablet, 4 confirmation here
  const at = asks ? 4 : waits ? 3 : cable.length ? 4 : 1;
  const step = (n: number, title: string, text: string) => (
    <li className={n < at ? 'done' : n === at || (at === 1 && n === 2) ? 'now' : ''}>
      <b>{t(title)}</b>
      <p>{t(text)}</p>
    </li>
  );
  return (
    <Card title={t('Подключите планшет')} note={t('В первый раз нужен кабель. Дальше хватит Wi-Fi.')}>
      <ol className="steps">
        {step(1, 'Включите отладку по USB', 'На планшете: Настройки → Сведения о планшете → Сведения о ПО, 7 раз нажать «Номер сборки». Затем Параметры разработчика → «Отладка по USB».')}
        {step(2, 'Подключите кабель', 'Tableston увидит планшет сам.')}
        {step(3, 'Разрешите отладку на планшете', 'Отметьте «Всегда разрешать с этого компьютера».')}
        {step(4, 'Подтвердите планшет здесь', 'На него установится приложение Tableston.')}
      </ol>
      {asks ? <Pending host={host} act={act} /> : <p className="status" role="status">{host.status}</p>}
    </Card>
  );
}

function Pending({ host, act }: { host: Host; act: Act }) {
  return host.pending.map((p) => (
    <Row key={p.serial} label={p.name} hint={t('Новый планшет')}>
      <button type="button" className="primary" onClick={() => void act('device', true, p.serial)}>{t('Использовать как экран')}</button>
      <button type="button" onClick={() => void act('device', false, p.serial)}>{t('Не использовать')}</button>
    </Row>
  ));
}

export function Home({ state, host, act }: PageProps) {
  const { tablet } = state;
  if (!tablet?.paired) return <Steps host={host} tablet={tablet} act={act} />;
  const link = host.paused ? 'выключен' : tablet.via === 'usb' ? 'подключён по кабелю' : tablet.via === 'wifi' ? 'подключён по Wi-Fi' : tablet.elsewhere ? 'сейчас у другого ПК' : 'не на связи';
  const off = !tablet.via || host.paused;
  return (
    <>
      <header className="lead">
        <h1>{tablet.name || tablet.model || t('Планшет')}</h1>
        <p className={off ? '' : 'good'} role="status">{t(link)}</p>
      </header>
      {host.pending.length > 0 && <Card><Pending host={host} act={act} /></Card>}
      {host.remote && (
        <Card title={t('Экран занят удалённым рабочим столом')} note={t('Пока вы работаете по удалённому рабочему столу, планшет не может быть монитором. Панель работает.')}>
          <Row label={t('Передать экран планшету')} hint={t('Удалённый стол отключится, программы останутся открытыми. ПК останется разблокированным.')}>
            <button type="button" className="primary" disabled={off} onClick={() => void act('console')}>{t('Передать')}</button>
          </Row>
        </Card>
      )}
      <div className="stage">
        <Drawing tablet={tablet} host={host} act={act} />
        <Choice<Mode> label={t('Что показывает планшет')} value={tablet.via ? tablet.mode : null} disabled={off} onChange={(v) => void act('mode', v)}
          options={[['MONITOR', t('Монитор')], ['BOTH', t('Вместе')], ['PANEL', t('Панель')]]} />
        {tablet.elsewhere && !host.paused && <button type="button" className="primary" onClick={() => void act('take')}>{t('Забрать планшет сюда')}</button>}
        {!tablet.via && !tablet.elsewhere && !host.paused && <p className="note">{t('Планшет не на связи. Проверьте, что он включён и в той же сети Wi-Fi, или подключите кабель.')}</p>}
      </div>
      <Card>
        <Row label={t('Экран')} hint={t(host.screen === 'clone' ? 'Планшет повторяет экран ПК' : 'Планшет – ещё один экран для окон')}>
          <Choice label={t('Экран')} value={host.screen} disabled={off || !host.screen} onChange={(v) => void act('screen', v)} options={[['extend', t('Отдельный')], ['clone', t('Копия ПК')]]} />
        </Row>
        <SoundRow host={host} act={act} />
        <Row label={t('Диктовка')} hint={t(state.dictation.installed ? 'Говорите, текст появится там, где стоит курсор' : 'Говорите вместо того, чтобы печатать')}>
          {state.dictation.installed ? <button type="button" disabled={off} onClick={() => void act('dictate')}>{t('Начать или закончить')}</button>
            : <a className="button" href="#/dictation">{t('Включить')}</a>}
        </Row>
        <Row label={t('Планшет')}>
          {!host.connected && !host.paused && !host.remote && <button type="button" onClick={() => void act('show')}>{t('Показать на планшете')}</button>}
          <button type="button" onClick={() => void act('pause', !host.paused)}>{t(host.paused ? 'Включить планшет' : 'Выключить планшет')}</button>
        </Row>
      </Card>
    </>
  );
}

function SoundRow({ host, act }: { host: Host; act: Act }) {
  if (!host.sound && host.remote) return <Row label={t('Звук')} hint={t('Звук сейчас идёт через удалённый рабочий стол.')}>{null}</Row>;
  if (!host.sound) return <Row label={t('Звук')} hint={t('Нет виртуального динамика. Установите Tableston ещё раз и отметьте звук.')}>{null}</Row>;
  return (
    <Row label={t('Звук')} hint={t(host.sound === 'tablet' ? 'Звук Windows идёт на планшет' : 'Звук Windows идёт в обычные колонки')}>
      <Choice label={t('Звук')} value={host.sound} disabled={!host.settings.audio} onChange={(v) => void act('sound', v)} options={[['tablet', t('Планшет')], ['pc', t('Колонки ПК')]]} />
    </Row>
  );
}

// --- Tablet ---------------------------------------------------------------------------------

export function TabletPage({ host, act }: PageProps) {
  const s = host.settings;
  return (
    <>
      <h1>{t('Планшет')}</h1>
      <Card title={t('Картинка')}>
        <Row label={t('Качество')} hint={t('Максимум – для мощных ПК.')}>
          <Choice label={t('Качество')} value={s.quality} onChange={set(act, 'quality')} options={[['low', t('Экономное')], ['auto', t('Обычное')], ['high', t('Высокое')], ['max', t('Максимум')]]} />
        </Row>
        <Row label={t('Кодек')} hint={t('HEVC чётче, H.264 проще для слабых устройств. Не уверены – оставьте «Сам» или запустите проверку в разделе «Программа».')}>
          <Choice label={t('Кодек')} value={s.codec} onChange={set(act, 'codec')} options={[['auto', t('Сам')], ['hevc', 'HEVC'], ['avc', 'H.264']]} />
        </Row>
        <Slider label={t('Яркость')} value={s.brightness} min={5} max={100} step={5} unit=" %" onChange={set(act, 'brightness')} />
        <Toggle label={t('Неподвижная картинка без потерь')} hint={t('Точные цвета и чёткий текст, когда на экране ничего не движется.')} on={s.lossless_stills} onChange={set(act, 'lossless_stills')} />
        <Toggle label={t('Показатели поверх картинки')} hint={t('Кадры в секунду и задержка.')} on={s.stats} onChange={set(act, 'stats')} />
        <Toggle label={t('Гасить вместе с экраном ПК')} on={s.follow_pc_power} onChange={set(act, 'follow_pc_power')} />
        <Toggle label={t('«Не беспокоить», пока планшет – монитор')} on={s.dnd} onChange={set(act, 'dnd')} />
      </Card>
      <Card title={t('Касания и перо')}>
        <Toggle label={t('Управлять ПК с планшета')} on={s.input} onChange={set(act, 'input')} />
        <Toggle label={t('Управлять окнами администратора')} hint={t('Установщики, диспетчер задач и подобные окна. При включении Windows спросит разрешение. Защита слабее: другие программы на ПК могут попытаться этим воспользоваться.')} on={s.admin_input} disabled={!s.input} onChange={set(act, 'admin_input')} />
        <Row label={t('Нажим пера')}>
          <Choice label={t('Нажим пера')} value={s.pen_pressure} disabled={!s.input} onChange={set(act, 'pen_pressure')} options={[['soft', t('Мягкий')], ['linear', t('Обычный')], ['hard', t('Жёсткий')]]} />
        </Row>
        <Row label={t('Боковая кнопка пера')}>
          <Choice label={t('Боковая кнопка пера')} value={s.pen_button} disabled={!s.input} onChange={set(act, 'pen_button')} options={[['right_click', t('Правый щелчок')], ['eraser', t('Ластик')]]} />
        </Row>
      </Card>
      <Card title={t('Веб-камера')}>
        <Toggle label={t('Камера планшета как веб-камера')} hint={t('Работает, только пока ей пользуется программа.')} on={s.webcam} onChange={set(act, 'webcam')} />
        {s.webcam && host.cameras.length > 1 && (
          <Row label={t('Камера')}>
            <select aria-label={t('Камера')} value={s.camera ?? ''} onChange={(e) => set(act, 'camera')(e.target.value)}>
              {host.cameras.map((c) => <option key={c.id} value={c.id}>{c.label}</option>)}
            </select>
          </Row>
        )}
      </Card>
      {host.devices.length > 0 && (
        <Card title={t('Устройства')} note={t('Снятые с галочки планшеты Tableston не трогает.')}>
          {host.devices.filter((d) => !d.serial.includes('_adb-tls-')).map((d) => (
            <Toggle key={d.serial} label={d.name} on={d.use} onChange={(on) => void act('device', on, d.serial)} />
          ))}
        </Card>
      )}
      <button type="button" onClick={() => void act('windows', 'display')}>{t('Настройки экранов Windows')}</button>
    </>
  );
}

// --- Sound ----------------------------------------------------------------------------------

export function SoundPage({ host, act }: PageProps) {
  const s = host.settings;
  return (
    <>
      <h1>{t('Звук')}</h1>
      <Card title={t('Куда идёт звук')}>
        <SoundRow host={host} act={act} />
        <Toggle label={t('Передавать звук на планшет')} hint={t('Выключите, если звук на планшете не нужен совсем.')} on={s.audio} onChange={set(act, 'audio')} />
        <Toggle label={t('Кнопки громкости планшета')} hint={t('Меняют громкость планшета в Windows.')} on={s.volume_keys} disabled={!s.audio} onChange={set(act, 'volume_keys')} />
      </Card>
      <button type="button" onClick={() => void act('windows', 'sound')}>{t('Настройки звука Windows')}</button>
    </>
  );
}

// --- Panel ----------------------------------------------------------------------------------

export function PanelPage() {
  return <iframe className="editor" src="/" title={t('Редактор панели')} />;
}

const THEMES: Record<string, string> = { hearth: 'Камин', dusk: 'Сумерки', linen: 'Лён' };

// --- Program --------------------------------------------------------------------------------

export function ProgramPage({ state, host, act }: PageProps) {
  return (
    <>
      <h1>{t('Программа')}</h1>
      <Card>
        <Toggle label={t('Запускать вместе с Windows')} on={host.settings.autostart} onChange={set(act, 'autostart')} />
        <Toggle label={t('Возвращать экран планшету после удалённого стола')} hint={t('Когда вы отключитесь, планшет снова станет монитором. ПК останется разблокированным.')} on={host.settings.screen_after_remote} onChange={set(act, 'screen_after_remote')} />
        <Row label={t('Язык интерфейса')} hint={t('Окно, панель и планшет.')}>
          <select aria-label={t('Язык интерфейса')} value={state.language.chosen} onChange={(e) => void act('language', e.target.value)}>
            <option value="auto">{t('Как в Windows')}</option>
            <option value="ru">Русский</option>
            <option value="en">English</option>
          </select>
        </Row>
        <Row label={t('Папка настроек и журналов')}>
          <button type="button" onClick={() => void act('folder')}>{t('Открыть')}</button>
        </Row>
        <Row label={t('Версия')} hint={state.tablet?.app ? `${t('приложение на планшете')}: ${state.tablet.version || state.tablet.app}` : undefined}><span className="value">{host.version}</span></Row>
        {host.update && (
          <Row label={`${t('Вышла версия')} ${host.update}`} hint={t('Настройки останутся. Windows спросит разрешение на установку.')}>
            <button type="button" className="primary" onClick={() => void act('update', host.update)}>{t('Обновить')}</button>
          </Row>
        )}
        <Toggle label={t('Сообщать о новых версиях')} hint={t('Раз в день спрашивает GitHub. Без вашего согласия ничего не ставит.')} on={host.settings.update_check} onChange={set(act, 'update_check')} />
      </Card>
      <Card title={t('Оформление')} note={t('Одно на окно, панель и меню планшета.')}>
        <div className="themes" role="radiogroup" aria-label={t('Оформление')}>
          {state.theme.all.map((x) => (
            <label key={x.id}>
              <input type="radio" name="theme" checked={x.id === state.theme.now.id} onChange={() => void act('theme', x.id)} />
              <span className="room" style={{ backgroundImage: `url("/tableston/wall-${x.id}.jpg")`, ['--a' as string]: x.colors.accent }}><i style={{ background: x.colors.card }} /></span>
              <span>{t(THEMES[x.id] ?? x.id)}</span>
            </label>
          ))}
        </div>
      </Card>
      <TestCard state={state} host={host} act={act} />
      <Card title={t('О программе')} note={t('Свободная программа, лицензия GPL-3.0. Без гарантий.')}>
        <ul className="credits">
          <li>{t('Основана на')} <a href="https://github.com/samuelgoestomars2607/USBCD" target="_blank" rel="noreferrer">USBCD</a> © 2026 Samuel E. Ramirez, GPL-3.0</li>
          <li>{t('Панель')}: <a href="https://github.com/ersinkoc/phonebox" target="_blank" rel="noreferrer">PhoneBox</a> © Ersin KOÇ, MIT</li>
          <li>{t('Диктовка')}: <a href="https://github.com/anomalyco/hex" target="_blank" rel="noreferrer">Hex</a> © Christopher Langton, MIT</li>
          <li><a href="https://github.com/rogalKraft/tableston" target="_blank" rel="noreferrer">{t('Исходный код')}</a></li>
        </ul>
      </Card>
    </>
  );
}
