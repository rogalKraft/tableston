import { useEffect, useId, useState, type ReactNode } from 'react';

export function Card({ title, note, children }: { title?: string; note?: string; children: ReactNode }) {
  return (
    <section className="card">
      {title && <h2>{title}</h2>}
      {note && <p className="note">{note}</p>}
      {children}
    </section>
  );
}

/** A line of a card: what it is on the left, how it is set on the right. */
export function Row({ label, hint, children, labelFor }: { label: string; hint?: string; children: ReactNode; labelFor?: string }) {
  return (
    <div className="row">
      <div className="row-text">
        {labelFor ? <label htmlFor={labelFor}>{label}</label> : <span>{label}</span>}
        {hint && <small>{hint}</small>}
      </div>
      <div className="row-control">{children}</div>
    </div>
  );
}

export function Toggle({ label, hint, on, disabled, onChange }: { label: string; hint?: string; on: boolean; disabled?: boolean; onChange: (on: boolean) => void }) {
  const id = useId();
  return (
    <Row label={label} hint={hint} labelFor={id}>
      <input id={id} type="checkbox" role="switch" className="switch" checked={on} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
    </Row>
  );
}

export function Choice<T extends string>({ label, value, options, disabled, onChange }: { label: string; value: T | null; options: [T, string][]; disabled?: boolean; onChange: (v: T) => void }) {
  const name = useId();
  return (
    <div className="choice" role="radiogroup" aria-label={label}>
      {options.map(([v, text]) => (
        <label key={v} className={v === value ? 'on' : ''}>
          <input type="radio" name={name} checked={v === value} disabled={disabled} onChange={() => onChange(v)} />
          {text}
        </label>
      ))}
    </div>
  );
}

/** Sends the value when the slider is let go, not on every step. */
export function Slider({ label, hint, value, min, max, step, unit = '', show = (v) => `${v}${unit}`, disabled, onChange }: { label: string; hint?: string; value: number; min: number; max: number; step: number; unit?: string; show?: (v: number) => string; disabled?: boolean; onChange: (v: number) => void }) {
  const id = useId();
  const [now, setNow] = useState(value);
  useEffect(() => setNow(value), [value]);
  const send = () => { if (now !== value) onChange(now); };
  return (
    <Row label={label} hint={hint} labelFor={id}>
      <input id={id} type="range" min={min} max={max} step={step} value={now} disabled={disabled} aria-valuetext={show(now)} onChange={(e) => setNow(Number(e.target.value))} onPointerUp={send} onKeyUp={send} onBlur={send}
        style={{ ['--at' as string]: `${((now - min) / (max - min)) * 100}%` }} />
      <output htmlFor={id}>{show(now)}</output>
    </Row>
  );
}

const PATHS: Record<string, ReactNode> = {
  home: <><path d="M4 11 12 4l8 7" /><path d="M6 10v9h12v-9" /></>,
  tablet: <><rect x="3" y="5" width="18" height="14" rx="2.5" /><path d="M15 5v14" /></>,
  sound: <><path d="M4 10v4h3l5 4V6L7 10z" /><path d="M16 9a4 4 0 0 1 0 6M18.5 6.5a8 8 0 0 1 0 11" /></>,
  dictation: <><rect x="9" y="3" width="6" height="11" rx="3" /><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21" /></>,
  panel: <><rect x="3" y="4" width="10" height="16" rx="2" /><rect x="16" y="4" width="5" height="7" rx="1.5" /><rect x="16" y="14" width="5" height="6" rx="1.5" /></>,
  widgets: <><rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" /><path d="M16.500 4v7M13 7.500h7M4 16.500h7" /></>,
  program: <><path d="M4 7h9M17 7h3M4 17h3M11 17h9" /><circle cx="15" cy="7" r="2" /><circle cx="9" cy="17" r="2" /></>,
};

export function Icon({ name }: { name: string }) {
  return <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="1.700" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{PATHS[name]}</svg>;
}
