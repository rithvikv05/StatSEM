import React from 'react';
import { useStore } from '../store';
import { formatNumber, normalizeDecimalDigits } from '../utils/number-format';
import type { ResultsData } from '../utils/results-types';
import type { MgaReport, PermutationReport } from '../mga/types';

export const RunDetails: React.FC<{ results?: ResultsData | null; report?: MgaReport | PermutationReport }> = ({ results, report }) => {
  const { settings } = useStore();
  const run = results?.results_pls_original ?? results;
  const history = Array.isArray(run?.stop_criterion_history) ? run.stop_criterion_history : [];
  const lastChange = history.length ? history[history.length - 1] : null;
  const input = results?.settings ?? {};
  const bootstrap = (results?.bootstrap ?? results?.significance) as {
    n_boot?: number; actual_samples?: number; failed_samples?: number; nonconverged_samples?: number;
    elapsed_seconds?: number; settings?: Record<string, unknown>; warnings?: string[];
  } | undefined;
  const resampling = bootstrap?.settings ?? {};
  const labels: Record<string, string> = {
    mean: 'Mean replacement', listwise: 'Listwise deletion', none: 'Complete data required',
    standardized: 'Standardized', unstandardized: 'Source units', mean_centered: 'Mean centered',
    equal: 'Equal', individual: 'Individual', path: 'Path', centroid: 'Centroid', factor: 'Factor',
    basic: 'Core estimates', complete: 'Complete output',
    percentile: 'Percentile', bias_corrected: 'Bias-corrected', bca: 'BCa', studentized: 'Studentized',
  };
  const setting = (value: unknown) => typeof value === 'string' ? labels[value] ?? value : value;
  const rows = report ? [
    ['Estimator', `${report.plsSettings?.consistent ? 'Consistent ' : ''}${report.reportType === 'permutation' ? 'Permutation MGA' : 'Bootstrap MGA'}`],
    ['Group A', report.groupAName],
    ['Group A cases', report.nA],
    ['Group B', report.groupBName],
    ['Group B cases', report.nB],
    ...(report.reportType === 'permutation' ? [
      ['Permutations requested', report.permutationsRequested],
      ['Permutations completed', report.permutationsCompleted],
      ['Failed runs', report.failedRuns],
    ] : [
      ['Subsamples requested', report.subsamplesRequested],
      ['Subsamples completed (A)', report.subsamplesCompletedA],
      ['Subsamples completed (B)', report.subsamplesCompletedB],
    ]),
    ['Random seed', report.seed],
    ['Test type', report.testType],
    ['Significance level', report.significanceLevel],
    ['Parallel processing', report.parallelProcessing == null ? null : report.parallelProcessing ? 'Enabled' : 'Disabled'],
    ['Weighting scheme', report.plsSettings?.weightingScheme],
    ['Maximum iterations', report.plsSettings?.maxIterations],
    ['Stop criterion', report.plsSettings?.stopCriterionExponent == null ? null : `1e-${report.plsSettings.stopCriterionExponent}`],
    ['Missing values', report.plsSettings?.missingValues],
  ].filter(([, value]) => value != null) : [
    ['Estimator', results?.is_consistent ? 'Consistent PLS-SEM' : results?.algorithm === 'pls' ? 'PLS-SEM' : null],
    ['Convergence', run?.converged == null ? null : run.converged ? 'Converged' : 'Stopped before convergence'],
    ['Iterations', run?.iterations],
    ['Cases used', run?.n_samples ?? run?.sample_size],
    ['Dataset', results?.dataset_name],
    ['Missing-data handling', setting(input.missing_treatment)],
    ['Weight variable', input.weight_column],
    ['Input metric', setting(input.result_type)],
    ['Weighting scheme', setting(input.inner_weighting)],
    ['Starting weights', setting(input.initial_weights)],
    ['Iteration limit', input.max_iter],
    ['Convergence tolerance', input.tolerance],
    ['Bootstrap output', setting(resampling.mode)],
    ['Resamples requested', bootstrap?.n_boot],
    ['Resamples completed', bootstrap?.actual_samples],
    ['Resamples failed', bootstrap?.failed_samples],
    ['Resamples that did not converge', bootstrap?.nonconverged_samples],
    ['Resampling time', bootstrap?.elapsed_seconds == null ? null : `${bootstrap.elapsed_seconds.toFixed(2)} s`],
    ['Resample estimates retained', typeof resampling.kept_resample_estimates === 'boolean' ? resampling.kept_resample_estimates ? 'Yes' : 'No' : null],
    ['Parallel processing', typeof resampling.parallel === 'boolean' ? resampling.parallel ? 'Enabled' : 'Disabled' : null],
    ['Random seed', resampling.seed],
    ['Test type', resampling.tails === 'one' ? `One-tailed (${resampling.direction ?? 'positive'})` : resampling.tails === 'two' ? 'Two-tailed' : null],
    ['Significance level', resampling.significance_level],
    ['Selected interval method', setting(resampling.ci_method)],
    ['Final change', lastChange == null ? null : Math.abs(Number(lastChange)) < 1e-4 && Number(lastChange) !== 0
      ? Number(lastChange).toExponential(3) : formatNumber(lastChange, normalizeDecimalDigits(settings.decimalDigits), settings.decimalSystem)],
    ...(Array.isArray(run?.diagnostics) ? run.diagnostics.map(message => ['Diagnostic', message]) : []),
    ...(Array.isArray(results?.warnings) ? results.warnings.map(message => ['Warning', message]) : []),
    ...(bootstrap?.warnings?.map(message => ['Bootstrap warning', message]) ?? []),
  ].filter(([, value]) => value != null);
  return <table className="scientific-table"><thead><tr><th>Run detail</th><th>Value</th></tr></thead><tbody>{rows.map(([label, value], index) => <tr key={index}><td>{String(label)}</td><td>{String(value)}</td></tr>)}</tbody></table>;
};
