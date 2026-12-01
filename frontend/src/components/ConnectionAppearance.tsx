import { useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Check, Minus, Plus, SlidersHorizontal } from 'lucide-react';
import { connectionHeads } from '../utils/connection-geometry';

const heads = [
  ['none', 'None'], ['open', 'Open arrow'], ['solid', 'Filled arrow'],
  ['ring', 'Open circle'], ['circle', 'Filled circle'], ['square-open', 'Open square'],
  ['square', 'Filled square'], ['diamond-open', 'Open diamond'], ['diamond', 'Filled diamond'], ['bar', 'Bar'],
] as const;

const patterns = [
  ['solid', 'Solid', ''], ['dashed', 'Dashed', '7 4'], ['short-dash', 'Short dash', '4 3'], ['dotted', 'Dotted', '0 4'],
] as const;

export interface ConnectionStyle {
  id?: string;
  startHead: string;
  endHead: string;
  strokeWidth: number;
  linePattern: string;
  shape?: string;
  opacity: number;
  color: string;
}

const defaults: ConnectionStyle = {
  startHead: 'none', endHead: 'solid', strokeWidth: 2, linePattern: 'solid',
  shape: 'straight', opacity: 100, color: '#0f172a',
};

function ArrowGlyph({ type, reverse = false }: { type: string; reverse?: boolean }) {
  const head = connectionHeads[type as keyof typeof connectionHeads];
  return <svg viewBox="0 0 36 20" fill="none" stroke="currentColor" strokeWidth={1.6} aria-hidden="true">
    <g transform={reverse ? 'translate(36 0) scale(-1 1)' : undefined}>
      {head ? <>
        <path d="M4 10h15" />
        <path d={head.d} transform="translate(19 10) scale(1.5)" fill={head.outlined ? 'none' : 'currentColor'}
          stroke={head.outlined ? 'currentColor' : 'none'} strokeWidth={1} strokeLinejoin="round" strokeLinecap="round" />
      </> : <><circle cx="18" cy="10" r="6" /><path d="m14 14 8-8" /></>}
    </g>
  </svg>;
}

function RouteGlyph({ curved }: { curved: boolean }) {
  return <svg viewBox="0 0 36 20" fill="none" stroke="currentColor" strokeWidth={1.6} aria-hidden="true">
    <path d={curved ? 'M5 15C5 -1 23 18 31 5' : 'M5 15 31 5'} />
    <circle cx="5" cy="15" r="2" fill="var(--color-bg-base)" /><circle cx="31" cy="5" r="2" fill="var(--color-bg-base)" />
  </svg>;
}

export function OpacityGlyph() {
  return <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true">
    <circle cx="12" cy="12" r="8" />
    <path d="M12 4a8 8 0 0 1 0 16Z" fill="currentColor" stroke="none" />
  </svg>;
}

export function AppearanceNumber({ label, value, min, max, step = 1, suffix, caption, hideLabel, onApply }: {
  label: string; value: number; min: number; max: number; step?: number; suffix?: string; caption?: string; hideLabel?: boolean; onApply: (value: number) => void;
}) {
  const [editing, setEditing] = useState(false);
  const field = useRef<HTMLInputElement>(null);
  const editButton = useRef<HTMLButtonElement>(null);
  const restoreFocus = useRef(false);

  useLayoutEffect(() => {
    if (editing) {
      field.current?.focus();
      field.current?.select();
    } else if (restoreFocus.current) {
      restoreFocus.current = false;
      editButton.current?.focus();
    }
  }, [editing]);

  const readValue = () => {
    const text = field.current?.value.trim();
    if (!text || !/^[+-]?(?:\d+(?:[.,]\d*)?|[.,]\d+)$/.test(text)) return value;
    return Number(text.replace(',', '.'));
  };
  const finish = (number: number, keepFocus = false) => {
    restoreFocus.current = keepFocus;
    setEditing(false);
    const next = Number.isFinite(number) ? Math.min(max, Math.max(min, Number(number.toFixed(6)))) : value;
    if (next !== value) onApply(next);
  };
  const display = suffix === '%' ? `${value}%` : suffix ? `${value} ${suffix}` : String(value);
  return <div className="appearance-setting">
    {!hideLabel && <span>{caption ?? label}</span>}
    <div className="hud-zoom appearance-number">
      <button type="button" className="hud-zoom__btn" aria-label={`Decrease ${label.toLowerCase()}`} disabled={!editing && value <= min}
        onMouseDown={e => e.preventDefault()} onClick={() => finish(readValue() - step)}><Minus size={13} /></button>
      {editing
        ? <input ref={field} className="appearance-number__value" type="text" inputMode="decimal" aria-label={label}
            defaultValue={value} onBlur={() => finish(readValue())}
            onKeyDown={e => {
              if (e.key === 'Enter' || e.key === 'Escape') {
                e.preventDefault();
                e.stopPropagation();
                finish(e.key === 'Escape' ? value : readValue(), true);
              }
            }} />
        : <button ref={editButton} type="button" className="hud-zoom__level appearance-number__value"
            aria-label={`Edit ${label.toLowerCase()}`} title="Click to enter a value" onClick={() => setEditing(true)}>{display}</button>}
      <button type="button" className="hud-zoom__btn" aria-label={`Increase ${label.toLowerCase()}`} disabled={!editing && value >= max}
        onMouseDown={e => e.preventDefault()} onClick={() => finish(readValue() + step)}><Plus size={13} /></button>
    </div>
  </div>;
}

export function AppearancePopover({ label, icon, open, onToggle, compact, children }: {
  label: string; icon: ReactNode; open: boolean; onToggle: () => void; compact?: boolean; children: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const element = panel.current;
    const canvas = element?.closest('.canvas-area');
    if (!open || !element || !canvas) return;
    const position = () => {
      const bounds = canvas.getBoundingClientRect();
      element.style.maxWidth = `${Math.max(1, bounds.width - 16)}px`;
      element.style.marginInlineEnd = '';
      element.style.maxHeight = `${Math.max(1, bounds.bottom - element.getBoundingClientRect().top - 8)}px`;
      const rectangle = element.getBoundingClientRect();
      const displacement = Math.max(bounds.left + 8 - rectangle.left, 0) + Math.min(bounds.right - 8 - rectangle.right, 0);
      element.style.marginInlineEnd = `${-displacement}px`;
    };
    position();
    const observer = new ResizeObserver(position);
    observer.observe(canvas);
    observer.observe(element);
    const toolbar = element.closest('.canvas-toolbar');
    if (toolbar) observer.observe(toolbar);
    return () => observer.disconnect();
  }, [open]);
  return <div className="appearance-popover">
    <button type="button" className="tb-dropdown-btn appearance-popover__button" aria-label={label} title={label}
      aria-expanded={open} onClick={e => { e.stopPropagation(); onToggle(); }}>{icon}</button>
    {open && <div ref={panel} className={`tb-dropdown-menu show appearance-popover__panel${compact ? ' appearance-popover__panel--compact' : ''}`} role="group" aria-label={label} onClick={e => e.stopPropagation()}>
      <span className="appearance-popover__title">{label}</span>
      {children}
    </div>}
  </div>;
}

const palette = ['#0f172a', '#64748b', '#ffffff', '#6b4ee6', '#2563eb', '#0d9488', '#d97706', '#dc2626'];

export function ColorSwatch({ color, ring = false }: { color: string; ring?: boolean }) {
  return <span aria-hidden="true" className={`appearance-color-dot${ring ? ' appearance-color-ring' : ''}`}
    data-clear={color === 'transparent' || color === 'none'}
    style={ring ? { color } : { backgroundColor: color === 'none' ? 'transparent' : color }} />;
}

const recentColoursKey = 'statsem.canvas.recent-colours';
const maxRecentColours = 5;
const isHexColour = (colour: unknown): colour is string => typeof colour === 'string' && /^#[\da-f]{6}$/i.test(colour);

export function AppearanceColors({ value, label, allowClear, onApply }: {
  value: string; label: string; allowClear?: boolean; onApply: (color: string) => void;
}) {
  const [recentColours, setRecentColours] = useState<string[]>(() => {
    try {
      const saved: unknown = JSON.parse(localStorage.getItem(recentColoursKey) || '[]');
      if (!Array.isArray(saved)) return [];
      const colours = saved.filter(isHexColour).map(colour => colour.toLowerCase());
      return [...new Set(colours.filter(colour => !palette.includes(colour)))].slice(0, maxRecentColours);
    } catch {
      return [];
    }
  });
  const selectColour = (colour: string) => {
    onApply(colour);
    if (!isHexColour(colour) || palette.includes(colour)) return;
    const next = [colour, ...recentColours.filter(previous => previous !== colour)].slice(0, maxRecentColours);
    setRecentColours(next);
    try {
      localStorage.setItem(recentColoursKey, JSON.stringify(next));
    } catch { /* Formatting also works with browser storage disabled. */ }
  };
  const swatch = (colour: string) => (
    <button key={colour} type="button" title={colour === 'transparent' ? 'Transparent' : colour}
      aria-label={colour === 'transparent' ? 'Transparent' : `${label} ${colour}`}
      aria-pressed={value.toLowerCase() === colour} onClick={() => selectColour(colour)}>
      <ColorSwatch color={colour} />
    </button>
  );
  return <div className="appearance-colors">
    {allowClear && swatch('transparent')}
    {palette.map(swatch)}
    {[...recentColours].reverse().map(swatch)}
    <label className="appearance-new-colour" title="New colour">
      <Plus size={13} aria-hidden="true" />
      <input type="color" aria-label={`New ${label.toLowerCase()}`}
        value={isHexColour(value) ? value : '#6b4ee6'} onChange={e => selectColour(e.target.value)} />
    </label>
  </div>;
}

export function StrokePatterns({ value, allowNone, onApply }: {
  value: string; allowNone?: boolean; onApply: (value: string) => void;
}) {
  const options: readonly (readonly [string, string, string])[] = allowNone ? [['none', 'No border', ''], ...patterns] : patterns;
  return <div className="appearance-options">
    {options.map(([id, label, dash]) => <button key={id} type="button" className="tb-dropdown-item" aria-label={label}
      aria-pressed={value === id} onClick={() => onApply(id)}>
      {id === 'none' ? <ArrowGlyph type="none" /> : <svg viewBox="0 0 36 16" aria-hidden="true">
        <path d="M4 8h28" stroke="currentColor" strokeWidth="2" strokeDasharray={dash} strokeLinecap={id === 'dotted' ? 'round' : undefined} />
      </svg>}
      <span>{label}</span>
      {value === id && <Check className="appearance-option-check" size={13} />}
    </button>)}
  </div>;
}

export function ConnectionAppearance({ style, open, setOpen, onApply }: {
  style: ConnectionStyle | null; open: string | null; setOpen: (id: string | null) => void;
  onApply: (patch: Partial<ConnectionStyle>) => void;
}) {
  const current = style || defaults;
  const curved = current.shape === 'curved';
  const panel = (id: string, label: string, icon: ReactNode, content: ReactNode, compact = false) => (
    <AppearancePopover key={id} label={label} icon={icon} open={open === id} compact={compact}
      onToggle={() => setOpen(open === id ? null : id)}>{content}</AppearancePopover>
  );
  const chooseHead = (end: 'startHead' | 'endHead') => (
    <div className="appearance-heads">{heads.map(([type, label]) =>
      <button key={type} type="button" title={label} aria-label={label} aria-pressed={current[end] === type}
        onClick={() => { onApply({ [end]: type }); setOpen(null); }}><ArrowGlyph type={type} reverse={end === 'startHead'} /></button>)}</div>
  );
  return <div className="appearance-toolbar" role="group" aria-label="Connection appearance" key={current.id || 'selection'}>
    {panel('connection-color', 'Stroke colour', <ColorSwatch color={current.color} />,
      <AppearanceColors value={current.color} label="Stroke colour" onApply={color => onApply({ color })} />)}
    {panel('connection-stroke', 'Stroke', <SlidersHorizontal size={16} />,
      <><StrokePatterns value={current.linePattern} onApply={linePattern => onApply({ linePattern })} />
        <AppearanceNumber label="Thickness" value={current.strokeWidth} min={0.5} max={20} step={0.5} suffix="px" onApply={strokeWidth => onApply({ strokeWidth })} />
      </>)}
    {panel('connection-start', 'Start arrowhead', <ArrowGlyph type={current.startHead} reverse />, chooseHead('startHead'))}
    {panel('connection-end', 'End arrowhead', <ArrowGlyph type={current.endHead} />, chooseHead('endHead'))}
    <button type="button" className="tb-dropdown-btn appearance-popover__button" aria-label="Toggle curved connection"
      aria-pressed={curved} title={curved ? 'Make straight' : 'Make curved'}
      onClick={() => { setOpen(null); onApply({ shape: curved ? 'straight' : 'curved' }); }}>
      <RouteGlyph curved={curved} />
    </button>
    {panel('connection-opacity', 'Opacity', <OpacityGlyph />,
      <AppearanceNumber label="Opacity" hideLabel value={current.opacity} min={0} max={100} suffix="%" onApply={opacity => onApply({ opacity })} />, true)}
  </div>;
}
