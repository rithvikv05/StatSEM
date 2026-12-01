import React, { useSyncExternalStore } from 'react';
import { AppearanceNumber } from './ConnectionAppearance';
import { getCanvasZoom, setCanvasZoom, subscribeCanvasZoom } from '../utils/model-canvas';

export function CanvasZoomControl({ percent, onChange }: { percent: number; onChange: (value: number) => void }) {
  return <AppearanceNumber label="Zoom" hideLabel value={percent} min={10} max={300} step={10} suffix="%" onApply={onChange} />;
}

export function EditableCanvasZoom() {
  const percent = useSyncExternalStore(subscribeCanvasZoom, getCanvasZoom, () => 100);
  return <CanvasZoomControl percent={percent} onChange={setCanvasZoom} />;
}
