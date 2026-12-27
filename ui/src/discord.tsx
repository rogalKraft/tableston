import { useCallback, useEffect, useState } from 'react';
import type { Act } from './api';
import { Row, Toggle } from './parts';
import { t } from './text';

interface Discord {
  on: boolean;
  connected: boolean;
  user: string | null;
  id: string;
  /** whether there is one; the secret itself stays with the PC program */
  secret: boolean;
  control: boolean;
  chat: boolean;
  share: boolean;
  trouble: string;
  error: string;
}

const PORTAL = 'https://discord.com/developers/applications';
const REDIRECT = 'http://127.0.0.1';

/** What went wrong and what to do about it. The words come from bridge/src/discord.rs. */
const TROUBLE: Record<string, string> = {
  empty: 'Впишите Client ID и секрет.',
  id: 'Discord не знает приложения с таким Client ID. Скопируйте его ещё раз на странице OAuth2: это только цифры.',
  secret: 'Discord не принял секрет. Нажмите Reset Secret на странице OAuth2, вставьте новый и подключите ещё раз.',
  redirect: 'В приложении нет адреса http://127.0.0.1. Добавьте его в OAuth2 → Redirects первым в списке, нажмите Save Changes и подключите ещё раз.',
  asking: 'Discord на ПК спрашивает разрешение. Нажмите «Авторизовать» в его окне.',
  declined: 'Разрешения в Discord не было. Подключите ещё раз и нажмите «Авторизовать» в окне Discord.',
  refused: 'Discord отклонил вход. Входить может только хозяин приложения или тот, кто добавлен в App Testers.',
  away: 'Discord на этом ПК не запущен.',
  starting: 'Подключаюсь к Discord …',
};
const WAITING = ['asking', 'starting'];

/** The part of the widget's card that connects it: everything in one place, without the panel editor. */
export function DiscordSetup({ act }: { act: Act }) {
  const [now, setNow] = useState<Discord | null>(null);
  const [id, setId] = useState<string | null>(null);
  const [secret, setSecret] = useState('');
  const [busy, setBusy] = useState(false);
  const [wrong, setWrong] = useState('');
  const [copied, setCopied] = useState(false);
  const [anew, setAnew] = useState(false);

  const load = useCallback(async () => {
    try {
      const r = await fetch('api/discord', { headers: { 'X-Tableston': '1' }, cache: 'no-store' });
      if (r.ok) setNow((await r.json()) as Discord);
    } catch { /* the window says itself that Tableston is away */ }
  }, []);
  useEffect(() => {
    void load();
    const timer = setInterval(() => void load(), 2000);
    return () => clearInterval(timer);
  }, [load]);

  if (!now) return <p className="note">{t('Минуту …')}</p>;

  const connect = async () => {
    setBusy(true);
    setWrong('');
    try {
      const r = await fetch('api/do', { method: 'POST', headers: { 'X-Tableston': '1', 'Content-Type': 'application/json' }, body: JSON.stringify({ do: 'discord', key: 'connect', value: { id: id ?? now.id, secret } }) });
      if (r.ok) { setSecret(''); setAnew(false); } else setWrong(((await r.json()) as { error: string }).error);
    } catch (e) {
      setWrong(String(e));
    }
    await load();
    setBusy(false);
  };
  const allow = (key: 'control' | 'chat' | 'share') => (on: boolean) => {
    setNow({ ...now, [key]: on });
    void act('discord', on, key).then(load);
  };
  const say = (word: string, more = '') => (TROUBLE[word] ? t(TROUBLE[word]) : more || word);
  const setup = !now.on || !now.connected || anew;

  const message = wrong ? <p className="error" role="alert">{say(wrong)}</p>
        : now.on && !now.connected && now.trouble && !busy && <p className={WAITING.includes(now.trouble) ? 'status' : 'error'} role="status">{say(now.trouble, now.error)}</p>;

  return (
    <div className="discord">
      {now.connected && (
        <Row label={now.user ? `${t('Discord подключён')}: ${now.user}` : t('Discord подключён')}>
          <button type="button" onClick={() => setAnew(!anew)}>{t(anew ? 'Отмена' : 'Другое приложение')}</button>
          <button type="button" onClick={() => void act('discord', true, 'off').then(load)}>{t('Отключить')}</button>
        </Row>
      )}
      {setup && (
        <>
          <p className="note">{t('Discord пускает только программы, которые вы сами у него записали. Это делается один раз и бесплатно.')}</p>
          <ol className="steps">
            <li>
              {t('Откройте страницу приложений Discord, нажмите New Application и назовите приложение, например Tableston.')}
              <div className="row-control"><a className="button" href={PORTAL} target="_blank" rel="noreferrer">{t('Открыть страницу Discord')}</a></div>
            </li>
            <li>
              {t('Слева выберите OAuth2. В Redirects добавьте этот адрес и нажмите Save Changes.')}
              <div className="row-control"><code>{REDIRECT}</code><button type="button" onClick={() => void navigator.clipboard.writeText(REDIRECT).then(() => setCopied(true))}>{t(copied ? 'Скопировано' : 'Скопировать')}</button></div>
            </li>
            <li>
              {t('На той же странице скопируйте Client ID и Client Secret. Секрет появится после Reset Secret, показывают его один раз.')}
              <form className="keys" onSubmit={(e) => { e.preventDefault(); void connect(); }}>
                <label htmlFor="discord-id">Client ID</label>
                <input id="discord-id" type="text" inputMode="numeric" autoComplete="off" spellCheck={false} maxLength={40} value={id ?? now.id} onChange={(e) => setId(e.target.value.trim())} />
                <label htmlFor="discord-secret">Client Secret</label>
                <input id="discord-secret" type="password" autoComplete="off" maxLength={200} value={secret} placeholder={now.secret ? t('Сохранён') : ''} onChange={(e) => setSecret(e.target.value.trim())} />
                <button type="submit" className="primary" disabled={busy || !(id ?? now.id) || !(secret || now.secret)}>{t(busy ? 'Минуту …' : 'Подключить')}</button>
              </form>
              {message}
            </li>
            <li>{t('Discord на ПК спросит разрешение. Нажмите «Авторизовать».')}</li>
          </ol>
        </>
      )}
      {now.on && (
        <>
          <Toggle label={t('Управлять Discord с планшета')} hint={t('Микрофон, звук, вход в канал и выход, звуковая панель. Другие программы на этом ПК тоже смогут этим пользоваться.')} on={now.control} onChange={allow('control')} />
          <Toggle label={t('Показывать чат')} hint={t('Только чтение. Discord спросит разрешение ещё раз.')} on={now.chat} onChange={allow('chat')} />
          <Toggle label={t('Показ экрана')} hint={t('Начать и остановить с планшета. Нужно управление, Discord спросит разрешение ещё раз.')} on={now.share} disabled={!now.control && !now.share} onChange={allow('share')} />
        </>
      )}
    </div>
  );
}
