import { useCallback, useEffect, useRef, useState } from 'react';
import { language } from './text';
import { wear } from './theme';

export type Mode = 'PANEL' | 'MONITOR' | 'BOTH';

export type Quality = 'low' | 'auto' | 'high' | 'max';

export interface Settings {
  quality: Quality;
  codec: 'auto' | 'hevc' | 'avc';
  lossless_stills: boolean;
  brightness: number;
  input: boolean;
  /** touch, mouse and keys also reach windows with administrator rights */
  admin_input: boolean;
  pen_pressure: 'soft' | 'linear' | 'hard';
  pen_button: 'right_click' | 'eraser';
  stats: boolean;
  follow_pc_power: boolean;
  screen_after_remote: boolean;
  dnd: boolean;
  audio: boolean;
  volume_keys: boolean;
  webcam: boolean;
  camera: string | null;
  autostart: boolean;
  dictation: boolean;
  update_check: boolean;
}

export interface Run {
  codec: string; encoder: string; width: number; height: number; fps: number; quality: Quality; mbit: number;
  error?: string; max_fps?: number; sent_fps?: number; sent_mbit?: number; shown_fps?: number;
  decode_ms?: number; round_trip_ms?: number; round_trip_max_ms?: number; cpu?: number;
}

export interface Report {
  version: string; windows: string;
  pc: { cpu: string; cores: number; threads: number; ram: number; gpus: string[] };
  tablet: { model: string; app: number; width: number; height: number; hz: number };
  now: { codec: string; encoder: string; width: number; height: number; fps: number; cpu_colour: boolean };
  runs: Run[];
  best: { codec: string; encoder: string; width: number; height: number; quality: Quality; smooth: boolean } | null;
  /** from a touch to the changed picture, ms */
  presses?: { median: number; min: number; max: number; count: number; of: number };
}

export interface Host {
  test: { running: boolean; step: number; of: number; error: string; report: Report | null };
  version: string;
  /** a newer one that is out */
  update: string | null;
  status: string;
  connected: boolean;
  paused: boolean;
  /** the PC is used through a remote desktop, the tablet monitor is out of reach */
  remote: boolean;
  screen: 'extend' | 'clone' | null;
  sound: 'tablet' | 'pc' | null;
  pending: { serial: string; name: string }[];
  devices: { serial: string; name: string; use: boolean }[];
  cameras: { id: string; label: string }[];
  settings: Settings;
}

export interface Tablet {
  paired: boolean;
  via: 'usb' | 'wifi' | null;
  /** it is with another PC of the user */
  elsewhere: boolean;
  cable: string[];
  name: string;
  model: string;
  app: number;
  /** empty with old apps */
  version: string;
  mode: Mode | null;
}

export interface Theme { id: string; light: boolean; colors: Record<string, string> }

export interface State {
  theme: { now: Theme; all: Theme[] };
  language: { chosen: 'auto' | 'ru' | 'en'; now: 'ru' | 'en' };
  host: Host | null;
  tablet: Tablet | null;
  dictation: { installed: boolean };
}

export type Act = (what: string, value?: unknown, key?: string) => Promise<unknown>;

const HEADERS = { 'X-Tableston': '1' };

/** Asks again every 1.5 seconds while the window is visible. */
export function useTableston() {
  const [state, setState] = useState<State | null>(null);
  const [lost, setLost] = useState(false);
  const [error, setError] = useState('');
  // answers that were on their way before a click must not undo what the click shows
  const round = useRef(0);
  const known = useRef<State | null>(null);

  const load = useCallback(async () => {
    const mine = ++round.current;
    try {
      const r = await fetch('api/state', { headers: HEADERS, cache: 'no-store' });
      const s = (await r.json()) as State;
      if (mine !== round.current) return;
      // the page brings its language along
      if (s.language.now !== language) return location.reload();
      wear(s.theme.now);
      known.current = s;
      setState(s);
      setLost(!s.host);
    } catch {
      if (mine === round.current) setLost(true);
    }
  }, []);

  useEffect(() => {
    const tick = () => { if (!document.hidden) void load(); };
    tick();
    const timer = setInterval(tick, 1500);
    document.addEventListener('visibilitychange', tick);
    return () => { clearInterval(timer); document.removeEventListener('visibilitychange', tick); };
  }, [load]);

  const act: Act = useCallback(async (what, value, key) => {
    round.current++;
    let done: unknown = null;
    // show the new value at once, the next answer confirms it
    if (what === 'theme') {
      const now = known.current?.theme.all.find((x) => x.id === value);
      if (now) wear(now);
      setState((s) => (s && now ? { ...s, theme: { ...s.theme, now } } : s));
    }
    setState((s) => {
      if (!s?.host) return s;
      if (what === 'set' && key) return { ...s, host: { ...s.host, settings: { ...s.host.settings, [key]: value } } };
      if (what === 'screen' || what === 'sound') return { ...s, host: { ...s.host, [what]: value } };
      if (what === 'pause') return { ...s, host: { ...s.host, paused: value as boolean } };
      if (what === 'device') return { ...s, host: { ...s.host, pending: s.host.pending.filter((p) => p.serial !== key), devices: s.host.devices.map((d) => (d.serial === key ? { ...d, use: value as boolean } : d)) } };
      if (what === 'mode' && s.tablet) return { ...s, tablet: { ...s.tablet, mode: value as Mode } };
      return s;
    });
    try {
      const r = await fetch('api/do', { method: 'POST', headers: { ...HEADERS, 'Content-Type': 'application/json' }, body: JSON.stringify({ do: what, value, key }) });
      const answer = (await r.json()) as unknown;
      setError(r.ok ? '' : (answer as { error: string }).error);
      if (r.ok) done = answer;
    } catch {
      setLost(true);
    }
    // changes of screen and sound take Windows a moment
    setTimeout(load, 900);
    return done;
  }, [load]);

  return { state, lost, error, clearError: () => setError(''), act };
}
