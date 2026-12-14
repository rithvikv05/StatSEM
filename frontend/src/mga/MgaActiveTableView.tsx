import React, { useMemo, useState } from 'react';
import { useStore } from '../store';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';
import type { MgaParamRow, MgaReport, PermutationParamRow, PermutationReport } from './types';
import { MicomPanel } from './MicomPanel';
import { RunDetails } from '../components/RunDetails';

interface MgaActiveTableViewProps {
  report: MgaReport | PermutationReport;
  activeTab: string;
}

type SubViewKey =
  | 'bootstrap_mga'
  | 'parametric'
  | 'welch'
  | 'confidence_intervals'
  | 'bootstrapping_results';

function getHenseler1Tailed(r: MgaParamRow): number {
  if (typeof r.henselerP1Tailed === 'number' && Number.isFinite(r.henselerP1Tailed)) {
    return r.henselerP1Tailed;
  }
  const pg = typeof r.henselerPGreater === 'number' && Number.isFinite(r.henselerPGreater) ? r.henselerPGreater : 0.5;
  return Math.min(1, Math.max(0, 1 - pg));
}

function getHenseler2Tailed(r: MgaParamRow): number {
  if (typeof r.henselerP2Tailed === 'number' && Number.isFinite(r.henselerP2Tailed)) {
    return r.henselerP2Tailed;
  }
  const p1 = getHenseler1Tailed(r);
  return Math.min(1, Math.max(0, 2 * Math.min(p1, 1 - p1)));
}

function getBootT(orig: number, se: number, stored?: number): number {
  if (typeof stored === 'number' && Number.isFinite(stored)) return Math.abs(stored);
  return Number.isFinite(se) && se > 1e-12 ? Math.abs(orig / se) : 0;
}

function splitRelation(parameter: string): { source: string; target: string } | null {
  const parts = parameter.split(/\s*(?:→|->|⇒)\s*/);
  if (parts.length !== 2 || !parts[0].trim() || !parts[1].trim()) return null;
  return { source: parts[0].trim(), target: parts[1].trim() };
}

export const MgaActiveTableView: React.FC<MgaActiveTableViewProps> = ({ report, activeTab }) => {
  const { settings } = useStore();
  const decimalSystem = settings.decimalSystem;
  const decimalDigits = normalizeDecimalDigits(settings.decimalDigits);
  const fmt = (v: unknown) => formatNumber(v, decimalDigits, decimalSystem);
  const fmtP = (v: unknown) => formatPValue(v, decimalDigits, decimalSystem);

  // Parse category and subView from activeTab (e.g. "path_coefficients__parametric")
  const [category, subViewRaw] = activeTab.includes('__')
    ? activeTab.split('__')
    : [activeTab, 'bootstrap_mga'];
  const subView: SubViewKey = (subViewRaw as SubViewKey) || 'bootstrap_mga';

  const isPermutation = report.reportType === 'permutation';
  const groupA = report.groupAName;
  const groupB = report.groupBName;
  const alpha = report.significanceLevel || 0.05;
  const oneTailed = report.testType === 'one-tailed';
  const [viewMode, setViewMode] = useState<'matrix' | 'list'>('list');

  // Extract relevant rows based on category
  const rows = useMemo(() => {
    if (isPermutation) {
      const pReport = report as PermutationReport;
      switch (category) {
        case 'path_coefficients':
          return pReport.pathCoefficients || [];
        case 'outer_loadings':
          return pReport.outerLoadings || [];
        case 'outer_weights':
          return pReport.outerWeights || [];
        default:
          return pReport.pathCoefficients || [];
      }
    } else {
      const mReport = report as MgaReport;
      switch (category) {
        case 'path_coefficients':
          return mReport.pathCoefficients || [];
        case 'total_effects':
          return mReport.totalEffects || [];
        case 'total_indirect_effects':
          return mReport.totalIndirectEffects || [];
        case 'specific_indirect_effects':
          return mReport.specificIndirectEffects || [];
        case 'outer_loadings':
          return mReport.outerLoadings || [];
        case 'outer_weights':
          return mReport.outerWeights || [];
        default:
          return mReport.pathCoefficients || [];
      }
    }
  }, [report, category, isPermutation]);

  const relationRows = useMemo(() => rows.flatMap((row: MgaParamRow | PermutationParamRow) => {
    const relation = splitRelation(row.parameter);
    if (!relation) return [];
    return [{
      ...relation,
      value: isPermutation ? (row as PermutationParamRow).originalDifference : (row as MgaParamRow).difference,
    }];
  }), [rows, isPermutation]);

  const viewToggle = relationRows.length > 0 && (
    <div className="results-table-view-switch" role="group" aria-label="Table view">
      <button type="button" aria-pressed={viewMode === 'list'} onClick={() => setViewMode('list')}>List</button>
      <button type="button" aria-pressed={viewMode === 'matrix'} onClick={() => setViewMode('matrix')}>Difference matrix</button>
    </div>
  );

  if (viewMode === 'matrix' && relationRows.length > 0 && category !== 'run_details' && category !== 'micom') {
    const sources = [...new Set(relationRows.map(row => row.source))];
    const targets = [...new Set(relationRows.map(row => row.target))];
    const values = new Map(relationRows.map(row => [`${row.source}\u0000${row.target}`, row.value]));
    return <>
      <table className="scientific-table" data-report-title="Difference matrix">
        <thead><tr><th>Source / Target</th>{targets.map(target => <th key={target}>{target}</th>)}</tr></thead>
        <tbody>{sources.map(source => <tr key={source}><td>{source}</td>{targets.map(target => {
          const value = values.get(`${source}\u0000${target}`);
          return <td key={target} className={value === undefined ? 'cell-empty' : undefined}>{value === undefined ? '—' : fmt(value)}</td>;
        })}</tr>)}</tbody>
      </table>
      {viewToggle}
    </>;
  }

  // MICOM view for permutation report
  if (category === 'micom' && isPermutation) {
    return <MicomPanel report={report as PermutationReport} selectedTab={(['summary', 'step1', 'step2', 'step3a', 'step3b'].includes(subViewRaw) ? subViewRaw : 'summary') as 'summary' | 'step1' | 'step2' | 'step3a' | 'step3b'} />;
  }

  // Run details / settings view
  if (category === 'run_details') {
    return <RunDetails report={report} />;
  }

  // Permutation Parameter Table
  if (isPermutation) {
    const pRows = rows as PermutationParamRow[];
    const loPct = `${((alpha / 2) * 100).toFixed(1)}%`;
    const hiPct = `${((1 - alpha / 2) * 100).toFixed(1)}%`;

    return (
      <>
        <table className="scientific-table">
          <thead>
            <tr>
              <th>Parameter</th>
              <th>Original ({groupA})</th>
              <th>Original ({groupB})</th>
              <th>Difference (A - B)</th>
              <th>Permutation mean difference</th>
              <th>{loPct}</th>
              <th>{hiPct}</th>
              <th>p-value</th>
            </tr>
          </thead>
          <tbody>
            {pRows.map(r => {
              const sig = r.significant || r.pValue < alpha;
              return (
                <tr key={r.key || r.parameter}>
                  <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                  <td>{fmt(r.originalA)}</td>
                  <td>{fmt(r.originalB)}</td>
                  <td style={{ fontWeight: 600 }}>{fmt(r.originalDifference)}</td>
                  <td>{fmt(r.permutationMeanDifference)}</td>
                  <td>{fmt(r.ciLower)}</td>
                  <td>{fmt(r.ciUpper)}</td>
                  <td className={sig ? 'cell-sig sig-highlight' : ''} style={sig ? { color: 'var(--color-accent)', fontWeight: 600 } : undefined}>
                    {fmtP(r.pValue)}
                    {sig && <span style={{ marginLeft: '4px', fontSize: '10px' }}>*</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        {viewToggle}
      </>
    );
  }

  // Bootstrap MGA Parameter Table
  const mRows = rows as MgaParamRow[];
  const loPct = `${((alpha / 2) * 100).toFixed(1)}%`;
  const hiPct = `${((1 - alpha / 2) * 100).toFixed(1)}%`;

  const getTableContent = (): {
    headers: React.ReactNode[]; renderRows: () => React.ReactNode; groupSize?: number;
  } => {
    switch (subView) {
      case 'bootstrap_mga': {
        const headers = [
          'Parameter',
          `Difference (|${groupA} - ${groupB}|)`,
          `p-value 1-tailed (${groupA} vs ${groupB})`,
          `p-value 2-tailed (${groupA} vs ${groupB})`,
        ];
        return {
          headers,
          renderRows: () =>
            mRows.map(r => {
              const p1 = getHenseler1Tailed(r);
              const p2 = getHenseler2Tailed(r);
              const sig1 = oneTailed && p1 < alpha;
              const sig2 = p2 < alpha;
              return (
                <tr key={r.key || r.parameter}>
                  <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                  <td style={{ fontWeight: 600 }}>{fmt(r.difference)}</td>
                  <td className={sig1 ? 'cell-sig sig-highlight' : ''} style={sig1 ? { color: 'var(--color-accent)', fontWeight: 600 } : undefined}>
                    {fmtP(p1)}
                  </td>
                  <td className={sig2 ? 'cell-sig sig-highlight' : ''} style={sig2 ? { color: 'var(--color-accent)', fontWeight: 600 } : undefined}>
                    {fmtP(p2)}
                    {sig2 && <span style={{ marginLeft: '4px', fontSize: '10px' }}>*</span>}
                  </td>
                </tr>
              );
            }),
        };
      }
      case 'parametric': {
        const headers = [
          'Parameter',
          `Difference (|${groupA} - ${groupB}|)`,
          `t-value (|${groupA} vs ${groupB}|)`,
          `p-value (${groupA} vs ${groupB})`,
        ];
        return {
          headers,
          renderRows: () =>
            mRows.map(r => {
              const sig = r.parametricP < alpha;
              return (
                <tr key={r.key || r.parameter}>
                  <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                  <td style={{ fontWeight: 600 }}>{fmt(r.difference)}</td>
                  <td>{fmt(Math.abs(r.parametricT))}</td>
                  <td className={sig ? 'cell-sig sig-highlight' : ''} style={sig ? { color: 'var(--color-accent)', fontWeight: 600 } : undefined}>
                    {fmtP(r.parametricP)}
                    {sig && <span style={{ marginLeft: '4px', fontSize: '10px' }}>*</span>}
                  </td>
                </tr>
              );
            }),
        };
      }
      case 'welch': {
        const headers = [
          'Parameter',
          `Difference (|${groupA} - ${groupB}|)`,
          `t-value (|${groupA} vs ${groupB}|)`,
          `p-value (${groupA} vs ${groupB})`,
        ];
        return {
          headers,
          renderRows: () =>
            mRows.map(r => {
              const sig = r.welchP < alpha;
              return (
                <tr key={r.key || r.parameter}>
                  <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                  <td style={{ fontWeight: 600 }}>{fmt(r.difference)}</td>
                  <td>{fmt(Math.abs(r.welchT))}</td>
                  <td className={sig ? 'cell-sig sig-highlight' : ''} style={sig ? { color: 'var(--color-accent)', fontWeight: 600 } : undefined}>
                    {fmtP(r.welchP)}
                    {sig && <span style={{ marginLeft: '4px', fontSize: '10px' }}>*</span>}
                  </td>
                </tr>
              );
            }),
        };
      }
      case 'confidence_intervals': {
        const headers = [
          'Parameter',
          loPct, hiPct, loPct, hiPct,
        ];
        return {
          headers, groupSize: 2,
          renderRows: () =>
            mRows.map(r => (
              <tr key={r.key || r.parameter}>
                <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                <td>{fmt(r.ciLowerA)}</td>
                <td>{fmt(r.ciUpperA)}</td>
                <td>{fmt(r.ciLowerB)}</td>
                <td>{fmt(r.ciUpperB)}</td>
              </tr>
            )),
        };
      }
      case 'bootstrapping_results': {
        const headers = [
          'Parameter',
          'Estimate', 'Resample mean', 'Standard error', <><i>t</i> statistic</>, <><i>p</i> value</>,
          'Estimate', 'Resample mean', 'Standard error', <><i>t</i> statistic</>, <><i>p</i> value</>,
        ];
        return {
          headers, groupSize: 5,
          renderRows: () =>
            mRows.map(r => {
              const ta = getBootT(r.originalA, r.seA, r.tValueA);
              const tb = getBootT(r.originalB, r.seB, r.tValueB);
              const sigA = typeof r.pValueA === 'number' && r.pValueA < alpha;
              const sigB = typeof r.pValueB === 'number' && r.pValueB < alpha;
              return (
                <tr key={r.key || r.parameter}>
                  <td style={{ fontWeight: 500 }}>{r.parameter}</td>
                  <td>{fmt(r.originalA)}</td>
                  <td>{fmt(r.meanA)}</td>
                  <td>{fmt(r.seA)}</td>
                  <td>{fmt(ta)}</td>
                  <td className={sigA ? 'results-p-significant' : undefined}>
                    {fmtP(r.pValueA)}
                  </td>
                  <td>{fmt(r.originalB)}</td>
                  <td>{fmt(r.meanB)}</td>
                  <td>{fmt(r.seB)}</td>
                  <td>{fmt(tb)}</td>
                  <td className={sigB ? 'results-p-significant' : undefined}>
                    {fmtP(r.pValueB)}
                  </td>
                </tr>
              );
            }),
        };
      }
    }
  };

  const { headers, renderRows, groupSize } = getTableContent();

  return (
    <>
      <table className="scientific-table">
        <thead>
          {groupSize && <tr>
            <th scope="col" rowSpan={2}>{headers[0]}</th>
            <th scope="colgroup" colSpan={groupSize}>{groupA}</th>
            <th scope="colgroup" colSpan={groupSize}>{groupB}</th>
          </tr>}
          <tr className={groupSize ? 'table-column-subhead' : undefined}>
            {(groupSize ? headers.slice(1) : headers).map((h, i) => (
              <th key={i} scope="col" className={groupSize && i === groupSize - 1 ? 'table-column-divider' : undefined}>{h}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {renderRows()}
        </tbody>
      </table>
      {viewToggle}
    </>
  );
};


