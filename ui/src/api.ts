import { useCallback, useEffect, useRef, useState } from 'react';
import { language, setPhone } from './text';
import { wear } from './theme';

export type Mode = 'PANEL' | 'MONITOR' | 'BOTH';

export type Quality = 'low' | 'auto' | 'high' | 'max';

export interface Settings {
  /** false: Windows gets no tablet monitor, the tablet is only the panel */
  monitor: boolean;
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
  webcam_height: 480 | 720 | 1080;
  webcam_fps: 15 | 24 | 30 | 60;
  webcam_quality: Quality;
  /** keep the frame rate in dim light */
  webcam_steady: boolean;
  /** percent */
  webcam_zoom: number;
  /** tenths of an exposure step */
  webcam_light: number;
  webcam_mirror: boolean;
  webcam_fill: boolean;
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

export type LoadKind = 'plain' | 'game' | 'scene' | '';

export interface LoadRun {
  situation: 'as-is' | 'still' | 'moving' | 'no-picture' | 'copy' | 'off' | 'again';
  /** our own scene: what holds it back, or that it is in a window */
  scene?: 'graphics' | 'window' | 'processor';
  /** percent: `pc` of all cores, `ours` and `others` of one core */
  pc: number; ours: number; mb: number; others: { name: string; cpu: number }[];
  /** null: could not be read */
  encode: number | null; gpu: number | null; gpu_all: number | null; frames: number | null; round_trip_ms: number | null;
  /** of the game, from RivaTuner, or of our scene; `low`: of the slowest hundredth */
  fps: number | null; low?: number;
}

export interface LoadReport {
  version: string; windows: string; kind: LoadKind; copy: boolean;
  pc: Report['pc'];
  /** how the picture was sent */
  stream: string;
  runs: LoadRun[];
}

export interface Host {
  load: { running: boolean; kind: LoadKind; step: number; of: number; error: string; report: LoadReport | null };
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
  /** `fps`: at 480, 720 and 1080 lines, 0 = unknown; `zoom`: the closest, percent */
  cameras: { id: string; label: string; fps: [number, number, number]; zoom: number; light: boolean }[];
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
  phone: boolean;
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
      setPhone(!!s.tablet?.paired && s.tablet.phone);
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
