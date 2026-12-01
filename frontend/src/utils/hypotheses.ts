export type HypothesisDirection = '+' | '-' | '+/-';
export type HypothesisDecision = '' | 'supported' | 'not_supported' | 'inconclusive';

export interface Hypothesis {
  label: string;
  statement: string;
  direction: HypothesisDirection;
  decision: HypothesisDecision;
  evidence: string;
}

export type Hypotheses = Record<string, Hypothesis>;

export const hypothesisKey = (kind: 'path' | 'indirect', nodes: string[]) => JSON.stringify([kind, ...nodes]);

export const hypothesisDecisionLabels: Record<HypothesisDecision, string> = {
  '': 'Not recorded',
  supported: 'Supported',
  not_supported: 'Not supported',
  inconclusive: 'Inconclusive',
};

const finite = (value: unknown): number | undefined =>
  typeof value === 'number' && Number.isFinite(value) ? value : undefined;

export function getHypothesisEvidence(results: any, model?: any) {
  const inference = results?.significance ?? results?.bootstrap;
  const settings = inference?.settings;
  const alpha = finite(settings?.significance_level) ?? 0.05;
  const testedDirection: HypothesisDirection = settings?.tails === 'one' ? settings?.direction === 'negative' ? '-' : '+' : '+/-';
  const confidence = Number((100 * (1 - (testedDirection === '+/-' ? 1 : 2) * alpha)).toFixed(6));
  const methods: Record<string, string> = { percentile: 'percentile', bias_corrected: 'bias-corrected', bca: 'BCa', studentized: 'studentized' };
  const method = methods[settings?.ci_method];
  const intervalLabel = settings ? `${confidence}% ${method ? `${method} ` : ''}CI` : 'Confidence interval';
  const names = new Map<string, string>((model?.nodes ?? []).map((node: any) => [node.id, node.name || node.label || node.id]));
  const samples = finite(results?.sample_size ?? results?.n_samples ?? results?.n_observations);
  const draws = finite(inference?.actual_samples ?? inference?.n_boot);
  const parameters = inference?.parameter_summary ?? inference?.parameters ?? {};
  const rows = new Map<string, ReturnType<typeof makeRow>>();
  const makeKey = (kind: 'path' | 'indirect', nodes: string[]) => hypothesisKey(kind, nodes);

  function makeRow(kind: 'path' | 'indirect', nodes: string[], estimate: unknown, stats?: any, labels?: string[]) {
    const value = finite(estimate);
    const p = finite(stats?.p_value);
    const pValue = p !== undefined && p >= 0 && p <= 1 ? p : undefined;
    const lower = finite(stats?.ci_low ?? stats?.ci_lower ?? (!settings ? stats?.ci_percentile?.[0] ?? stats?.ci_bca?.[0] : undefined));
    const upper = finite(stats?.ci_high ?? stats?.ci_upper ?? (!settings ? stats?.ci_percentile?.[1] ?? stats?.ci_bca?.[1] : undefined));
    return {
      key: makeKey(kind, nodes),
      kind,
      path: nodes.map((id, i) => labels?.[i] || results?.construct_names?.[id] || names.get(id) || id).join(' → '),
      estimate: value, pValue, lower, upper,
      evidence: JSON.stringify([value, pValue, lower, upper, alpha, testedDirection, settings?.ci_method, settings?.seed, samples, draws]),
    };
  }

  const direct = results?.structural?.path_coefficients ?? results?.path_coefficients ?? {};
  for (const [to, predictors] of Object.entries(direct)) {
    if (typeof predictors !== 'object' || !predictors) continue;
    for (const [from, coefficient] of Object.entries(predictors)) {
      if (finite(coefficient) === undefined) continue;
      const row = makeRow('path', [from, to], coefficient, parameters[`path:${from}->${to}`]);
      rows.set(row.key, row);
    }
  }
  if (Array.isArray(inference?.paths)) for (const path of inference.paths) {
    if (typeof path.from !== 'string' || typeof path.to !== 'string') continue;
    const nodes = [path.from, path.to];
    const row = makeRow('path', nodes, path.original ?? rows.get(makeKey('path', nodes))?.estimate, path, [path.from_name, path.to_name]);
    rows.set(row.key, row);
  }
  const indirect = results?.effects_decomposition?.specific_indirect ?? results?.structural?.specific_indirect;
  if (Array.isArray(indirect)) for (const path of indirect) {
    const nodes = Array.isArray(path.path_nodes) ? path.path_nodes : typeof path.path === 'string' ? path.path.split(' -> ') : [];
    if (nodes.length < 3 || nodes.some((id: unknown) => typeof id !== 'string' || !id)) continue;
    const row = makeRow('indirect', nodes, path.effect ?? path.original_effect, parameters[`specific_indirect:${path.path ?? nodes.join(' -> ')}`]);
    rows.set(row.key, row);
  }
  const note = [
    samples !== undefined && `N = ${samples}.`,
    draws !== undefined && `Bootstrap resamples used = ${draws}.`,
    settings && `α = ${alpha} with a ${testedDirection === '+/-' ? 'two-sided' : testedDirection === '+' ? 'one-sided positive' : 'one-sided negative'} test.`,
  ].filter(Boolean).join(' ');

  function outcome(row: ReturnType<typeof makeRow>, direction: HypothesisDirection) {
    if (row.pValue === undefined || row.estimate === undefined) return inference ? 'Unavailable' : 'Pending bootstrap';
    if (testedDirection !== '+/-' && testedDirection !== direction) return 'Direction differs from test';
    const matches = direction === '+/-' || (direction === '+' ? row.estimate > 0 : row.estimate < 0);
    return row.pValue < alpha && matches ? 'Meets test criterion' : 'Does not meet test criterion';
  }
  return { rows: [...rows.values()], intervalLabel, testedDirection, note, outcome };
}
