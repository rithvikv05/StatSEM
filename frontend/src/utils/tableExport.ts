import ExcelJS from 'exceljs';
import { isDisplayedNumber } from './number-format';
import type { ReportSectionData } from './reportGenerator';

export interface ExtractedTableData {
  headers: string[];
  rows: string[][];
  title?: string;
}

/** Extract tables from one result panel, with nearby headings and clean cells. */
export function collectVisibleReportTables(container: Element | null, title: string, includeCollapsed = false): ReportSectionData[] {
  if (!container) return [];
  const heading = 'h1, h2, h3, h4, h5, .table-title, [data-table-title]';
  const tables = Array.from(container.querySelectorAll('table')).filter(table =>
    !table.closest('[hidden], [data-no-export="true"]') && (includeCollapsed || !table.closest('details:not([open])')));
  return tables.flatMap((table, index) => {
    const data = extractTableData(table);
    if (!data.headers.length || !data.rows.length) return [];
    let label = table.getAttribute('data-report-title') || table.caption?.textContent?.trim();
    for (let element: Element | null = table; !label && element && element !== container; element = element.parentElement) {
      if (element.matches('section, details')) label = element.querySelector(heading)?.textContent?.trim();
      const prev: Element | null = element.previousElementSibling;
      if (!label) label = (prev?.matches(heading) ? prev : prev?.querySelector(heading))?.textContent?.trim();
    }
    const note = [table.previousElementSibling, table.nextElementSibling]
      .find(element => element?.hasAttribute('data-report-note'))?.textContent?.trim();
    const headerRows = Array.from(table.tHead?.rows ?? []);
    return [{
      title: label || (tables.length === 1 ? title : `${title} ${index + 1}`),
      ...(note ? { subtitle: note } : {}),
      headers: data.headers,
      ...(headerRows.length > 1 ? { headerRows: headerRows.map(row => Array.from(row.cells)
        .filter(cell => !cell.matches('.no-export, [data-no-export="true"]'))
        .map(cell => ({ text: cleanCellText(cell), columns: cell.colSpan, rows: cell.rowSpan }))) } : {}),
      rows: data.rows,
    }];
  });
}

function expandRows(rows: HTMLTableRowElement[]): string[][] {
  const grid: string[][] = rows.map(() => []);
  rows.forEach((row, index) => {
    let column = 0;
    for (const cell of Array.from(row.cells)) {
      if (cell.matches('.no-export, [data-no-export="true"]')) continue;
      while (grid[index][column] !== undefined) column++;
      const text = cleanCellText(cell);
      const rowCount = cell.rowSpan || rows.length - index;
      for (let r = index; r < Math.min(rows.length, index + rowCount); r++) {
        for (let c = column; c < column + cell.colSpan; c++) grid[r][c] = text;
      }
      column += cell.colSpan;
    }
  });
  return grid;
}

/** Flatten grouped headings to one label per column and retain spanning body cells. */
export function extractTableData(table: HTMLTableElement | HTMLElement): ExtractedTableData {
  if (table instanceof HTMLTableElement) {
    const head = Array.from(table.tHead?.rows || []);
    const body = Array.from(table.rows).filter(row => !head.includes(row) && !row.matches('[data-no-export="true"]'));
    const labels = expandRows(head.length ? head : body.splice(0, 1));
    const rows = expandRows(body);
    const width = [...labels, ...rows].reduce((max, row) => Math.max(max, row.length), 0);
    const headers = Array.from({ length: width }, (_, column) => [...new Set(labels.map(row => row[column]).filter(Boolean))].join(' · '));
    return { headers, rows: rows.map(row => Array.from({ length: width }, (_, column) => row[column] || '')) };
  }
  const nested = table.querySelector('table');
  return nested ? extractTableData(nested) : { headers: [], rows: [] };
}

function cleanCellText(cell: Element): string {
  // Clone to avoid altering live DOM
  const clone = cell.cloneNode(true) as HTMLElement;
  // Remove interactive icons, copy buttons, etc.
  clone.querySelectorAll('button, svg, .construct-dot, [aria-hidden="true"], .no-export').forEach(el => el.remove());
  return (clone.textContent || '').replace(/\s+/g, ' ').trim();
}

/**
 * Formats table data into Tab-Separated Values (TSV) for spreadsheets (Excel, Google Sheets).
 */
export function formatTableAsTsv(data: ExtractedTableData, title?: string): string {
  const lines: string[] = [];
  if (title) {
    lines.push(title);
  }
  if (data.headers.length > 0) {
    lines.push(data.headers.map(escapeTsvCell).join('\t'));
  }
  for (const row of data.rows) {
    lines.push(row.map(escapeTsvCell).join('\t'));
  }
  return lines.join('\n');
}

function escapeTsvCell(val: string): string {
  if (val.includes('\t') || val.includes('\n')) {
    return `"${val.replace(/"/g, '""')}"`;
  }
  return val;
}

/**
 * Formats table data into clean HTML table string for rich-text paste (Word, Docs).
 */
export function formatTableAsHtml(data: ExtractedTableData, title?: string): string {
  let html = `<table style="border-collapse: collapse; width: 100%; font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, Helvetica, Arial, sans-serif; font-size: 13px; color: #1e293b;">`;
  if (title) {
    html = `<p style="font-weight: 600; font-size: 14px; margin-bottom: 6px; font-family: sans-serif; color: #0f172a;">${escapeHtml(title)}</p>` + html;
  }
  if (data.headers.length > 0) {
    html += `<thead><tr style="background-color: #f1f5f9; border-bottom: 2px solid #cbd5e1;">`;
    for (const h of data.headers) {
      html += `<th style="border: 1px solid #cbd5e1; padding: 8px 12px; text-align: left; font-weight: 600;">${escapeHtml(h)}</th>`;
    }
    html += `</tr></thead>`;
  }
  html += `<tbody>`;
  data.rows.forEach((row, i) => {
    const bg = i % 2 === 1 ? '#f8fafc' : '#ffffff';
    html += `<tr style="background-color: ${bg}; border-bottom: 1px solid #e2e8f0;">`;
    row.forEach((cell, ci) => {
      const align = ci === 0 && !isDisplayedNumber(cell) ? 'left' : 'center';
      html += `<td style="border: 1px solid #e2e8f0; padding: 6px 12px; text-align: ${align}; font-variant-numeric: tabular-nums;">${escapeHtml(cell)}</td>`;
    });
    html += `</tr>`;
  });
  html += `</tbody></table>`;
  return html;
}

export function escapeHtml(text: string): string {
  return text
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

/**
 * Copies a single table to clipboard with both HTML (for Word) and TSV (for Excel/Sheets).
 */
export async function copyTableToClipboard(
  tableElement: HTMLTableElement | HTMLElement | null,
  title?: string
): Promise<{ success: boolean; rowCount: number }> {
  if (!tableElement) return { success: false, rowCount: 0 };
  const data = extractTableData(tableElement);
  const tsv = formatTableAsTsv(data, title);
  const html = formatTableAsHtml(data, title);

  try {
    if (typeof ClipboardItem !== 'undefined' && navigator.clipboard && navigator.clipboard.write) {
      const textBlob = new Blob([tsv], { type: 'text/plain' });
      const htmlBlob = new Blob([html], { type: 'text/html' });
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/plain': textBlob,
          'text/html': htmlBlob,
        }),
      ]);
      return { success: true, rowCount: data.rows.length };
    }
  } catch (err) {
    console.warn('ClipboardItem write failed, falling back to writeText:', err);
  }

  try {
    await navigator.clipboard.writeText(tsv);
    return { success: true, rowCount: data.rows.length };
  } catch (err) {
    console.error('Copy to clipboard failed:', err);
    return { success: false, rowCount: 0 };
  }
}

/**
 * Copies all tables found inside a container (e.g. current results page).
 */
export async function copyAllTablesFromContainer(
  container: HTMLElement | null,
  pageTitle?: string
): Promise<{ success: boolean; tableCount: number; rowCount: number }> {
  if (!container) return { success: false, tableCount: 0, rowCount: 0 };

  const tables = collectVisibleReportTables(container, pageTitle || 'Table');
  if (tables.length === 0) return { success: false, tableCount: 0, rowCount: 0 };

  const tsvSections: string[] = [];
  const htmlSections: string[] = [];
  let totalRows = 0;

  if (pageTitle && tables.length > 1) {
    tsvSections.push(`=== ${pageTitle.toUpperCase()} ===\n`);
    htmlSections.push(`<h2 style="font-family: sans-serif; font-size: 18px; margin-bottom: 12px; color: #0f172a;">${escapeHtml(pageTitle)}</h2>`);
  }

  for (const table of tables) {
    totalRows += table.rows.length;
    tsvSections.push(formatTableAsTsv(table, table.title));
    htmlSections.push(formatTableAsHtml(table, table.title), '<br/>');
  }

  const fullTsv = tsvSections.join('\n\n');
  const fullHtml = htmlSections.join('\n');

  try {
    if (typeof ClipboardItem !== 'undefined' && navigator.clipboard && navigator.clipboard.write) {
      const textBlob = new Blob([fullTsv], { type: 'text/plain' });
      const htmlBlob = new Blob([fullHtml], { type: 'text/html' });
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/plain': textBlob,
          'text/html': htmlBlob,
        }),
      ]);
      return { success: true, tableCount: tables.length, rowCount: totalRows };
    }
  } catch (err) {
    console.warn('ClipboardItem write failed for all tables, falling back to writeText:', err);
  }

  try {
    await navigator.clipboard.writeText(fullTsv);
    return { success: true, tableCount: tables.length, rowCount: totalRows };
  } catch (err) {
    console.error('Copy all tables failed:', err);
    return { success: false, tableCount: 0, rowCount: 0 };
  }
}

/**
 * Exports a table as a CSV file download.
 */
export function exportTableToCsv(
  tableElement: HTMLTableElement | HTMLElement | null,
  filename: string
): void {
  if (!tableElement) return;
  const data = extractTableData(tableElement);
  const rows = [data.headers, ...data.rows];
  const csvContent = rows
    .map(row =>
      row
        .map(cell => {
          let txt = cell;
          if (txt.includes(',') || txt.includes('"') || txt.includes('\n')) {
            txt = `"${txt.replace(/"/g, '""')}"`;
          }
          return txt;
        })
        .join(',')
    )
    .join('\n');

  const blob = new Blob([csvContent], { type: 'text/csv;charset=utf-8;' });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename.endsWith('.csv') ? filename : `${filename}.csv`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

/**
 * Exports a table as an Excel (.xlsx) file download.
 */
export async function exportTableToExcel(
  tableElement: HTMLTableElement | HTMLElement | null,
  filename: string,
  sheetName: string = 'Results'
): Promise<void> {
  if (!tableElement) return;
  const data = extractTableData(tableElement);

  const workbook = new ExcelJS.Workbook();
  const sheet = workbook.addWorksheet(sheetName.slice(0, 31));

  if (data.headers.length > 0) {
    const headerRow = sheet.addRow(data.headers);
    headerRow.font = { bold: true, color: { argb: 'FFFFFFFF' } };
    headerRow.fill = {
      type: 'pattern',
      pattern: 'solid',
      fgColor: { argb: 'FF1E293B' },
    };
  }

  for (const row of data.rows) {
    sheet.addRow(row);
  }

  // Auto-fit column widths
  sheet.columns.forEach(column => {
    let maxLen = 12;
    if (column.values) {
      column.values.forEach(val => {
        if (val) {
          const len = String(val).length;
          if (len > maxLen) maxLen = Math.min(len + 3, 50);
        }
      });
    }
    column.width = maxLen;
  });

  const buffer = await workbook.xlsx.writeBuffer();
  const blob = new Blob([buffer], {
    type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename.endsWith('.xlsx') ? filename : `${filename}.xlsx`;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

