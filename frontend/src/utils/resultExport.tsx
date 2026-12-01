import type { ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { collectVisibleReportTables } from './tableExport';
import type { ReportSectionData } from './reportGenerator';

export interface ExportResultPage {
  id: string;
  title: string;
  group: string;
  content: ReactNode;
}

function uniqueSections(sections: ReportSectionData[]): ReportSectionData[] {
  const seen = new Set<string>();
  return sections.map(section => {
    let title = section.title;
    for (let suffix = 2; seen.has(title); suffix++) title = `${section.title} (${suffix})`;
    seen.add(title);
    return { ...section, title };
  });
}

export function currentResultSections(container: HTMLElement | null, title: string): ReportSectionData[] {
  return uniqueSections(collectVisibleReportTables(container, title).map(table => ({ ...table, group: title })));
}

/** Render the result panels with the current display settings, without changing tabs. */
export function allResultSections(pages: ExportResultPage[]): ReportSectionData[] {
  if (!pages.length) return [];
  const holder = document.createElement('div');
  let renderError: unknown;
  const root = createRoot(holder, { onUncaughtError: error => { renderError = error; } });
  try {
    flushSync(() => root.render(<>{pages.map(page =>
      <div key={page.id} data-export-page="true">{page.content}</div>)}</>));
    if (renderError) throw renderError;
    return uniqueSections(Array.from(holder.querySelectorAll('[data-export-page]')).flatMap((panel, index) => {
      const page = pages[index];
      return collectVisibleReportTables(panel, page.title, true).filter(table => page.id === 'current'
        || table.rows.some(row => (row.length > 1 ? row.slice(1) : row).some(cell => cell && !/^[—–-]+$/.test(cell))))
        .map(table => ({
          ...table,
          title: page.id.includes('__') && table.title !== page.title ? `${page.title} · ${table.title}` : table.title,
          group: page.group,
        }));
    }));
  } finally {
    root.unmount();
  }
}

export type ResultExportFormat = 'csv' | 'excel' | 'html' | 'report';
