import { useState, type ReactNode } from 'react';
import {
  AlignCenter, AlignJustify, AlignLeft, AlignRight, ArrowDownToLine, ArrowLeftToLine, ArrowRightToLine, ArrowUpToLine, Bold,
  AlignVerticalJustifyStart, AlignVerticalJustifyCenter, AlignVerticalJustifyEnd, CaseSensitive,
  Circle, Hexagon, Italic, Layers, List, Octagon, SlidersHorizontal,
  Strikethrough, Type, Underline,
} from 'lucide-react';
import { AppearanceColors, AppearancePopover, AppearanceNumber, ColorSwatch, OpacityGlyph, StrokePatterns } from './ConnectionAppearance';

export interface NodeStyle {
  id: string;
  isText: boolean;
  single: boolean;
  fill: string;
  stroke: string;
  color: string;
  opacity: number;
  strokeWidth: number;
  borderPattern: string;
  shape: string;
  fontSize: number;
  fontFamily: string;
  bold: boolean;
  italic: boolean;
  underline: boolean;
  strike: boolean;
  textCase: string;
  listStyle: string;
  letterSpacing: number;
  lineSpacing: number;
  textAlign: string;
  indicatorAlignment: string | null;
  canAlignIndicators: boolean;
  verticalAlign: string;
  textInside: boolean;
  canMoveInside: boolean;
  x: number;
  y: number;
}

export type NodeStyleChange = Partial<Omit<NodeStyle, 'id' | 'isText' | 'single' | 'canMoveInside' | 'indicatorAlignment' | 'canAlignIndicators'>> & {
  alignNodes?: string;
  layer?: 'front' | 'back';
};

const fonts = ['Inter', 'Arial', 'Georgia', 'JetBrains Mono', 'Roboto', 'Times New Roman'];
const alignments = [
  ['left', 'Left', <AlignLeft />], ['center', 'Centre', <AlignCenter />],
  ['right', 'Right', <AlignRight />], ['justify', 'Justify', <AlignJustify />],
] as const;
const verticalAnchors = [
  ['top', <AlignVerticalJustifyStart />], ['middle', <AlignVerticalJustifyCenter />], ['bottom', <AlignVerticalJustifyEnd />],
] as const;
const indicatorSides = [
  ['left', <ArrowLeftToLine />], ['top', <ArrowUpToLine />], ['right', <ArrowRightToLine />], ['bottom', <ArrowDownToLine />],
] as const;
const shapes = [
  ['circle', 'Circle', <Circle />],
  ['rounded', 'Rounded rectangle', <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" aria-hidden="true">
    <rect x="4" y="4" width="16" height="16" rx="5" strokeWidth="1.7" />
  </svg>],
  ['hexagon', 'Hexagon', <Hexagon />],
  ['octagon', 'Octagon', <Octagon />],
] as const;

export function NodeAppearance({ style, open, setOpen, onApply }: {
  style: NodeStyle; open: string | null; setOpen: (id: string | null) => void;
  onApply: (patch: NodeStyleChange) => void;
}) {
  const [groupAlignment, setGroupAlignment] = useState<string>();
  const textAlignment = alignments.findIndex(([id]) => id === style.textAlign);
  const nextTextAlignment = alignments[(textAlignment + 1) % alignments.length];
  const anchorIndex = verticalAnchors.findIndex(([id]) => id === style.verticalAlign);
  const nextAnchor = verticalAnchors[(anchorIndex + 1) % verticalAnchors.length];
  const indicatorAlignment = indicatorSides.findIndex(([id]) => id === (style.single ? style.indicatorAlignment : groupAlignment));
  const nextIndicatorAlignment = indicatorSides[(indicatorAlignment + 1) % indicatorSides.length];
  const panel = (id: string, label: string, icon: ReactNode, content: ReactNode, compact = false) => (
    <AppearancePopover key={id} label={label} icon={icon} open={open === id} compact={compact}
      onToggle={() => setOpen(open === id ? null : id)}>{content}</AppearancePopover>
  );
  const option = (label: string, active: boolean, apply: () => void, content: ReactNode = label) =>
    <button key={label} type="button" title={label} aria-label={label} aria-pressed={active}
      onClick={apply}>{content}</button>;
  const toggle = (field: 'bold' | 'italic' | 'underline' | 'strike', label: string, icon: ReactNode) =>
    <button key={field} type="button" className="tb-dropdown-btn appearance-popover__button" title={label}
      aria-label={label} aria-pressed={style[field]}
      onClick={e => { e.stopPropagation(); onApply({ [field]: !style[field] }); }}>{icon}</button>;
  const typography = <>
    <label className="appearance-field">Font family
      <select value={style.fontFamily} onChange={e => onApply({ fontFamily: e.target.value })}>
        {[...new Set([style.fontFamily, ...fonts])].map(font => <option key={font}>{font}</option>)}
      </select>
    </label>
    <AppearanceNumber label="Font size" value={style.fontSize} min={6} max={96} suffix="px" onApply={fontSize => onApply({ fontSize })} />
    <div className="appearance-choices" role="group" aria-label="Emphasis">
      {toggle('bold', 'Bold', <Bold />)}{toggle('italic', 'Italic', <Italic />)}{toggle('underline', 'Underline', <Underline />)}
      {style.isText
        ? toggle('strike', 'Strikethrough', <Strikethrough />)
        : <button type="button" disabled={!style.textInside && !style.canMoveInside}
            title={!style.textInside && !style.canMoveInside ? 'Move inside is unavailable while R² is displayed' : undefined}
            onClick={() => onApply({ textInside: !style.textInside })}>
            {style.textInside ? 'Move outside' : 'Move inside'}
          </button>}
    </div>
    {style.isText && <div className="appearance-field">Text case
      <div className="appearance-choices appearance-choices--case">{([
        ['original', 'Original', 'Original'], ['upper', 'Uppercase', 'UPPER'],
        ['lower', 'Lowercase', 'lower'], ['title', 'Title case', 'Title'],
      ] as const).map(([textCase, label, preview]) =>
        option(label, style.textCase === textCase, () => onApply({ textCase }), preview))}</div>
    </div>}
  </>;
  return <div className="appearance-toolbar" role="group" aria-label={style.isText ? 'Text box appearance' : 'Shape appearance'}>
    {style.isText ? <>
      {panel('node-font', 'Typography', <CaseSensitive />, typography)}
      {panel('node-text-color', 'Text colour', <ColorSwatch color={style.color} />, <AppearanceColors label="Text colour" value={style.color} onApply={color => onApply({ color })} />)}
      <button type="button" className="tb-dropdown-btn appearance-popover__button"
        aria-label="Cycle text alignment" title={`Text alignment: ${alignments[textAlignment]?.[1] ?? 'Centre'} · Next: ${nextTextAlignment[1]}`}
        onClick={() => { setOpen(null); onApply({ textAlign: nextTextAlignment[0] }); }}>
        {alignments[textAlignment]?.[2] ?? <AlignCenter />}
      </button>
      <button type="button" className="tb-dropdown-btn appearance-popover__button"
        aria-label="Cycle vertical anchor" title={`Anchor text at ${nextAnchor[0]}`}
        onClick={() => { setOpen(null); onApply({ verticalAlign: nextAnchor[0] }); }}>
        {verticalAnchors[anchorIndex]?.[1] ?? <AlignVerticalJustifyCenter />}
      </button>
      {panel('node-paragraph', 'Paragraph', <List />, <>
        <div className="appearance-field">List style
          <div className="appearance-choices">{([
            ['none', 'Plain'], ['bullet', 'Bullets'], ['number', 'Numbers'],
          ] as const).map(([listStyle, label]) => option(label, style.listStyle === listStyle, () => onApply({ listStyle })))}</div>
        </div>
        <AppearanceNumber label="Letter spacing" value={style.letterSpacing} min={-2} max={12} step={0.25} suffix="px"
          onApply={letterSpacing => onApply({ letterSpacing })} />
        <AppearanceNumber label="Line spacing" value={style.lineSpacing} min={0.8} max={3} step={0.05}
          onApply={lineSpacing => onApply({ lineSpacing })} />
      </>)}
    </> : <>
      {panel('node-shape', 'Shape', shapes.find(([id]) => id === style.shape)?.[2] ?? <Circle />,
        <div className="appearance-choices appearance-choices--shapes">{shapes.map(([shape, label, icon]) => option(label, style.shape === shape, () => onApply({ shape }), icon))}</div>)}
      {panel('node-font', 'Label typography', <Type />, <>{typography}
        <AppearanceColors label="Label colour" value={style.color} onApply={color => onApply({ color })} />
      </>)}
    </>}
    {style.canAlignIndicators && <button type="button" className="tb-dropdown-btn appearance-popover__button"
      aria-label={style.single ? 'Cycle indicator alignment' : 'Cycle selection alignment'}
      title={`Align ${style.single ? 'indicators' : 'selection'} ${nextIndicatorAlignment[0]}`}
      onClick={() => {
        setOpen(null);
        setGroupAlignment(nextIndicatorAlignment[0]);
        onApply({ alignNodes: nextIndicatorAlignment[0] });
      }}>
      {indicatorSides[indicatorAlignment]?.[1] ?? nextIndicatorAlignment[1]}
    </button>}
    {panel('node-fill', style.isText ? 'Box fill' : 'Fill colour', <ColorSwatch color={style.fill} />,
      <AppearanceColors label="Fill colour" value={style.fill} allowClear onApply={fill => onApply({ fill })} />)}
    {style.borderPattern !== 'none' && style.strokeWidth > 0 &&
      panel('node-border-color', 'Border colour', <ColorSwatch color={style.stroke} ring />,
        <AppearanceColors label="Border colour" value={style.stroke} onApply={stroke => onApply({ stroke })} />)}
    {panel('node-border', 'Border style', <SlidersHorizontal />, <>
      <StrokePatterns value={style.borderPattern} allowNone onApply={borderPattern => onApply({ borderPattern })} />
      {style.borderPattern !== 'none' && <AppearanceNumber label="Border weight" value={style.strokeWidth} min={0.5} max={20} step={0.5} suffix="px"
        onApply={strokeWidth => onApply({ strokeWidth })} />}
    </>)}
    {panel('node-opacity', 'Opacity', <OpacityGlyph />,
      <AppearanceNumber label="Opacity" hideLabel value={style.opacity} min={0} max={100} suffix="%" onApply={opacity => onApply({ opacity })} />, true)}
    {panel('node-position', 'Position', <Layers />, <div className="appearance-position">
      {style.single && (['x', 'y'] as const).map(axis =>
        <AppearanceNumber key={axis} label={`${axis.toUpperCase()} position`} caption={axis.toUpperCase()}
          value={Number(style[axis].toFixed(2))} min={-1e6} max={1e6} suffix="px"
          onApply={value => onApply({ [axis]: value })} />)}
      <div className="appearance-choices appearance-position__actions">
        <button type="button" onClick={() => onApply({ layer: 'front' })}>Bring to front</button>
        <button type="button" onClick={() => onApply({ layer: 'back' })}>Send to back</button>
      </div>
    </div>, true)}
  </div>;
}
