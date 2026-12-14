import React, { useState } from 'react';
import { useStore } from '../store';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';

const inferenceSections = [
  ['bootstrap_paths', 'Structural paths', ['path']],
  ['bootstrap_loadings', 'Indicator loadings', ['loading']],
  ['bootstrap_weights', 'Indicator weights', ['weight']],
  ['bootstrap_total_effects', 'Overall effects', ['total_effect']],
  ['bootstrap_total_indirect', 'Combined indirect effects', ['total_indirect']],
  ['bootstrap_specific_indirect', 'Indirect effects by route', ['specific_indirect']],
  ['bootstrap_explained_variance', 'Explained variance', ['r2', 'r2_adj', 'f2']],
  ['bootstrap_measurement_quality', 'Reliability and validity', ['alpha', 'rho_a', 'cr', 'ave', 'htmt']],
  ['bootstrap_correlations', 'Construct correlations', ['construct_corr']],
  ['bootstrap_collinearity', 'Collinearity estimates', ['predictor_vif', 'indicator_vif']],
] as const;

const methods = [
  ['percentile', 'Percentile'],
  ['bias_corrected', 'Bias-corrected'],
  ['bca', 'BCa'],
  ['studentized', 'Studentized'],
] as const;

type Interval = [number | null, number | null] | null;
type Estimate = {
  from?: string; to?: string; from_name?: string; to_name?: string;
  construct?: string; construct_name?: string; indicator?: string; indicator_name?: string;
  original?: number; mean?: number; se?: number; standard_error?: number;
  t_stat?: number; t_statistic?: number; p_value?: number; n_samples?: number;
  inference_warning?: string;
  ci_low?: number; ci_lower?: number; ci_high?: number; ci_upper?: number;
  confidence_intervals?: Partial<Record<typeof methods[number][0], Interval>>;
};
type Histogram = { min: number; max: number; counts: number[] };
type BootstrapData = {
  parameters?: Record<string, Estimate>; parameter_summary?: Record<string, Estimate>;
  paths?: Estimate[]; loadings?: Estimate[]; outer_loadings?: Estimate[]; weights?: Estimate[];
  actual_samples?: number; n_boot?: number;
  samples_matrix?: (number | null)[][]; parameter_names?: string[];
  histograms?: Record<string, Histogram>;
  settings?: { ci_method?: string; significance_level?: number; tails?: string };
};
type BootstrapResults = {
  significance?: BootstrapData;
  bootstrap?: BootstrapData;
  effects_decomposition?: { specific_indirect?: { source?: string; target?: string; path_nodes?: string[] }[] };
};
const getBootstrap = (results?: BootstrapResults | null) => results?.significance ?? results?.bootstrap;

function reportedParameterFilter(results?: BootstrapResults | null) {
  const routes = results?.effects_decomposition?.specific_indirect;
  const indirect = routes?.map(route => [
    route.source ?? route.path_nodes?.[0], route.target ?? route.path_nodes?.at(-1),
  ]);
  const pairs = indirect?.every(([from, to]) => from != null && to != null)
    ? new Set(indirect.map(([from, to]) => `total_indirect:${from}->${to}`))
    : undefined;
  return (key: string) => !pairs || !key.startsWith('total_indirect:') || pairs.has(key);
}

export function bootstrapResultPages(results?: BootstrapResults | null): Array<[string, string]> {
  const data = getBootstrap(results);
  if (!data) return [];
  const reportable = reportedParameterFilter(results);
  const keys = Object.keys(data.parameter_summary ?? data.parameters ?? {}).filter(reportable);
  const pages: Array<[string, string]> = inferenceSections.filter(([id, , prefixes]) =>
    keys.some(key => prefixes.some(prefix => key.startsWith(prefix + ':'))) ||
      (id === 'bootstrap_paths' && data.paths?.length) ||
      (id === 'bootstrap_loadings' && (data.loadings?.length || data.outer_loadings?.length)) ||
      (id === 'bootstrap_weights' && data.weights?.length))
    .map(([id, title]) => [id, title]);
  if (Object.keys(data.histograms ?? {}).some(reportable)) pages.push(['bootstrap_distributions', 'Resample distributions']);
  if (data.samples_matrix?.length && data.parameter_names?.length) pages.push(['bootstrap_samples', 'Resample estimates']);
  return pages;
}

const metricLabels: Record<string, React.ReactNode> = {
  r2: <i>R²</i>, r2_adj: <>Adjusted <i>R²</i></>, f2: <i>f²</i>,
  alpha: <>Cronbach’s <i>α</i></>, rho_a: <><i>ρ</i><sub>A</sub></>,
  cr: <><i>ρ</i><sub>C</sub></>, ave: 'AVE', htmt: 'HTMT',
  construct_corr: <>Pearson <i>r</i></>, predictor_vif: 'Predictor VIF', indicator_vif: 'Indicator VIF',
};

type Name = (id: string) => string;
const keyParts = (key: string) => {
  const split = key.indexOf(':');
  return [key.slice(0, split), key.slice(split + 1)];
};

function parameterLabel(key: string, constructName: Name, indicatorName: Name, item?: Estimate, includeKind = false) {
  const [prefix, value] = keyParts(key);
  const ids = value.split(/\s*(<->|->)(?![^()]*\))\s*/);
  const names = ids.map((id, index) => {
    if (index % 2) return id === '<->' ? ' ↔ ' : ' → ';
    if (((prefix === 'weight' || prefix === 'loading') && index === 2) || (prefix === 'indicator_vif' && index === 0)) {
      return item?.indicator_name || indicatorName(id) || id;
    }
    if (prefix === 'path' && index === 0) return item?.from_name || constructName(id) || id;
    if (prefix === 'path' && index === 2) return item?.to_name || constructName(id) || id;
    return (index === 0 && item?.construct_name) || constructName(id) || id;
  }).join('');
  const kind = includeKind && inferenceSections.find(([, , prefixes]) => prefixes.some(entry => entry === prefix))?.[1];
  return kind ? `${kind} · ${names}` : names;
}

function ReplicateTable({ headers, rows, format, forExport }: {
  headers: string[]; rows: (number | null)[][]; format: (v: unknown) => string; forExport: boolean;
}) {
  const [page, setPage] = useState(0);
  const size = 50;
  const current = Math.min(page, Math.max(0, Math.floor((rows.length - 1) / size)));
  const first = forExport ? 0 : current * size;
  return <>
    <table className="scientific-table scientific-table--sticky-first">
      <thead><tr><th scope="col">Resample</th>{headers.map((header, i) => <th scope="col" key={i}>{header}</th>)}</tr></thead>
      <tbody>{rows.slice(first, forExport ? undefined : first + size).map((row, i) =>
        <tr key={i}><td>{first + i + 1}</td>{headers.map((_, j) => <td key={j}>{format(row[j])}</td>)}</tr>)}</tbody>
    </table>
    {!forExport && rows.length > size && <div className="results-table-view-switch">
      <button type="button" disabled={current === 0} onClick={() => setPage(current - 1)}>Previous</button>
      <span className="results-page-count">{first + 1}–{Math.min(first + size, rows.length)} of {rows.length}</span>
      <button type="button" disabled={first + size >= rows.length} onClick={() => setPage(current + 1)}>Next</button>
    </div>}
  </>;
}

function Distributions({ data, describe, format, forExport }: {
  data: Record<string, Histogram>; describe: (key: string) => string; format: (v: unknown) => string; forExport: boolean;
}) {
  const keys = Object.keys(data);
  const [selected, setSelected] = useState('');
  const active = keys.includes(selected) ? selected : keys[0];
  const histogram = data[active];
  const labels = (key: string) => data[key].counts.map((_, i, bins) => {
    const { min, max } = data[key];
    const edge = (step: number) => (1 - step / bins.length) * min + step / bins.length * max;
    return [format(edge(i)), format(edge(i + 1))];
  });
  return <>
    {!forExport && histogram && <>
      <label className="results-distribution-picker">Parameter
        <select value={active} onChange={event => setSelected(event.target.value)}>
          {keys.map(key => <option key={key} value={key}>{describe(key)}</option>)}
        </select>
      </label>
      <svg className="results-distribution-chart" viewBox="0 0 480 135" role="img" aria-label={`Resample distribution for ${describe(active)}`}>
        <path d="M1 134H479" stroke="var(--color-border-strong)" />
        {histogram.counts.map((count, i) => {
          const height = count / Math.max(...histogram.counts, 1) * 125;
          const width = 480 / histogram.counts.length;
          return <rect key={i} x={i * width + 1} y={134 - height} width={width - 2} height={height} fill="var(--color-accent)" />;
        })}
      </svg>
    </>}
    <table className="scientific-table">
      <thead><tr><th scope="col">Parameter</th><th scope="col">Bin lower edge</th><th scope="col">Bin upper edge</th><th scope="col">Frequency</th></tr></thead>
      <tbody>{(forExport ? keys : active ? [active] : []).flatMap(key => labels(key).map(([low, high], i) =>
        <tr key={`${key}:${i}`}><td>{describe(key)}</td><td>{low}</td><td>{high}</td><td>{data[key].counts[i]}</td></tr>))}</tbody>
    </table>
  </>;
}

export const BootstrapInference: React.FC<{
  results?: BootstrapResults | null;
  section: string;
  constructName: Name;
  indicatorName: Name;
  forExport?: boolean;
}> = ({ results, section, constructName, indicatorName, forExport = false }) => {
  const { settings } = useStore();
  const digits = normalizeDecimalDigits(settings.decimalDigits);
  const fmt = (v: unknown) => formatNumber(v, digits, settings.decimalSystem);
  const fmtP = (v: unknown) => formatPValue(v, digits, settings.decimalSystem);
  const data = getBootstrap(results);
  const describe = (key: string) => parameterLabel(key, constructName, indicatorName, undefined, true);
  const reportable = reportedParameterFilter(results);
  if (section === 'bootstrap_samples' && data?.samples_matrix && data.parameter_names) {
    return <ReplicateTable headers={data.parameter_names.map(describe)} rows={data.samples_matrix} format={fmt} forExport={forExport} />;
  }
  if (section === 'bootstrap_distributions' && data?.histograms) {
    const histograms = Object.fromEntries(Object.entries(data.histograms).filter(([key]) => reportable(key)));
    return <Distributions data={histograms} describe={describe} format={fmt} forExport={forExport} />;
  }
  const normalizedSection = section === 'bootstrap_significance' ? 'bootstrap_paths' : section;
  const prefixes = inferenceSections.find(([id]) => id === normalizedSection)?.[2] ?? [];
  const keyed: [string, Estimate][] = Object.entries(data?.parameter_summary ?? data?.parameters ?? {})
    .filter(([key]) => reportable(key) && prefixes.some(prefix => key.startsWith(prefix + ':')));
  const named = normalizedSection === 'bootstrap_paths' ? data?.paths :
    normalizedSection === 'bootstrap_loadings' ? data?.loadings ?? data?.outer_loadings :
    normalizedSection === 'bootstrap_weights' ? data?.weights : undefined;
  const namedRows: [string, Estimate][] = (named ?? []).map(row => {
    const key = normalizedSection === 'bootstrap_paths'
      ? `path:${row.from ?? row.from_name ?? ''}->${row.to ?? row.to_name ?? ''}`
      : `${prefixes[0]}:${row.construct ?? row.construct_name ?? ''}->${row.indicator ?? row.indicator_name ?? ''}`;
    return [key, row];
  });
  const namedKeys = new Set(namedRows.map(([key]) => key));
  const rows = [...namedRows, ...keyed.filter(([key]) => !namedKeys.has(key))];
  if (!rows.length) return <p className="results-empty-note">No resample estimates are available for this section.</p>;

  const selected = data?.settings?.ci_method;
  const interval = (row: Estimate, method: typeof methods[number][0]): Interval | undefined => {
    const saved = row.confidence_intervals?.[method];
    if (saved !== undefined) return saved;
    if (method === (selected ?? 'percentile')) return [row.ci_low ?? row.ci_lower ?? null, row.ci_high ?? row.ci_upper ?? null];
  };
  const visibleMethods = methods.filter(([method]) => rows.some(([, row]) => interval(row, method)?.some(value => value != null)));
  const alpha = data?.settings?.significance_level;
  const confidence = typeof alpha === 'number' ? 100 * (1 - (data?.settings?.tails === 'one' ? 2 : 1) * alpha) : null;
  const hasStatistic = rows.some(([, row]) => row.t_stat != null || row.t_statistic != null || row.p_value != null);
  const hasMetric = prefixes.some(prefix => metricLabels[prefix] != null);
  const showCounts = rows.some(([, row]) => row.n_samples != null && row.n_samples !== data?.actual_samples);
  const summaryColumns = ['Parameter', ...(hasMetric ? ['Measure'] : []),
    'Estimate', 'Resample mean', 'Standard error',
    ...(hasStatistic ? [<><i>t</i> statistic</>, <><i>p</i> value</>] : []),
    ...(showCounts ? ['Valid resamples'] : [])];
  const undefinedTests = rows.filter(([, row]) => row.inference_warning).length;
  return <>
    <table className="scientific-table">
      <thead>
        <tr>
          {summaryColumns.map((label, index) => <th key={index} scope="col" rowSpan={visibleMethods.length ? 2 : 1}>{label}</th>)}
          {visibleMethods.map(([method, label]) => <th key={method} scope="colgroup" colSpan={2}>{label}{confidence != null ? ` · ${Number(confidence.toFixed(6))}% CI` : ' interval'}</th>)}
        </tr>
        {visibleMethods.length > 0 && <tr className="table-column-subhead">
          {visibleMethods.map(([method], index) => <React.Fragment key={method}>
            <th scope="col">Lower</th>
            <th scope="col" className={index < visibleMethods.length - 1 ? 'table-column-divider' : undefined}>Upper</th>
          </React.Fragment>)}
        </tr>}
      </thead>
      <tbody>{rows.map(([key, row]) => <tr key={key}>
        <td>{parameterLabel(key, constructName, indicatorName, row)}</td>
        {hasMetric && <td>{metricLabels[keyParts(key)[0]]}</td>}
        <td>{fmt(row.original)}</td><td>{fmt(row.mean)}</td><td>{fmt(row.standard_error ?? row.se)}</td>
        {hasStatistic && <><td>{fmt(row.t_stat ?? row.t_statistic)}</td><td>{fmtP(row.p_value)}</td></>}
        {showCounts && <td>{row.n_samples?.toLocaleString() ?? data?.actual_samples?.toLocaleString() ?? '—'}</td>}
        {visibleMethods.map(([method]) => {
          const bounds = interval(row, method);
          return <React.Fragment key={method}><td>{fmt(bounds?.[0])}</td><td>{fmt(bounds?.[1])}</td></React.Fragment>;
        })}
      </tr>)}</tbody>
    </table>
    {((data?.actual_samples != null && data.n_boot != null && data.actual_samples < data.n_boot) || undefinedTests > 0) &&
      <p className="results-table-note" data-report-note>
        {data?.actual_samples != null && data.n_boot != null && data.actual_samples < data.n_boot
          ? `${data.actual_samples.toLocaleString()} of ${data.n_boot.toLocaleString()} resamples succeeded. ` : ''}
        {undefinedTests > 0 && `Near-zero resampling variation prevented testing for ${undefinedTests} ${undefinedTests === 1 ? 'estimate' : 'estimates'}.`}
      </p>}
  </>;
};
