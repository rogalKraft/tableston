import type { Theme } from './api';

/** Puts the colours of the chosen theme on the page and on the title bar of the window. */
let shown = '';
export function wear(t: Theme) {
  if (t.id === shown) return;
  shown = t.id;
  const root = document.documentElement;
  for (const [k, v] of Object.entries(t.colors)) root.style.setProperty(k === 'card' ? '--card-solid' : '--' + k, v);
  root.style.setProperty('--wall', `url("/tableston/wall-${t.id}.jpg")`);
  root.toggleAttribute('data-light', t.light);
  (window as { ipc?: { postMessage(m: string): void } }).ipc?.postMessage(t.colors.back);
}
