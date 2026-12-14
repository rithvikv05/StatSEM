import React, { useState } from 'react';
import { useStore } from '../store';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';

type Matrix = Record<string, Record<string, number | null>>;
type ModelData = {
  structural?: { path_coefficients?: Matrix };
  measurement?: { outer_loadings?: Matrix; construct_correlations?: Matrix };
  construct_correlations?: Matrix;
  measurement_assignments?: { construct: string; type: string; indicators: string[]; mode: string; weighting?: string }[];
  latent_variables?: { id: string; type?: string }[];
  indicator_columns?: string[];
  indicator_data_original?: number[][];
  indicator_standardization?: [number, number][];
  indicator_normality?: ({ statistic: number; p_value?: number; p_upper_bound?: number } | null)[];
  retained_rows?: number[];
  retained_case_indices?: number[];
  settings?: { weight_column?: string };
};
const sections = [
  ['construct_correlations', 'Construct associations'],
  ['structural_specification', 'Structural specification'],
  ['measurement_assignments', 'Indicator assignments'],
  ['indicator_observations', 'Model input values'],
  ['indicator_descriptives', 'Model input summary'],
  ['indicator_standardized', 'Standardized input values'],
] as const;

export const fullTableExportTabs = new Set(['indicator_observations', 'indicator_standardized', 'bootstrap_samples']);
const canStandardize = (results: ModelData) => Boolean(
  results.indicator_standardization?.length === results.indicator_columns?.length && results.indicator_standardization?.length
  || !results.settings?.weight_column,
);

export function modelDataResultPages(results?: ModelData | null): Array<[string, string]> {
  if (!results) return [];
  const available = [
    !!Object.keys(results.construct_correlations ?? results.measurement?.construct_correlations ?? {}).length,
    Object.values(results.structural?.path_coefficients ?? {}).some(row => Object.keys(row).length > 0),
    !!(results.measurement_assignments?.length || Object.keys(results.measurement?.outer_loadings ?? {}).length),
    !!(results.indicator_columns?.length && results.indicator_data_original?.length),
  ];
  return sections.filter((_, i) => i < 4 ? available[i] : available[3] && (i !== 5 || canStandardize(results)))
    .map(([id, title]) => [id, title]);
}

function DataTable({ headers, rows }: {
  headers: React.ReactNode[]; rows: readonly React.ReactNode[][];
}) {
  return <table className="scientific-table scientific-table--sticky-first">
    <thead><tr>{headers.map((header, i) => <th scope="col" key={i}>{header}</th>)}</tr></thead>
    <tbody>{rows.map((row, i) =>
      <tr key={i}>{row.map((cell, j) => <td key={j}>{cell}</td>)}</tr>)}</tbody>
  </table>;
}

export function ModelDataResults({ section, results, constructName, indicatorName, forExport = false }: {
  section: string; results: ModelData; constructName: (id: string) => string; indicatorName: (id: string) => string;
  forExport?: boolean;
}) {
  const { settings } = useStore();
  const [page, setPage] = useState(0);
  const digits = normalizeDecimalDigits(settings.decimalDigits);
  const fmt = (value: unknown) => formatNumber(value, digits, settings.decimalSystem);
  const fmtP = (value: unknown) => formatPValue(value, digits, settings.decimalSystem);
  if (section === 'construct_correlations') {
    const matrix = results.construct_correlations ?? results.measurement?.construct_correlations ?? {};
    const entries = Object.entries(matrix);
    const rows = entries.flatMap(([a, row], i) => entries.slice(i + 1).flatMap(([b, opposite]) => {
      const value = row[b] ?? opposite[a];
      return value == null ? [] : [[constructName(a), constructName(b), fmt(value)]];
    }));
    return rows.length ? <DataTable headers={['Construct', 'Paired construct', <>Correlation (<i>r</i>)</>]} rows={rows} />
      : <p className="results-empty-note">No construct pairs are available.</p>;
  }
  if (section === 'structural_specification') {
    const rows = Object.entries(results.structural?.path_coefficients ?? {}).flatMap(([to, predictors]) =>
      Object.keys(predictors).map(from => [constructName(from), constructName(to)]));
    return <DataTable headers={['Predictor', 'Outcome']} rows={rows} />;
  }
  if (section === 'measurement_assignments') {
    const assignments: NonNullable<ModelData['measurement_assignments']> = results.measurement_assignments ?? Object.entries(results.measurement?.outer_loadings ?? {}).map(([construct, values]) =>
      ({ construct, indicators: Object.keys(values), type: results.latent_variables?.find(item => item.id === construct)?.type ?? '', mode: '' }));
    const weighting: Record<string, string> = { estimated: 'Estimated', predefined: 'Predefined', sum_scores: 'Sum scores' };
    return <DataTable headers={['Construct', 'Indicator', 'Measurement', 'Outer mode', 'Weighting']}
      rows={assignments.flatMap(item => item.indicators.map(indicator => [
        constructName(item.construct), indicatorName(indicator) || indicator,
        item.type ? item.type[0].toUpperCase() + item.type.slice(1) : '—', item.mode || '—',
        item.weighting ? weighting[item.weighting] ?? item.weighting : '—',
      ]))} />;
  }

  const columns = results.indicator_columns ?? [];
  const raw = results.indicator_data_original ?? [];
  if (!columns.length || !raw.length) return <p className="results-empty-note">Model inputs were unavailable for this run.</p>;

  const describe = (j: number) => {
    let mean = 0, varianceSum = 0, min = Infinity, max = -Infinity, n = 0;
    for (const row of raw) {
      const value = row[j];
      if (!Number.isFinite(value)) continue;
      n++;
      const delta = value - mean;
      mean += delta / n;
      varianceSum += delta * (value - mean);
      min = Math.min(min, value);
      max = Math.max(max, value);
    }
    return { n, mean: n ? mean : null, varianceSum: Math.max(0, varianceSum), min, max };
  };
  if (section === 'indicator_descriptives') {
    const rows = columns.map((column, j) => {
      const { n, mean, varianceSum, min, max } = describe(j);
      const sorted = raw.map(row => row[j]).filter(Number.isFinite).sort((a, b) => a - b);
      const mid = Math.floor(n / 2);
      const median = n ? sorted[mid] / 2 + sorted[Math.floor((n - 1) / 2)] / 2 : null;
      const populationSD = Math.sqrt(varianceSum / n);
      let skew = 0, kurtosis = 0;
      if (mean !== null && populationSD > 0) {
        for (const value of sorted) {
          const z = (value - mean) / populationSD;
          skew += z ** 3;
          kurtosis += z ** 4;
        }
      }
      const normality = results.indicator_normality?.[j];
      const adjustedSkew = n > 2 && populationSD > 0 ? Math.sqrt(n * (n - 1)) / (n - 2) * skew / n : null;
      const adjustedKurtosis = n > 3 && populationSD > 0
        ? (n - 1) * ((n + 1) * (kurtosis / n - 3) + 6) / ((n - 2) * (n - 3)) : null;
      return [column, n.toLocaleString(), fmt(mean), fmt(median), fmt(populationSD), fmt(min), fmt(max),
        fmt(adjustedSkew), fmt(adjustedKurtosis), fmt(normality?.statistic),
        normality?.p_upper_bound != null ? `< ${fmtP(normality.p_upper_bound)}` : fmtP(normality?.p_value)];
    });
    return <>
      <DataTable headers={['Indicator', <i>N</i>, 'Mean', 'Median', 'Population SD', 'Minimum', 'Maximum',
        'Skewness', 'Excess kurtosis', 'Cramér–von Mises', <>Normality <i>p</i> value</>]} rows={rows} />
      <p className="results-table-note" data-report-note>Unweighted summaries after missing-data handling. Cramér–von Mises uses a fitted normal distribution and an approximate <i>p</i> value.</p>
    </>;
  }

  const standardized = section === 'indicator_standardized';
  if (standardized && !canStandardize(results)) return <p className="results-empty-note">Standardization metadata is unavailable for this weighted run.</p>;
  const moments = !standardized ? [] : results.indicator_standardization ?? columns.map((_, j): [number | null, number] => {
    const { n, mean, varianceSum } = describe(j);
    return [mean, n ? Math.sqrt(varianceSum / n) : 0];
  });
  const size = 50;
  const current = Math.min(page, Math.floor((raw.length - 1) / size));
  const first = forExport ? 0 : current * size;
  const end = forExport ? raw.length : Math.min(raw.length, first + size);
  const caseIndices = results.retained_case_indices?.length === raw.length ? results.retained_case_indices : results.retained_rows;
  const rows = raw.slice(first, end).map((row, i) => [
    (caseIndices?.[first + i] ?? first + i) + 1,
    ...columns.map((_, j) => {
      if (!standardized) return fmt(row[j]);
      const [mean, sd] = moments[j] ?? [];
      return fmt(mean != null && sd != null && sd > 0 && Number.isFinite(row[j]) ? (row[j] - mean) / sd : null);
    }),
  ]);
  return <>
    <DataTable headers={['Case', ...columns]} rows={rows} />
    <p className="results-table-note" data-report-note>Cases retained after missing-data handling.{standardized ? ' Values are scaled by the population standard deviation.' : ''}</p>
    {!forExport && raw.length > size && <div className="results-table-view-switch">
      <button type="button" disabled={current === 0} onClick={() => setPage(current - 1)}>Previous</button>
      <span className="results-page-count">{first + 1}–{end} of {raw.length}</span>
      <button type="button" disabled={end >= raw.length} onClick={() => setPage(current + 1)}>Next</button>
    </div>}
  </>;
}
