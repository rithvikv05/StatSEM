import type { DataGroup } from '../mga/types';

export interface ParsedVariable {
  name: string;
  missingCount: number;
  scaleType: 'Metric' | 'Ordinal' | 'Categorical';
  min: number;
  max: number;
  selected: boolean;
  type: 'numeric' | 'string';
  category: string;
}

export interface ParsedDataset {
  id?: string;
  filename: string;
  variables: ParsedVariable[];
  rows: any[][]; // array of arrays (rows)
  dataGroups?: DataGroup[];
}

function guessCategory(name: string): string {
  if (name.includes('_')) {
    return name.split('_')[0].toUpperCase();
  }
  return 'General';
}

export interface ProcessOptions {
  missingValueMarker?: string; // e.g. "-99"
  treatment?: 'none' | 'listwise' | 'mean';
}

function isMissingValue(val: any, markers: string[]): boolean {
  if (val === null || val === undefined || val === '') return true;
  const str = String(val).trim();
  if (str === '' || str.toLowerCase() === 'na' || str.toLowerCase() === 'nan' || str.toLowerCase() === 'null') {
    return true;
  }
  for (const m of markers) {
    if (str === m) return true;
    const numVal = Number(val);
    const numM = Number(m);
    if (!isNaN(numVal) && !isNaN(numM) && numVal === numM) {
      return true;
    }
  }
  return false;
}

export function processData(
  filename: string,
  headers: string[],
  rawRows: any[][],
  options?: ProcessOptions
): ParsedDataset {
  const markerList = (options?.missingValueMarker || '')
    .split(',')
    .map(s => s.trim())
    .filter(Boolean);

  // Filter out completely blank/empty rows (e.g. from trailing empty lines in CSV files)
  const nonBlankRawRows = (rawRows || []).filter(row => {
    if (!row || !Array.isArray(row)) return false;
    return row.some(cell => cell !== null && cell !== undefined && String(cell).trim() !== '');
  });

  // Step 1: Replace all designated missing values with null
  let processedRows: any[][] = nonBlankRawRows.map(row => {
    return headers.map((_, colIdx) => {
      const cell = row ? row[colIdx] : null;
      if (isMissingValue(cell, markerList)) {
        return null;
      }
      return cell;
    });
  });

  // Step 2: Apply Treatment
  if (options?.treatment === 'listwise') {
    processedRows = processedRows.filter(row => {
      return !row.some(val => val === null || val === undefined);
    });
  } else if (options?.treatment === 'mean') {
    // Compute mean for each numeric column
    const colMeans: (number | null)[] = headers.map((_, colIdx) => {
      let sum = 0;
      let count = 0;
      let allNumeric = true;

      for (let r = 0; r < processedRows.length; r++) {
        const val = processedRows[r][colIdx];
        if (val === null || val === undefined) continue;
        const num = Number(val);
        if (isNaN(num)) {
          allNumeric = false;
          break;
        }
        sum += num;
        count++;
      }

      if (allNumeric && count > 0) {
        return sum / count;
      }
      return null;
    });

    // Impute missing values with column mean
    processedRows = processedRows.map(row => {
      return row.map((val, colIdx) => {
        if ((val === null || val === undefined) && colMeans[colIdx] !== null) {
          return Math.round(colMeans[colIdx]! * 10000) / 10000;
        }
        return val;
      });
    });
  }

  // Step 3: Compute Variable Statistics
  const variables: ParsedVariable[] = headers.map((header, colIdx) => {
    let missingCount = 0;
    let min = Infinity;
    let max = -Infinity;
    let isString = false;
    const uniqueValues = new Set<any>();
    
    for (let r = 0; r < processedRows.length; r++) {
      const val = processedRows[r] ? processedRows[r][colIdx] : null;
      if (val === null || val === undefined || val === '') {
        missingCount++;
        continue;
      }
      
      const numVal = Number(val);
      if (isNaN(numVal) || (typeof val === 'string' && val.trim() === '')) {
        isString = true;
        uniqueValues.add(String(val).trim());
      } else {
        uniqueValues.add(numVal);
        if (numVal < min) min = numVal;
        if (numVal > max) max = numVal;
      }
    }
    
    let scaleType: 'Metric' | 'Ordinal' | 'Categorical' = 'Metric';
    if (isString) {
      scaleType = 'Categorical'; // Nominal (text / categorical)
    } else if (uniqueValues.size === 0) {
      scaleType = 'Metric';
    } else if (uniqueValues.size <= 2) {
      scaleType = 'Categorical'; // Nominal (binary, e.g. 0/1, yes/no)
    } else {
      const allIntegers = Array.from(uniqueValues).every(v => Number.isInteger(Number(v)));
      if (allIntegers && uniqueValues.size <= 7) {
        scaleType = 'Ordinal'; // Ordinal (Likert scale items, e.g. 1-5 or 1-7)
      } else {
        scaleType = 'Metric'; // Metric (continuous interval/ratio)
      }
    }
    
    return {
      name: header || `Var_${colIdx+1}`,
      missingCount,
      scaleType,
      min: min === Infinity ? 0 : min,
      max: max === -Infinity ? 0 : max,
      selected: true,
      type: isString ? 'string' : 'numeric',
      category: guessCategory(header || `Var_${colIdx+1}`)
    };
  });

  return {
    filename,
    variables,
    rows: processedRows
  };
}

/**
 * Lets the user pick a data file and imports it in the engine, which reads
 * CSV/TXT, Excel and SPSS files with size limits and saves the result into the
 * study. Returns null if the user cancels.
 */
export async function importDatasetFromDisk(projectPath: string): Promise<ParsedDataset | null> {
  const { open } = await import('@tauri-apps/plugin-dialog');
  const selected = await open({
    multiple: false,
    directory: false,
    title: 'Import Dataset',
    filters: [{ name: 'Data files', extensions: ['csv', 'txt', 'tsv', 'xlsx', 'xlsm', 'xls', 'xlsb', 'ods', 'sav', 'zsav'] }],
  });
  if (!selected || typeof selected !== 'string') return null;
  const { api } = await import('./api');
  const res = await api.importDatasetFile(projectPath, selected);
  if (res.error || !res.columns || !res.rows || !res.id) throw new Error(res.error || 'The file could not be imported');
  if (res.warnings?.length) alert(res.warnings.join('\n'));
  const parsed = processData(res.name || 'Imported data', res.columns, res.rows);
  parsed.id = res.id;
  return parsed;
}
