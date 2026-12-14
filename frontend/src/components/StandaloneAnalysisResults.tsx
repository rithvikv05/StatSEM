import { isStructuralAnalysis, structuralAnalysisTitles } from '../utils/model-families';
import React, { createContext, useContext } from 'react';
import { useStore } from '../store';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';

export const standaloneAnalysisTitles: Record<string, string> = {
  ...structuralAnalysisTitles,
  cbsem_comparison: 'CB-SEM model comparison', cbsem_mga_comparison: 'Multigroup model comparison',
  cbsem_pca: 'CB-SEM principal component analysis',
  cbsem: 'CB-SEM', cbsem_bootstrap: 'CB-SEM bootstrapping', cbsem_mga: 'CB-SEM multigroup analysis',
  cbsem_invariance: 'Measurement invariance',
  predict: 'PLSpredict / CVPAT', cta: 'Confirmatory tetrad analysis',
  ipma: 'Importance-performance analysis', pca: 'Principal component analysis',
  ordinal_pls: 'Ordinal PLS (experimental)', ordinal_bootstrap: 'Ordinal bootstrap (experimental)',
  experimental_fimix: 'FIMIX prototype (experimental)', experimental_pos: 'POS prototype (experimental)',
};

export function standaloneAnalysisSections(id: string | undefined, data: any): string[] {
  if (!id) return [];
  if (isStructuralAnalysis(id)) {
    if (id.startsWith('regression_nca')) return ['Ceiling analysis', 'Bottleneck tables'];
    if (id.endsWith('_bootstrap')) return ['Bootstrap intervals'];
    return ['Model summary', 'Parameters', ...(['path_analysis', 'gsca'].includes(id) ? ['Effects'] : ['linear_regression', 'logistic_regression'].includes(id) ? ['Observed and fitted values'] : [])];
  }
  if (id === 'cbsem') return ['Model fit', 'Parameters', 'Effects and R²', 'Covariance and correlation', 'Reliability and validity', 'Multivariate normality'];
  if (id.endsWith('_comparison')) return ['Model comparison'];
  if (id === 'cbsem_bootstrap') return ['Bootstrap intervals'];
  if (id === 'cbsem_mga' || id === 'cbsem_invariance') return ['Group comparison'];
  if (id === 'ordinal_pls') return ['Paths', 'Indicator weights', 'Indicator loadings', 'R²', 'Reliability'];
  if (id === 'ordinal_bootstrap') return ['Bootstrap intervals'];
  if (id === 'experimental_fimix' || id === 'experimental_pos') return ['Segment models', 'Assignments'];
  if (id === 'predict') return ['Prediction errors', ...(data?.cvpat ? ['Predictive ability comparison'] : [])];
  if (id === 'ipma') return ['Constructs', ...(data?.indicators?.length ? ['Indicators'] : [])];
  if (id === 'cta') return (Array.isArray(data?.constructs) ? data.constructs : data ? [data] : []).map((item: any) => item.construct_name || item.construct_id || 'Tetrads');
  if (id === 'pca' || id === 'cbsem_pca') return (data?.constructs || []).flatMap((item: any, index: number) => {
    const name = item.name || item.id || `Construct ${index + 1}`;
    return [`${name} · variance`, `${name} · loadings`];
  });
  return [];
}

export const standaloneAnalysisSectionIndex = (tab: string) => {
  const index = Number(tab.split('::')[1]);
  return Number.isInteger(index) && index >= 0 ? index : 0;
};

const ActiveSectionHeading = createContext<string | undefined>(undefined);

function AnalysisTable({ title, headers, rows, primary }: {
  title: string; headers: React.ReactNode[]; rows: React.ReactNode[][]; primary?: boolean;
}) {
  const heading = useContext(ActiveSectionHeading);
  return <section className="standalone-analysis__section">
    {(!heading || (!primary && heading !== title)) && <h2>{title}</h2>}
    {rows.length ? <div className="scientific-table-wrap" tabIndex={0} role="region" aria-label={title}>
      <table className="scientific-table" data-report-title={title}>
        <thead><tr>{headers.map((header, index) => <th key={index} scope="col">{header}</th>)}</tr></thead>
        <tbody>{rows.map((row, index) => <tr key={index}>{row.map((cell, cellIndex) => <td key={cellIndex}>{cell}</td>)}</tr>)}</tbody>
      </table>
    </div> : <p className="results-empty-note">No results available.</p>}
  </section>;
}

type StandaloneAnalysisProps = { id: string; data: any; section?: number; forExport?: boolean };

export function StandaloneAnalysisResults(props: StandaloneAnalysisProps) {
  const { id, data, section } = props;
  const heading = section == null ? undefined : standaloneAnalysisSections(id, data)[section];
  return <ActiveSectionHeading.Provider value={heading}>
    <StandaloneAnalysisTables {...props} />
  </ActiveSectionHeading.Provider>;
}

function StandaloneAnalysisTables({ id, data, section, forExport }: StandaloneAnalysisProps) {
  const { settings } = useStore();
  const [casePage, setCasePage] = React.useState(0);
  const digits = normalizeDecimalDigits(settings.decimalDigits);
  const fmt = (value: unknown) => formatNumber(value, digits, settings.decimalSystem);
  const fmtP = (value: unknown) => formatPValue(value, digits, settings.decimalSystem);
  if (!data) return <p className="results-empty-note">No results available.</p>;

  if (isStructuralAnalysis(id)) {
    const show = (index: number) => section == null || section === index;
    if (id.startsWith('regression_nca')) return <div className="standalone-analysis">
      {show(0) && <AnalysisTable primary title="Ceiling effects" headers={['Predictor', 'Outcome', 'CE-FDH effect', 'CR-FDH effect', 'CR-FDH slope', 'CR-FDH intercept', 'CR accuracy', 'CE permutation p', 'CR permutation p']}
        rows={(data.relationships || []).map((r: any) => [r.predictor, r.outcome, fmt(r.effect_size_d), fmt(r.cr_effect_size_d), fmt(r.slope), fmt(r.intercept), fmt(r.cr_accuracy), fmtP(r.ce_p_value), fmtP(r.cr_p_value)])} />}
      {show(1) && (data.relationships || []).map((r: any, i: number) => <AnalysisTable key={i} title={`${r.predictor} → ${r.outcome}`} headers={['Outcome level (%)', 'Outcome value', 'CE required predictor (%)', 'CR required predictor (%)']} rows={(r.bottleneck_table || []).map((row: any) => [row.outcome_level_pct, fmt(row.outcome_value), fmt(row.ce_required_predictor_pct), fmt(row.cr_required_predictor_pct)])} />)}
    </div>;
    const bootstrap = id.endsWith('_bootstrap');
    const summaryLabels: Record<string, string> = {
      r_squared: 'R²', adjusted_r_squared: 'Adjusted R²', sse: 'Residual sum of squares', rmse: 'RMSE',
      residual_standard_error: 'Residual standard error', f: 'F', df_model: 'Model df', df_residual: 'Residual df',
      model_p_value: 'Model p-value', log_likelihood: 'Log likelihood', null_log_likelihood: 'Null log likelihood',
      deviance: 'Deviance', likelihood_ratio: 'Likelihood-ratio χ²', aic: 'AIC', bic: 'BIC',
      mcfadden_r_squared: 'McFadden R²', accuracy: 'In-sample accuracy', fit: 'FIT', fit_measurement: 'FITm',
      fit_structural: 'FITs', afit: 'Adjusted FIT', modeled_fit: 'FIT for modeled equations', objective: 'Residual objective', modeled_objective: 'Modeled-equation residual objective', modeled_responses: 'Modeled responses',
    };
    const summary = (a: Record<string, unknown>) => Object.entries(a).filter(([key]) => key in summaryLabels).map(([key,value]) => [summaryLabels[key], key === 'model_p_value' ? fmtP(value) : fmt(value)]);
    const extras = id === 'logistic_regression' ? ['Odds ratio', 'Odds ratio 95% lower', 'Odds ratio 95% upper'] : id === 'linear_regression' ? ['Standardized', 'VIF'] : id === 'path_analysis' ? ['Standardized'] : [];
    const hasModerator = data.parameters?.some((p: any) => p.moderator != null);
    const hasInference = id !== 'gsca';
    const cases = Array.isArray(data.case_results) ? data.case_results : [];
    const pages = Math.max(1, Math.ceil(cases.length / 100));
    const page = Math.min(casePage, pages - 1);
    return <div className="standalone-analysis">
      {(data.notes || []).map((note: string) => <p key={note} className="standalone-analysis__note">{note}</p>)}
      {!bootstrap && show(0) && <>
        {data.fit && <AnalysisTable title="Overall fit" headers={['Statistic', 'Value']} rows={summary(data.fit)} />}
        {(data.equations || []).map((fit: any, i: number) => <AnalysisTable key={i} title={fit.outcome} headers={['Statistic', 'Value']} rows={summary(fit)} />)}
      </>}
      {(bootstrap ? show(0) : show(1)) && <AnalysisTable primary title={bootstrap ? 'Bootstrap intervals' : 'Parameter estimates'}
        headers={['Outcome or component', 'Term', 'Type', ...(hasModerator ? ['Moderator', 'Level'] : []), 'Estimate', ...extras, ...(bootstrap ? ['Bootstrap mean'] : []), ...(hasInference ? ['Std. error', ...(bootstrap ? [] : ['Test statistic', 'p-value']), '95% lower', '95% upper'] : [])]}
        rows={(data.parameters || []).map((p: any) => [p.target, p.term, p.kind?.replaceAll('_', ' ') ?? '—', ...(hasModerator ? [p.moderator || '—', fmt(p.level)] : []), fmt(p.estimate),
          ...(extras.length ? id === 'logistic_regression' ? [fmt(p.odds_ratio), fmt(p.odds_ratio_lower), fmt(p.odds_ratio_upper)] : id === 'linear_regression' ? [fmt(p.standardized), fmt(p.vif)] : [fmt(p.standardized)] : []),
          ...(bootstrap ? [fmt(p.bootstrap_mean)] : []), ...(hasInference ? [fmt(p.standard_error), ...(bootstrap ? [] : [fmt(p.statistic), fmtP(p.p_value)]), fmt(p.ci_lower), fmt(p.ci_upper)] : [])])} />}
      {bootstrap && Object.keys(data.failures || {}).length > 0 && <AnalysisTable title="Failed resamples" headers={['Reason', 'Count']} rows={Object.entries(data.failures).map(([reason, count]) => [reason, fmt(count)])} />}
      {show(2) && cases.length > 0 && <>
        <AnalysisTable primary title={id === 'logistic_regression' ? 'Fitted probabilities' : 'Fitted values and residuals'} headers={['Original row', 'Observed', 'Fitted', 'Residual']}
          rows={(section == null || forExport ? cases : cases.slice(page * 100, (page + 1) * 100)).map((r: any) => [r.case, fmt(r.observed), fmt(r.fitted), fmt(r.residual)])} />
        {section != null && !forExport && pages > 1 && <div className="results-table-view-switch"><button type="button" disabled={page === 0} onClick={() => setCasePage(page - 1)}>Previous</button>
          <span className="results-page-count">Page {page + 1} of {pages}</span><button type="button" disabled={page + 1 >= pages} onClick={() => setCasePage(page + 1)}>Next</button></div>}
      </>}
      {['path_analysis', 'gsca'].includes(id) && show(2) && <>
        <AnalysisTable title="Direct and indirect effects" headers={['Predictor', 'Outcome', 'Direct', 'Total indirect', 'Total']} rows={(data.effects || []).map((r: any) => [r.source, r.target, fmt(r.direct), fmt(r.indirect), fmt(r.total)])} />
        {!!data.conditional_indirect_effects?.length && <AnalysisTable title="Conditional indirect effects" headers={['Predictor', 'Outcome', 'Moderator', 'Level (raw scale)', 'Indirect effect']}
          rows={data.conditional_indirect_effects.map((p: any) => [p.term, p.target, p.moderator, fmt(p.level), fmt(p.estimate)])} />}
        {!!data.conditional_effects?.length && <AnalysisTable title="Conditional slopes" headers={['Predictor', 'Outcome', 'Moderator', 'Level', 'Slope', 'Std. error', '95% lower', '95% upper']} rows={data.conditional_effects.map((r: any) => [r.source, r.target, r.moderator, fmt(r.level), fmt(r.estimate), fmt(r.standard_error), fmt(r.ci_lower), fmt(r.ci_upper)])} />}
      </>}
    </div>;
  }
  if (id === 'cbsem') {
    const fitLabels: [string, string][] = [
      ['chi_square', 'χ²'], ['df', 'Degrees of freedom'], ['p_value', 'χ² p value'],
      ['n_parameters', 'Free parameters'], ['chi_square_over_df', 'χ² / df'],
      ['baseline_chi_square', 'Baseline χ²'], ['baseline_df', 'Baseline degrees of freedom'],
      ['cfi', 'CFI'], ['tli', 'TLI'], ['nfi', 'NFI'], ['rmsea', 'RMSEA'], ['srmr', 'SRMR'],
      ['rmsea_ci_lower', 'RMSEA 90% CI lower'], ['rmsea_ci_upper', 'RMSEA 90% CI upper'],
      ['gfi', 'GFI'], ['agfi', 'AGFI'], ['pgfi', 'PGFI'],
      ['log_likelihood', 'Log likelihood'], ['aic', 'Likelihood AIC'], ['bic', 'Likelihood BIC'],
      ['discrepancy_aic', 'AIC relative to saturated model'], ['discrepancy_bic', 'BIC relative to saturated model'],
    ];
    return <div className="standalone-analysis">
      {(data.limitations || []).map((note: string) => <p key={note} className="standalone-analysis__note">{note}</p>)}
      {(section == null || section === 0) && <AnalysisTable title="Model fit" headers={['Statistic', 'Value']} rows={fitLabels.map(([key, label]) => [label, key === 'p_value' ? fmtP(data.fit?.[key]) : fmt(data.fit?.[key])])} />}
      {(section == null || section === 1) && <AnalysisTable primary title="Model parameters" headers={['Parameter', 'Source', 'Target', 'Estimate', 'Standardized', 'Std. error', <i>z</i>, <><i>p</i> value</>, '95% CI lower', '95% CI upper']} rows={(data.parameters || []).map((row: any) => [row.kind?.replaceAll('_', ' '), row.source, row.target, row.fixed ? `${fmt(row.estimate)} (fixed)` : fmt(row.estimate), fmt(row.standardized), fmt(row.standard_error), fmt(row.z), fmtP(row.p_value), fmt(row.ci_lower), fmt(row.ci_upper)])} />}
      {(section == null || section === 2) && <><AnalysisTable title="Direct, total indirect and total effects" headers={['Source', 'Target', 'Direct', 'Indirect', 'Total', 'Standardized direct', 'Standardized indirect', 'Standardized total']} rows={(data.effects || []).map((row: any) => [row.source, row.target, fmt(row.direct), fmt(row.indirect), fmt(row.total), fmt(row.standardized_direct), fmt(row.standardized_indirect), fmt(row.standardized_total)])} />
        {data.specific_indirect_effects == null ? <p className="standalone-analysis__note">{data.specific_indirect_effects === null ? 'Specific indirect effects exceed the display limit.' : 'Specific indirect effects are unavailable for this result.'}</p> :
          <AnalysisTable title="Specific indirect effects" headers={['Path', 'Estimate', 'Standardized']} rows={data.specific_indirect_effects.map((row: any) => [row.path.join(' → '), fmt(row.estimate), fmt(row.standardized)])} />}
        <AnalysisTable title="Explained variance" headers={['Factor', 'R²']} rows={(data.r_squared || []).map((row: any) => [row.factor, fmt(row.r_squared)])} /></>}
      {(section == null || section === 3) && ([
        ['observed_covariance', 'Observed covariance', data.columns], ['implied_covariance', 'Implied covariance', data.columns], ['residual_covariance', 'Observed minus implied covariance', data.columns],
        ['observed_correlation', 'Observed correlation', data.columns], ['implied_correlation', 'Implied correlation', data.columns],
        ['factor_covariance', 'Model implied factor covariance', data.factors], ['factor_correlation', 'Model implied factor correlation', data.factors],
      ] as const).map(([key, title, labels]) => <AnalysisTable key={key} title={title} headers={['Variable', ...(labels || [])]} rows={(data[key] || []).map((row: unknown[], index: number) => [labels?.[index] ?? `Variable ${index + 1}`, ...row.map(fmt)])} />)}
      {(section == null || section === 4) && data.measurement_diagnostics && <>
        <p className="standalone-analysis__note">Reliability and HTMT are unavailable for single indicators. The Fornell–Larcker diagonal shows √AVE and its off-diagonal values are model-implied factor correlations.</p>
        <AnalysisTable title="Reflective measurement" headers={['Factor', 'Standardized alpha', 'Unstandardized alpha', 'Composite reliability (raw indicators)', 'Composite reliability (standardized indicators)', 'AVE']} rows={(data.measurement_diagnostics.reliability || []).map((row: any) => [row.factor, fmt(row.standardized_alpha), fmt(row.raw_alpha), fmt(row.omega), fmt(row.standardized_omega), fmt(row.ave)])} />
        {([['htmt', 'HTMT (absolute observed correlations)'], ['fornell_larcker', 'Fornell–Larcker']] as const).map(([key, title]) => <AnalysisTable key={key} title={title} headers={['Factor', ...(data.factors || [])]} rows={(data.measurement_diagnostics[key] || []).map((row: unknown[], index: number) => [data.factors?.[index] ?? `Factor ${index + 1}`, ...row.map(fmt)])} />)}
      </>}
      {(section == null || section === 5) && (data.multivariate_normality?.warning ?
        <p className="standalone-analysis__note">{data.multivariate_normality.warning}</p> :
        <AnalysisTable title="Mardia’s large-sample normality tests" headers={['Test', 'Coefficient', 'Test statistic', 'df', 'p-value']} rows={[
          ['Skewness', fmt(data.multivariate_normality?.skewness), fmt(data.multivariate_normality?.skewness_chi_square), data.multivariate_normality?.skewness_df, fmtP(data.multivariate_normality?.skewness_p_value)],
          ['Kurtosis', fmt(data.multivariate_normality?.kurtosis), fmt(data.multivariate_normality?.kurtosis_z), '—', fmtP(data.multivariate_normality?.kurtosis_p_value)],
        ]} />)}
    </div>;
  }
  if (id === 'cbsem_comparison' || id === 'cbsem_mga_comparison') {
    const summary = (name: string, fit: any) => [name, fmt(fit?.chi_square), fit?.df, fmt(fit?.log_likelihood), fmt(fit?.aic), fmt(fit?.bic)];
    const headers = ['Model', 'χ²', 'df', 'Log likelihood', 'AIC', 'BIC'];
    const ratio = data.likelihood_ratio;
    return <div className="standalone-analysis">
      {(data.limitations || []).map((note: string) => <p key={note} className="standalone-analysis__note">{note}</p>)}
      <AnalysisTable title="Overall comparison" headers={headers} rows={[summary('Current model', data.current), summary('Comparison model', data.comparison)]} />
      {ratio && <AnalysisTable title="Likelihood-ratio test" headers={['Reduced model', 'Δχ²', 'Δ df', 'p-value']} rows={[[ratio.reduced_model, fmt(ratio.chi_square), ratio.df, fmtP(ratio.p_value)]]} />}
      {id === 'cbsem_mga_comparison' && (data.groups || []).map((group: any, index: number) => <AnalysisTable key={index} title={`Group ${String(group.group)} (${group.n_samples} cases)`} headers={headers} rows={[summary('Current model', group.current), summary('Comparison model', group.comparison)]} />)}
    </div>;
  }
  if (id === 'cbsem_bootstrap') return <div className="standalone-analysis">
    {(data.limitations || []).map((note: string) => <p key={note} className="standalone-analysis__note">{note}</p>)}
    <AnalysisTable title="Bootstrap intervals" headers={['Parameter', 'Source', 'Target', 'Estimate', 'Standard error', '95% CI lower', '95% CI upper']} rows={(data.parameters || []).map((row: any) => [row.kind?.replaceAll('_', ' '), row.source, row.target, fmt(row.estimate), fmt(row.standard_error), fmt(row.ci_lower), fmt(row.ci_upper)])} />
    <p className="standalone-analysis__note" data-report-note>{data.interval === 'bias_corrected' ? 'Bias-corrected percentile intervals.' : 'Percentile intervals.'}</p>
    {Object.keys(data.failures || {}).length > 0 && <AnalysisTable title="Replicate failures" headers={['Reason', 'Count']} rows={Object.entries(data.failures).map(([error, count]) => [error, fmt(count)])} />}
  </div>;
  if (id === 'cbsem_mga' || id === 'cbsem_invariance') return <div className="standalone-analysis">
    {(data.limitations || []).map((note: string) => <p key={note} className="standalone-analysis__note">{note}</p>)}
    <AnalysisTable title={`Groups from ${data.group_column}`} headers={['Group', 'Complete cases', 'Excluded rows']} rows={(data.groups || []).map((row: any) => [String(row.group), row.n_samples, row.dropped_rows])} />
    <AnalysisTable title="Nested model tests" headers={['Model', 'χ²', 'df', 'p-value', 'Δχ²', 'Δ df', 'Difference p-value']} rows={(data.stages || []).map((stage: any) => [stage.stage, fmt(stage.chi_square), stage.df, fmtP(stage.p_value), fmt(stage.comparison?.chi_square), stage.comparison?.df ?? '—', fmtP(stage.comparison?.p_value)])} />
    {id === 'cbsem_mga' && <AnalysisTable title="Unconstrained group paths" headers={['Group', 'Source', 'Target', 'Estimate', 'Standardized', 'Std. error']} rows={(data.group_paths || []).flatMap((group: any) => group.paths.map((path: any) => [String(group.group), path.source, path.target, fmt(path.estimate), fmt(path.standardized), fmt(path.standard_error)]))} />}
  </div>;

  if (id === 'ordinal_pls') {
    const paths = Object.entries(data.structural?.path_coefficients || {}).flatMap(([target, sources]: [string, any]) => Object.entries(sources || {}).map(([source, value]) => [source, target, fmt(value)]));
    const indicators = (mapping: any) => Object.entries(mapping || {}).flatMap(([construct, values]: [string, any]) => Object.entries(values || {}).map(([indicator, value]) => [construct, indicator, fmt(value)]));
    return <div className="standalone-analysis">{(data.limitations || []).concat(data.diagnostics || []).map((note: string, i: number) => <p className="standalone-analysis__note" key={i}>{note}</p>)}
      {data.converged === false && <p role="alert">The ordinal PLS model did not converge.</p>}
      {(section == null || section === 0) && <AnalysisTable title="Paths" headers={['Source', 'Target', 'Coefficient']} rows={paths} />}
      {(section == null || section === 1) && <AnalysisTable title="Indicator weights" headers={['Construct', 'Indicator', 'Estimate']} rows={indicators(data.measurement?.outer_weights)} />}
      {(section == null || section === 2) && <AnalysisTable title="Indicator loadings" headers={['Construct', 'Indicator', 'Estimate']} rows={indicators(data.measurement?.outer_loadings)} />}
      {(section == null || section === 3) && <AnalysisTable title="R²" headers={['Construct', 'R²', 'Adjusted R²']} rows={Object.entries(data.structural?.r_squared || {}).map(([id, value]) => [id, fmt(value), fmt(data.structural?.r_squared_adj?.[id])])} />}
      {(section == null || section === 4) && <AnalysisTable title="Reliability from latent-response correlations" headers={['Construct', 'Alpha', 'Composite reliability', 'AVE']} rows={Object.entries(data.reliability || {}).map(([id, item]: [string, any]) => [id, fmt(item.alpha), fmt(item.composite_reliability), fmt(item.ave)])} />}
    </div>;
  }
  if (id === 'ordinal_bootstrap') return <div className="standalone-analysis">
    {(data.limitations || []).map((note: string, i: number) => <p className="standalone-analysis__note" key={i}>{note}</p>)}
    <p className="standalone-analysis__note">Successful samples: {data.actual_samples}; failed: {data.failed_samples}; samples with diagnostics: {data.diagnostic_samples}.</p>
    <AnalysisTable title="Bootstrap percentile intervals" headers={['Parameter', 'Original', 'Std. error', 'Lower', 'Upper']} rows={Object.entries(data.parameters || {}).map(([key, item]: [string, any]) => [key, fmt(item.original), fmt(item.standard_error), fmt(item.ci_lower), fmt(item.ci_upper)])} />
  </div>;
  if (id === 'experimental_fimix' || id === 'experimental_pos') {
    const groups: any[] = id === 'experimental_pos' ? data.segments || [] : (data.proportions || []).map((proportion: number, index: number) => ({ segment: index + 1, proportion }));
    const coefficients = id === 'experimental_fimix' ? groups.flatMap((group: any, segment: number) => (data.equation_names || []).flatMap((target: string, eq: number) => (data.predictor_names?.[eq] || []).map((source: string, j: number) => [group.segment, source, target, fmt(data.coefficients?.[segment]?.[eq]?.[j + 1])]))) : groups.flatMap((group: any) => Object.entries(group.results?.structural?.path_coefficients || {}).flatMap(([target, sources]: [string, any]) => Object.entries(sources || {}).map(([source, value]) => [group.segment, source, target, fmt(value)])));
    const assignments = (data.assignments || []).map((label: number, i: number) => [data.retained_row_indices?.[i] != null ? data.retained_row_indices[i] + 1 : i + 1, label, ...(id === 'experimental_fimix' ? (data.posterior?.[i] || []).map(fmt) : [])]);
    return <div className="standalone-analysis">{(data.warnings || []).map((note: string, i: number) => <p className="standalone-analysis__note" key={i}>{note}</p>)}
      {data.converged === false && <p role="alert">Search stopped before convergence or had failed candidate evaluations.</p>}
      {id === 'experimental_fimix' && <p className="standalone-analysis__note">Log likelihood: {fmt(data.log_likelihood)}; AIC: {fmt(data.aic)}; BIC: {fmt(data.bic)}; normalized entropy: {fmt(data.normalized_entropy)}. Failed starts: {data.failed_starts ?? '—'}. Variance floor used: {data.variance_floor_used == null ? '—' : data.variance_floor_used ? 'Yes' : 'No'}.</p>}
      {id === 'experimental_pos' && <p className="standalone-analysis__note">Objective: {fmt(data.objective_value)}; evaluations: {data.evaluations ?? '—'}; failed evaluations: {data.failed_evaluations ?? '—'}; failed starts: {data.failed_starts ?? '—'}.</p>}
      {(section == null || section === 0) && <><AnalysisTable title="Segments" headers={['Segment', id === 'experimental_fimix' ? 'Proportion' : 'Cases']} rows={groups.map((g: any) => [g.segment, id === 'experimental_fimix' ? fmt(g.proportion) : g.n_samples])} /><AnalysisTable title="Segment paths" headers={['Segment', 'Source', 'Target', 'Coefficient']} rows={coefficients} /></>}
      {(section == null || section === 1) && <AnalysisTable title="Assignments" headers={['Original row', 'Segment', ...(id === 'experimental_fimix' ? groups.map((g: any) => `Probability ${g.segment}`) : [])]} rows={assignments} />}
    </div>;
  }

  if (id === 'predict') {
    const indicators = data.indicator_metrics ?? data.indicators ?? [];
    const scopes = data.cvpat ? [{ construct: 'Overall', ...data.cvpat.overall }, ...(data.cvpat.constructs || [])] : [];
    const comparisons = scopes.flatMap((scope: any) => [
      { label: 'Indicator mean', value: scope.versus_indicator_mean },
      { label: 'Linear model', value: scope.versus_linear_model },
    ].filter(item => item.value).map(item => [scope.construct, item.label, fmt(item.value.mean_pls_loss), fmt(item.value.mean_benchmark_loss), fmt(item.value.mean_difference), fmtP(item.value.p_one_sided)]));
    return <div className="standalone-analysis">
      {data.warning && <p className="standalone-analysis__note">{data.warning}</p>}
      {(section == null || section === 0) && <AnalysisTable title="Prediction errors" headers={['Indicator', 'PLS RMSE', 'Linear model RMSE', 'Q² predict', 'Lower than benchmark']} rows={indicators.map((row: any) => {
        const pls = row.pls_rmse ?? row.rmse_pls, lm = row.lm_rmse ?? row.rmse_lm;
        const better = row.pls_beats_lm ?? (pls != null && lm != null ? pls < lm : null);
        return [row.indicator || row.name || '—', fmt(pls), fmt(lm), fmt(row.q2_predict), better == null ? '—' : better ? 'Yes' : 'No'];
      })} />}
      {data.cvpat && (section == null || section === 1) && <AnalysisTable title="Predictive ability comparison" headers={['Scope', 'Benchmark', 'PLS loss', 'Benchmark loss', 'Difference', <>One-sided <i>p</i> value</>]} rows={comparisons} />}
    </div>;
  }

  if (id === 'ipma') {
    const constructs = data.construct_data || data.constructs || [];
    const quadrant: Record<string, string> = { concentrate_here: 'Concentrate here', keep_up_good_work: 'Maintain', low_priority: 'Lower priority', possible_overkill: 'Possible over-allocation' };
    return <div className="standalone-analysis">
      {data.target_construct && <p className="standalone-analysis__note">Target: {data.target_construct}</p>}
      {(section == null || section === 0) && <AnalysisTable title="Constructs" headers={['Construct', 'Importance', 'Performance', 'Quadrant']} rows={constructs.map((row: any) => [row.construct_name || row.name || row.construct_id, fmt(row.importance ?? row.total_effect), fmt(row.performance), quadrant[row.quadrant] || '—'])} />}
      {Array.isArray(data.indicators) && data.indicators.length > 0 && (section == null || section === 1) && <AnalysisTable title="Indicators" headers={['Indicator', 'Construct', 'Importance', 'Performance', 'Weight']} rows={data.indicators.map((row: any) => [row.indicator, row.construct_id, fmt(row.importance), fmt(row.performance), fmt(row.unstandardized_weight)])} />}
    </div>;
  }

  if (id === 'cta') {
    const constructs = Array.isArray(data.constructs) ? data.constructs : [data];
    return <div className="standalone-analysis">{constructs.map((construct: any, index: number) => (section == null || section === index) && <React.Fragment key={construct.construct_id || index}>
      <AnalysisTable title={construct.construct_name || construct.construct_id || 'Tetrads'} headers={['Tetrad', 'Indicators', 'Estimate', 'Std. error', 'CI lower', 'CI upper', 'p-value']} rows={(construct.tetrads || []).map((row: any) => [row.tetrad_name || row.tetrad_label || row.tetrad_id || `Tetrad ${row.tetrad_number ?? ''}`, Array.isArray(row.indicators) ? row.indicators.join(', ') : (row.formula || '—'), fmt(row.original_value ?? row.sample_tetrad), fmt(row.standard_error ?? row.std_error), fmt(row.ci_lower_adjusted ?? row.ci_lower ?? row.ci_low), fmt(row.ci_upper_adjusted ?? row.ci_upper ?? row.ci_high), fmtP(row.p_value)])} />
      {construct.applicable === false && (construct.na_reason || construct.reason) && <p className="standalone-analysis__note">{construct.na_reason || construct.reason}</p>}
    </React.Fragment>)}</div>;
  }

  if (id === 'pca' || id === 'cbsem_pca') return <div className="standalone-analysis">{(data.constructs || []).map((construct: any, index: number) => {
    const components = construct.components || [];
    const name = construct.name || construct.id || `Construct ${index + 1}`;
    return <React.Fragment key={construct.id || index}>
      {(section == null || section === index * 2) && <AnalysisTable title={`${name} · variance`} headers={['Component', 'Eigenvalue', 'Explained variance', 'Cumulative variance']} rows={components.map((item: any) => [item.component, fmt(item.eigenvalue), `${fmt(item.variance_explained * 100)}%`, `${fmt(item.cumulative_variance * 100)}%`])} />}
      {id === 'cbsem_pca' && (section == null || section === index * 2) && <>
        {construct.adequacy_warning && <p className="standalone-analysis__note">{construct.adequacy_warning}</p>}
        {construct.adequacy && <AnalysisTable title="Sampling adequacy and sphericity" headers={['Statistic', 'Value']} rows={[
          ['Overall KMO', fmt(construct.adequacy.kmo)],
          ...(construct.adequacy.indicators || []).map((row: any) => [`MSA · ${row.indicator}`, fmt(row.msa)]),
          ['Bartlett χ²', fmt(construct.adequacy.bartlett?.chi_square)],
          ['Bartlett df', fmt(construct.adequacy.bartlett?.df)],
          ['Bartlett p-value', fmtP(construct.adequacy.bartlett?.p_value)],
        ]} />}
      </>}
      {id === 'cbsem_pca' && (section == null || section === index * 2 + 1) && <AnalysisTable title={`${name} · weights`} headers={['Indicator', ...components.map((item: any) => `Component ${item.component}`)]} rows={(components[0]?.loadings || []).map((loading: any, rowIndex: number) => [loading.indicator, ...components.map((item: any) => fmt(item.loadings?.[rowIndex]?.weight))])} />}
      {(section == null || section === index * 2 + 1) && <AnalysisTable title={`${name} · loadings`} headers={['Indicator', ...components.map((item: any) => `Component ${item.component}`)]} rows={(components[0]?.loadings || []).map((loading: any, rowIndex: number) => [loading.indicator, ...components.map((item: any) => fmt(item.loadings?.[rowIndex]?.loading))])} />}
    </React.Fragment>;
  })}</div>;
  return <p className="results-empty-note">This analysis is not available.</p>;
};

export const AnalysisRunDetails: React.FC<{ id: string; data: any }> = ({ id, data }) => {
  const run = data?.run_settings || data?.run_options || data?.options || {};
  const model = run.model || data?.settings || data?.original?.settings || {};
  const rows: Array<[string, unknown]> = [
    ['Calculation', standaloneAnalysisTitles[id] || id],
    ['Cases used', data?.n_samples ?? data?.original?.n_samples], ['Folds', data?.k_folds ?? run.k_folds],
    ['Repetitions', data?.repetitions ?? run.repetitions],
    ['Cases excluded', data?.dropped_rows], ['Iterations', data?.iterations],
    ['Subsamples', data?.requested_samples ?? data?.n_boot ?? run.n_boot ?? run.samples], ['Random seed', data?.seed ?? run.seed],
    ['Resamples completed', data?.successful_samples ?? data?.actual_samples],
    ['Resamples failed', data?.failed_samples ?? (data?.requested_samples != null && data?.successful_samples != null ? data.requested_samples - data.successful_samples : null)],
    ['Significance level', data?.nominal_alpha ?? run.alpha],
    ['Test type', data?.tails ?? run.tails], ['Direction', data?.direction ?? run.direction],
    ['Parallel processing', (data?.parallel ?? run.parallel) == null ? null : (data?.parallel ?? run.parallel) ? 'Enabled' : 'Disabled'],
    ['Convergence', data?.converged == null ? null : data.converged ? 'Converged' : 'Not converged'],
    ['Weighting scheme', model.inner_weighting], ['Maximum iterations', model.max_iter],
    ['Stop criterion', model.tolerance], ['Missing values', model.missing_treatment],
  ];
  return <table className="scientific-table"><thead><tr><th>Run detail</th><th>Value</th></tr></thead><tbody>{rows.filter(([, value]) => value != null).map(([name, value]) => <tr key={name}><td style={{ fontWeight: 600 }}>{name}</td><td>{String(value)}</td></tr>)}</tbody></table>;
};
