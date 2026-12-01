import React, { useEffect, useId, useRef, useState } from 'react';
import { ChevronDown, Download } from 'lucide-react';
import type { ResultExportFormat } from '../utils/resultExport';

type ExportScope = 'current' | 'all';
type ResultsExportMenuProps = {
  onExport: (scope: ExportScope, format: ResultExportFormat) => void;
  onExportSnapshotJson?: () => void;
};

const formats = [['csv', 'CSV'], ['excel', 'Excel'], ['html', 'HTML']] as const;
const scopes = [['current', 'Current section'], ['all', 'Export all']] as const;

export function ResultsExportMenu({ onExport, onExportSnapshotJson }: ResultsExportMenuProps) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const menuId = useId();

  useEffect(() => {
    if (!open) return;
    const dismissOutside = (event: PointerEvent) => {
      if (!container.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', dismissOutside);
    return () => document.removeEventListener('pointerdown', dismissOutside);
  }, [open]);

  const select = (action: () => void) => {
    setOpen(false);
    trigger.current?.focus();
    action();
  };

  return (
    <div className="subheader__dropdown-container" ref={container} onKeyDown={event => {
      if (open && event.key === 'Escape') {
        event.stopPropagation();
        setOpen(false);
        trigger.current?.focus();
      }
    }}>
      <button
        ref={trigger}
        type="button"
        className="results-tool-btn results-aligned-action results-table-action"
        aria-expanded={open}
        aria-haspopup="menu"
        aria-controls={open ? menuId : undefined}
        onClick={() => setOpen(value => !value)}
      >
        <Download size={13} aria-hidden="true" />
        <span>Export</span>
        <ChevronDown size={13} className="results-export-chevron" aria-hidden="true" />
      </button>
      {open && (
        <div id={menuId} className="subheader__dropdown-menu results-export-menu" role="menu" aria-label="Export results">
          {scopes.map(([scope, label]) => (
            <div key={scope} className="results-export-menu__group" role="group" aria-label={label}>
              <div className="results-export-menu__heading" aria-hidden="true">{label}</div>
              {formats.map(([format, title]) => (
                <button key={format} type="button" className="subheader__dropdown-item" role="menuitem"
                  onClick={() => select(() => onExport(scope, format))}>
                  {title}
                </button>
              ))}
              {scope === 'all' && onExportSnapshotJson && (
                <button type="button" className="subheader__dropdown-item" role="menuitem"
                  onClick={() => select(onExportSnapshotJson)}>
                  Snapshot as JSON
                </button>
              )}
            </div>
          ))}
          <div className="results-export-menu__group" role="group" aria-label="Report (PDF or Word)">
            <div className="results-export-menu__heading" aria-hidden="true">Report (PDF or Word)</div>
            <button type="button" className="subheader__dropdown-item" role="menuitem"
              onClick={() => select(() => onExport('current', 'report'))}>
              Current section report
            </button>
            <button type="button" className="subheader__dropdown-item" role="menuitem"
              onClick={() => select(() => onExport('all', 'report'))}>
              Full report
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
