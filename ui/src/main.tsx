import { Component, StrictMode, useEffect, useState, type ComponentType, type ReactNode } from 'react';
import { createRoot } from 'react-dom/client';
import { useTableston } from './api';
import { DictationPage } from './dictation';
import { Home, PanelPage, ProgramPage, SoundPage, TabletPage, type PageProps } from './pages';
import { Icon } from './parts';
import { t } from './text';
import { WidgetsPage } from './widgets';
import './style.css';

const PAGES: [id: string, title: string, page: ComponentType<PageProps>][] = [
  ['home', 'Главная', Home],
  ['tablet', 'Планшет', TabletPage],
  ['sound', 'Звук', SoundPage],
  ['dictation', 'Диктовка', DictationPage],
  ['panel', 'Панель', PanelPage],
  ['widgets', 'Виджеты', WidgetsPage],
  ['program', 'Программа', ProgramPage],
];

const current = () => PAGES.find(([id]) => id === location.hash.slice(2))?.[0] ?? 'home';

/** A page that fails must not take the whole window with it. */
class Guard extends Component<{ children: ReactNode }, { failed: string }> {
  state = { failed: '' };
  static getDerivedStateFromError(e: unknown) { return { failed: String(e) }; }
  render() {
    return this.state.failed ? <p className="error" role="alert"><b>{t('Не получилось')}.</b> {this.state.failed}</p> : this.props.children;
  }
}

function App() {
  const { state, lost, error, clearError, act } = useTableston();
  const [id, setId] = useState(current);
  useEffect(() => {
    const change = () => { setId(current()); clearError(); };
    addEventListener('hashchange', change);
    return () => removeEventListener('hashchange', change);
  }, []);
  const Page = PAGES.find(([p]) => p === id)![2];
  return (
    <>
      <nav aria-label={t('Разделы')}>
        <div className="brand"><span className="sign" aria-hidden="true"><i /><i /><i /></span>Tableston</div>
        {PAGES.map(([p, title]) => (
          <a key={p} href={`#/${p}`} title={t(title)} aria-current={p === id ? 'page' : undefined}><Icon name={p} />{t(title)}</a>
        ))}
      </nav>
      <main className={`page-${id}`} key={id}>
        {error && <p className="error" role="alert"><b>{t('Не получилось')}.</b> {error}</p>}
        {state?.host && !lost ? <Guard><Page state={state} host={state.host} act={act} /></Guard>
          : lost && <div className="lost" role="status"><h1>{t('Tableston не отвечает')}</h1><p>{t('Программа закрыта или запускается. Окно оживёт само.')}</p></div>}
      </main>
    </>
  );
}

createRoot(document.getElementById('root')!).render(<StrictMode><App /></StrictMode>);
