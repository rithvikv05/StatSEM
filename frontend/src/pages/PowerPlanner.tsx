import React, { useEffect, useRef, useState } from 'react';
import AppSidebar from '../components/AppSidebar';
import { api } from '../utils/api';
import { PowerAnalysisSelect } from '../components/PowerAnalysisSelect';
import { PlannerEffectSize } from '../components/PlannerEffectSize';
import { PlannerTetrachoricEffect } from '../components/PlannerTetrachoricEffect';
import PlannerTestPicker from '../components/PlannerTestPicker';
import Checkbox from '../components/Checkbox';
import PlannerDistributionCalculator from '../components/PlannerDistributionCalculator';
import './power-planner.css';

type Plan = { predictor_values:string;predictor_weights:string; tetrachoric_method:string; r2_method:string; exact_ordering:string; moment_p1:string;moment_p2:string;moment_p3:string;moment_joint:string; exact_through:string; manova_statistic:string;manova_algorithm:string;population_trace:string; null_measure:string; null_ratio:string; rank_efficiency:string; rank_method:string; relative_sd:string; null_difference: string; predictor_mean_2:string; ordering:string; variance_method:string; denominator_df:string; alternative_sd:string; lower_x:string;upper_x:string;rate_x:string; baseline:string; exposure:string; other_r2:string; predictor_law:string; predictor_mean:string; binary_probability:string; procedure:string; null_correlation: string; correlation_ab: string; correlation_ac: string; correlation_ad: string; correlation_bc: string; correlation_bd: string; null_r2: string; null_slope: string; predictor_sd: string; predictor_sd_2: string; outcome_sd: string; residual_sd: string; proportion_1: string; proportion_2: string; discordance: string; fixed_discordance: string; parent: string; continuity: string; direction: string; null_probability: string; balancing: string; measurements: string; correlation: string; epsilon: string; test: string; analysis_type: string; tails: string; effect_size: string; alpha: string; power: string; sample_size: string; group_1: string; group_2: string; beta_alpha_ratio: string; predictors: string; tested_predictors: string; groups: string; allocation_ratio: string; degrees_of_freedom: string; null_rmsea: string; alternative_rmsea: string; covariates: string; outcomes: string; wilks_lambda: string };
const defaults: Plan = { predictor_values:'0, 1, 2', predictor_weights:'', tetrachoric_method:'exact', r2_method:'exact', exact_ordering:'raw', moment_p1:'0.6',moment_p2:'0.5',moment_p3:'0.5',moment_joint:'0.4', exact_through:'', manova_statistic:'wilks', manova_algorithm:'os', population_trace:'0.2', null_measure:'difference', null_ratio:'1', rank_efficiency:'', rank_method:'lehmann', relative_sd:'1', null_difference: '0', predictor_mean_2:'0', ordering:'fisher', variance_method:'pooled', denominator_df:'24',alternative_sd:'1', lower_x:'0',upper_x:'1',rate_x:'1', baseline:'0.5', exposure:'1', other_r2:'0', predictor_law:'normal', predictor_mean:'0', binary_probability:'0.5', procedure:'corrected', null_correlation:'0', correlation_ab: '0.1', correlation_ac: '0', correlation_ad: '0', correlation_bc: '0.4', correlation_bd: '0', null_r2: '0', null_slope: '0', predictor_sd: '1', predictor_sd_2: '1', outcome_sd: '1', residual_sd: '1', proportion_1: '0.3', proportion_2: '0.6', discordance: '0.4', fixed_discordance: 'off', parent: 'normal', continuity: 'off', direction: 'increase', null_probability: '0.5', balancing: 'equal', measurements: '3', correlation: '0.5', epsilon: '1', test: 'regression', analysis_type: 'a_priori', tails: 'two', effect_size: '0.15', alpha: '0.05', power: '0.80', sample_size: '100', group_1: '50', group_2: '50', beta_alpha_ratio: '4', predictors: '3', tested_predictors: '3', groups: '3', allocation_ratio: '1', degrees_of_freedom: '1', null_rmsea: '0.05', alternative_rmsea: '0.08', covariates: '1', outcomes: '3', wilks_lambda: '0.8' };
const labels: Record<string, string> = { pearson_z: "Pearson correlation · Fisher z approximation", proportions_unconditional: 'Independent proportions · unconditional exact test', intercept_two:'Compare intercepts · parallel regression lines', manova_special:'MANOVA · main effect or interaction',manova_between:'Repeated-measures MANOVA · between groups',manova_within:'Repeated-measures MANOVA · within subjects',manova_interaction:'Repeated-measures MANOVA · group by occasion', factorial_ancova:'Factorial ANCOVA · main effect or interaction', regression_coefficient:'Multiple regression · single coefficient', proportions_z:'Independent proportions · z test', binomial_generic:'Generic binomial test · specified probabilities', generic_f:'Generic F test · specified noncentrality',generic_chi:'Generic χ² test · specified noncentrality',generic_z:'Generic z test · specified alternative distribution', tetrachoric:'Tetrachoric correlation · two binary variables', logistic_power:'Logistic regression · odds ratio', poisson_power:'Poisson regression · rate ratio', pearson_exact:'Pearson correlation · exact test against a constant', dependent_shared: 'Dependent correlations · shared variable', dependent_distinct: 'Dependent correlations · four variables', random_regression: 'Multiple regression · random predictors', slope_one: 'Simple regression · slope against a constant', slope_two: 'Compare two independent regression slopes', generic_t: 'Generic t test · specified noncentrality', fisher_exact: 'Fisher’s exact test · independent proportions', mcnemar: 'McNemar · paired binary outcomes', wilcoxon_one: 'Wilcoxon signed-rank · one sample', wilcoxon_paired: 'Wilcoxon signed-rank · paired', mann_whitney: 'Wilcoxon–Mann–Whitney · independent groups', exact_proportion: 'Exact binomial · one proportion', exact_sign: 'Exact sign test · non-tied pairs', variance_one: 'Compare a variance with a reference value', variance_ratio: 'Compare two independent variances', point_biserial: 'Point-biserial correlation', correlation_two: 'Compare two independent Pearson correlations', factorial_anova: 'Factorial ANOVA · main effect or interaction', rm_within: 'Repeated measures · within subjects', rm_between: 'Repeated measures · between subjects', rm_interaction: 'Repeated measures · within–between interaction', hotelling_one: 'One-sample Hotelling T²', hotelling_two: 'Two-sample Hotelling T²', regression: 'Multiple regression · F test', anova: 'One-way ANOVA · omnibus', ancova: 'One-way ANCOVA · adjusted group effect', manova: 'One-way MANOVA · Wilks’ lambda', mancova: 'One-way MANCOVA · adjusted Wilks’ lambda', cbsem: 'CB-SEM · RMSEA close-fit test', pls_sem: 'PLS-SEM · smallest structural path', independent_t: 'Independent samples t-test', paired_t: 'Paired samples t-test', one_sample_t: 'One-sample t-test', independent_z: 'Independent means · z-test', one_sample_z: 'One-sample mean · z-test', chi_square: 'Chi-square goodness of fit or independence' };

const repeatedManova = ['manova_between','manova_within','manova_interaction'];
const aPrioriOnly = ['cbsem', 'pls_sem'];
const hotelling = ['hotelling_one', 'hotelling_two'];
const rankTests = ['wilcoxon_one','wilcoxon_paired','mann_whitney'];
const independentGroups = ['proportions_unconditional','intercept_two','proportions_z','slope_two','fisher_exact','mann_whitney','variance_ratio', 'correlation_two', 'independent_t', 'independent_z', 'hotelling_two'];
const repeated = ['rm_within', 'rm_between', 'rm_interaction'];
const balancedGroups = [...repeatedManova,'manova_special',...repeated, 'factorial_ancova', 'factorial_anova', 'anova', 'ancova', 'manova', 'mancova'];
const withCovariates = ['factorial_ancova','ancova', 'mancova'];
const multivariate = [...repeatedManova,'manova_special','manova', 'mancova'];
const effectFields: Record<string, [string, string]> = {
  tetrachoric: ['Alternative latent correlation','Correlation of the latent normal variables under the alternative.'],
  logistic_power: ['Odds ratio', 'Odds ratio for a one-unit increase in the predictor.'],
  poisson_power: ['Rate ratio', 'Rate ratio for a one-unit increase in the predictor.'],
  pearson_z: ['Alternative correlation', 'Population Pearson correlation under the alternative hypothesis.'],
  pearson_exact: ['Alternative correlation', 'Population Pearson correlation under the alternative hypothesis.'],
  dependent_shared: ['Comparison correlation A–C', 'Compare A–C with A–B in the same participants.'],
  dependent_distinct: ['Comparison correlation C–D', 'Compare C–D with A–B in the same participants.'],
  random_regression: ['Alternative population R²', 'Squared multiple correlation under the alternative hypothesis.'],
  intercept_two: ['Absolute intercept difference','Vertical separation between two parallel regression lines.'],
  slope_one: ['Alternative slope', 'Expected change in outcome per unit of predictor.'],
  slope_two: ['Absolute slope difference', 'Expected magnitude of the difference between the two regression slopes.'],
  generic_f: ['Noncentrality λ','Noncentrality of the alternative F distribution.'],
  generic_chi: ['Noncentrality λ','Noncentrality of the alternative χ² distribution.'],
  generic_z: ['Alternative mean','Mean of the alternative normal distribution in null SD units.'],
  generic_t: ['Noncentrality δ', 'Signed noncentrality under the alternative. Sensitivity returns its detectable magnitude.'],
  binomial_generic: ['Alternative event probability', 'Probability of an event under the alternative hypothesis.'],
  exact_proportion: ['Probability difference g', 'Alternative probability minus null probability.'],
  exact_sign: ['Probability difference g', 'Probability of a positive difference among non-tied pairs minus 0.5.'],
  variance_one: ['Variance ratio', 'Alternative variance divided by the reference variance. Sensitivity returns the detectable ratio above one.'],
  variance_ratio: ['Variance ratio', 'Group 1 variance divided by group 2 variance. Sensitivity returns the detectable ratio above one.'],
  mcnemar: ['Odds ratio', 'Ratio of the two discordant-pair probabilities (p12 / p21).'],
  point_biserial: ['Absolute correlation |ρ|', 'Population correlation between a binary variable and a continuous variable.'],
  correlation_two: ['Effect size q', 'Difference between Fisher-transformed correlations. One-sided power assumes the predicted direction.'],
  hotelling_one: ['Mahalanobis distance Δ', 'Distance from the hypothesized mean vector in covariance-adjusted units.'],
  hotelling_two: ['Mahalanobis distance Δ', 'Distance between group mean vectors using their common within-group covariance.'],
  regression_coefficient: ['Partial effect size f²','Incremental R² attributable to the predictor divided by unexplained variance in the full model.'],
  regression: ['Effect size f²', 'Cohen’s f² for the predictors tested, conditional on any others.'],
  ...Object.fromEntries([...repeated, 'factorial_anova'].map(id => [id, ['Effect size f', 'Cohen’s f for the tested effect using marginal within-group variance.'] as [string,string]])),
  anova: ['Effect size f', 'Cohen’s f across groups.'],
  factorial_ancova: ['Adjusted effect size f','Effect for the tested main effect or interaction using the common residual SD after covariate adjustment.'],
  ancova: ['Adjusted Cohen’s f', 'Adjusted group mean dispersion divided by the residual SD. Use the effect conditional on covariates in the planned design.'],
  pls_sem: ['Smallest absolute standardized path', 'Specify the smallest path coefficient of interest. The method assumes one prespecified direction.'],
  chi_square: ['Effect size w', 'Cohen’s w for the chi-square test.'],
  wilcoxon_one: ['Standardized shift d', 'Absolute location shift divided by the population SD.'],
  wilcoxon_paired: ['Standardized paired shift d', 'Absolute location shift of paired differences divided by their SD.'],
  mann_whitney: ['Standardized shift d', 'Absolute group location shift divided by the group 1 SD.'],
  paired_t: ['Effect size d', 'Mean difference divided by the SD of paired differences.'],
};

export default function PowerPlanner() {
  const [plan, setPlan] = useState<Plan>(() => { try { return { ...defaults, ...JSON.parse(sessionStorage.getItem('statsem-study-planner') || '{}') }; } catch { return defaults; } });
  const [result, setResult] = useState<any>(() => { try { return JSON.parse(sessionStorage.getItem('statsem-study-planner-result') || 'null'); } catch { return null; } });
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const requestVersion = useRef(0);
  const lastPayload = useRef<Record<string, unknown> | null>(null);
  const [curveSizes, setCurveSizes] = useState('');
  const [curveParameter, setCurveParameter] = useState('');
  const [curveValues, setCurveValues] = useState('');
  const curveParameters: Record<string, string> = {alpha:'Alpha',effect_size:effectFields[plan.test]?.[0] ?? 'Effect size',wilks_lambda:'Wilks’ lambda',population_trace:'Population trace',proportion_2:'Group 2 event probability'};
  const curveColors = ['var(--color-accent)', '#c35235', '#238560', '#8660bd', '#a07117'];
  const [curveBusy, setCurveBusy] = useState(false);
  const [curveError, setCurveError] = useState('');
  const curveVersion = useRef(0);
  useEffect(() => { try { sessionStorage.setItem('statsem-study-planner', JSON.stringify(plan)); } catch { /* Storage can be unavailable. */ } }, [plan]);
  useEffect(() => { try { sessionStorage.setItem('statsem-study-planner-result', JSON.stringify(result)); } catch { /* Storage can be unavailable. */ } }, [result]);
  const statisticLabel = plan.manova_statistic === 'wilks' ? 'Wilks’ lambda' : plan.manova_statistic === 'pillai' ? 'Pillai’s trace' : 'Hotelling–Lawley trace';
  const glm = ['logistic_power','poisson_power'].includes(plan.test);
  const glmChiSquare = glm && ['expected_lr','expected_wald'].includes(plan.procedure);
  const glmFields = {lower_x:'Lower predictor bound',upper_x:'Upper predictor bound',rate_x:plan.predictor_law === 'exponential' ? 'Exponential rate' : 'Poisson mean',baseline:plan.test === 'logistic_power' ? 'Baseline event probability' : 'Baseline event rate',exposure:'Mean exposure',other_r2:'R² with other predictors',predictor_mean:plan.predictor_law === 'lognormal' ? 'Log-scale mean' : 'Predictor mean',predictor_sd:plan.predictor_law === 'lognormal' ? 'Log-scale SD' : 'Predictor SD',binary_probability:'Predictor prevalence'};
  const glmInputs: (keyof typeof glmFields)[] = glm ? ['baseline',...(plan.procedure === 'expected_lr' ? [] : ['other_r2' as const]),...(plan.test === 'poisson_power' ? ['exposure' as const] : []),...(plan.predictor_law === 'empirical' ? [] : plan.predictor_law === 'binary' ? ['binary_probability' as const] : plan.predictor_law === 'uniform' ? ['lower_x','upper_x'] as const : ['poisson','exponential'].includes(plan.predictor_law) ? ['rate_x'] as const : ['predictor_mean','predictor_sd'] as const)] : [];
  const corrInputs = plan.test === 'dependent_shared' ? ['correlation_ab','correlation_bc'] as const : plan.test === 'dependent_distinct' ? ['correlation_ab','correlation_ac','correlation_ad','correlation_bc','correlation_bd'] as const : [] as const;
  const corrLabel = (key: string) => 'Correlation ' + key.slice(-2).toUpperCase().split('').join('–');
  const slopeInputs = plan.test === 'intercept_two' ? ['predictor_mean','predictor_mean_2','predictor_sd','predictor_sd_2','residual_sd'] as const : plan.test === 'slope_one' ? ['null_slope','predictor_sd','outcome_sd'] as const : plan.test === 'slope_two' ? ['predictor_sd','predictor_sd_2','residual_sd'] as const : [] as const;
  const slopeLabels = {predictor_mean:'Group 1 predictor mean',predictor_mean_2:'Group 2 predictor mean', null_slope:'Null slope',predictor_sd:'Predictor SD',predictor_sd_2:'Group 2 predictor SD',outcome_sd:'Marginal outcome SD',residual_sd:'Common residual SD' };
  const fisherTest = plan.test === 'fisher_exact';
  const unconditional = plan.test === 'proportions_unconditional';
  const pairProportions = unconditional || fisherTest || plan.test === 'proportions_z';
  const rankTest = rankTests.includes(plan.test);
  const manualRank = rankTest && plan.rank_method === 'manual';
  const exactTest = ['binomial_generic','exact_sign','exact_proportion','mcnemar'].includes(plan.test);
  const varianceTest = ['variance_one','variance_ratio'].includes(plan.test);
  const varianceStatistic = plan.test === 'variance_one' ? 'χ²' : 'F';
  const repeatedMeasures = repeated.includes(plan.test);
  const update = (key: keyof Plan, value: string) => { requestVersion.current++; setBusy(false); setPlan(previous => ({ ...previous, [key]: value, ...(key === 'predictor_law' && previous.procedure === 'hsieh' && !['normal','binary'].includes(value) ? {procedure:'corrected'} : {}) })); setResult(null); setError(''); };
  const selectTest = (test: string) => {
    requestVersion.current++;
    setBusy(false);
    const effectSizes: Record<string, string> = { generic_f:'2.5',generic_chi:'2.5',generic_z:'1',tetrachoric:'0.25',binomial_generic:'0.65', logistic_power:'1.5',poisson_power:'1.3', mcnemar: '0.25', variance_ratio: '1.5', variance_one: '1.5', exact_proportion: '0.15', exact_sign: '0.15', regression: '0.15', anova: '0.25', ancova: '0.25', pls_sem: '0.20', chi_square: '0.3' };
    const effectSize = effectSizes[test] ?? '0.5';
    setPlan(previous => ({
      ...previous, test, effect_size: effectSize, procedure: (test === 'logistic_power' && previous.procedure === 'signorini') || (test === 'poisson_power' && previous.procedure === 'hsieh') ? 'corrected' : previous.procedure,
      analysis_type: rankTests.includes(test) && previous.rank_method === 'manual' && previous.analysis_type === 'sensitivity' ? 'post_hoc' : test.startsWith('generic_') && previous.analysis_type === 'a_priori' ? 'post_hoc' : aPrioriOnly.includes(test) || (['proportions_unconditional','fisher_exact','mcnemar'].includes(test) && !['post_hoc','a_priori'].includes(previous.analysis_type)) || (['binomial_generic','exact_sign','exact_proportion'].includes(test) && !['post_hoc','a_priori','sensitivity'].includes(previous.analysis_type)) ? 'a_priori' : previous.analysis_type,
      degrees_of_freedom: test === 'cbsem' ? '20' : test === 'chi_square' ? defaults.degrees_of_freedom : previous.degrees_of_freedom,
    }));
    setResult(null);
    setError('');
  };
  const run = async () => {
    setBusy(true); setResult(null); setError('');
    const version = ++requestVersion.current;
    try {
      const numeric = (key: Exclude<keyof Plan, 'test' | 'tails' | 'analysis_type'>) => {
        if (!plan[key].trim()) throw new Error('Complete all required fields.');
        const value = Number(plan[key]);
        if (!Number.isFinite(value)) throw new Error('Enter valid numeric values.');
        return value;
      };
      const payload: Record<string, unknown> = { test: plan.test, tails: glmChiSquare ? 'two' : plan.tails, analysis_type: plan.analysis_type };
      for (const key of glmInputs) payload[key]=numeric(key);
      if (glm && plan.predictor_law === 'empirical') {
        const list = (value: string) => value.split(',').map(part => part.trim() ? Number(part) : null);
        payload.predictor_values = list(plan.predictor_values);
        if (plan.predictor_weights.trim()) payload.predictor_weights = list(plan.predictor_weights);
      }
      if (glm) {if (plan.procedure === 'expected_lr') payload.other_r2 = 0; payload.procedure=plan.procedure; payload.predictor_law=plan.predictor_law; payload.direction=plan.direction;}
      for (const key of corrInputs) payload[key] = numeric(key);
      if (corrInputs.length) payload.direction = plan.direction;
      for (const key of slopeInputs) payload[key] = numeric(key);
      if (plan.test === 'slope_one') payload.direction = plan.direction;
      if (unconditional) {
        payload.null_measure = plan.null_measure;
        const equalNull = plan.null_measure === 'difference' ? Number(plan.null_difference) === 0 : Number(plan.null_ratio) === 1;
        payload.exact_ordering = equalNull ? plan.exact_ordering : 'raw';
        if (plan.exact_through.trim()) payload.exact_through = numeric('exact_through');
        if (plan.null_measure === 'difference') payload.null_difference = numeric('null_difference');
        else payload.null_ratio = numeric('null_ratio');
      }
      if (fisherTest) payload.ordering=plan.ordering;
      if (pairProportions || plan.test === 'tetrachoric') { payload.proportion_1=numeric('proportion_1'); if (plan.analysis_type !== 'sensitivity' || plan.test === 'tetrachoric') payload.proportion_2=numeric('proportion_2'); }
      if (plan.test === 'proportions_z') {payload.variance_method=plan.variance_method; payload.continuity=plan.continuity==='on'; payload.direction=plan.direction;}
      if (!manualRank && !pairProportions && plan.analysis_type !== 'sensitivity' && plan.test !== 'cbsem' && !multivariate.includes(plan.test)) payload.effect_size = numeric('effect_size');
      if (!['criterion','compromise'].includes(plan.analysis_type)) payload.alpha = numeric('alpha');
      if (['a_priori','sensitivity','criterion'].includes(plan.analysis_type)) payload.power = numeric('power');
      if (plan.analysis_type === 'compromise') payload.beta_alpha_ratio = numeric('beta_alpha_ratio');
      if (plan.analysis_type !== 'a_priori') {
        if (independentGroups.includes(plan.test)) { payload.group_1 = numeric('group_1'); payload.group_2 = numeric('group_2'); payload.sample_size = Number(payload.group_1) + Number(payload.group_2); }
        else payload.sample_size = numeric('sample_size');
      }
      if (plan.test === 'regression_coefficient') payload.predictors=numeric('predictors');
      if (plan.test === 'regression') { payload.predictors = numeric('predictors'); payload.tested_predictors = numeric('tested_predictors'); }
      if (['pearson_z','pearson_exact','tetrachoric'].includes(plan.test)) { payload.null_correlation=numeric('null_correlation'); payload.direction=plan.direction; }
      if (plan.test === 'tetrachoric') payload.tetrachoric_method = plan.tetrachoric_method;
      if (plan.test === 'random_regression') { payload.predictors=numeric('predictors'); payload.null_r2=numeric('null_r2'); payload.r2_method=plan.r2_method; payload.direction=plan.direction; }
      if (plan.test === 'mcnemar') { payload.discordance = numeric('discordance'); payload.fixed_discordance = plan.fixed_discordance === 'on'; }
      if (rankTest) {
        payload.rank_method = plan.rank_method;
        if (plan.test === 'mann_whitney' && plan.rank_method === 'lehmann') payload.relative_sd = numeric('relative_sd');
        if (plan.rank_method === 'are' && plan.rank_efficiency.trim()) payload.rank_efficiency = numeric('rank_efficiency');
      }
      if (manualRank) {
        for (const key of ['moment_p1','moment_p2','moment_p3'] as const) payload[key] = numeric(key);
        if (plan.test !== 'mann_whitney') payload.moment_joint = numeric('moment_joint');
      }
      if (rankTest) { payload.parent = plan.parent; payload.continuity = plan.continuity === 'on'; }
      if (exactTest) { payload.direction = plan.direction; payload.balancing = plan.balancing; if (['binomial_generic','exact_proportion'].includes(plan.test)) payload.null_probability = numeric('null_probability'); }
      if (repeatedMeasures) {
        payload.measurements = numeric('measurements');
        payload.correlation = numeric('correlation');
        if (plan.test !== 'rm_between') payload.epsilon = numeric('epsilon');
      }
      if (balancedGroups.includes(plan.test)) payload.groups = numeric('groups');
      if (withCovariates.includes(plan.test)) payload.covariates = numeric('covariates');
      if (hotelling.includes(plan.test)) payload.outcomes = numeric('outcomes');
      if (repeatedManova.includes(plan.test)) payload.measurements = numeric('measurements');
      if (multivariate.includes(plan.test)) {
        payload.outcomes = numeric('outcomes');
        payload.manova_statistic = plan.manova_statistic;
        payload.manova_algorithm = plan.manova_algorithm;
        if (plan.analysis_type !== 'sensitivity') {
          const key = plan.manova_statistic === 'wilks' ? 'wilks_lambda' : 'population_trace';
          payload[key] = numeric(key);
        }
      }
      if (plan.test === 'cbsem') {
        payload.null_rmsea = numeric('null_rmsea');
        payload.alternative_rmsea = numeric('alternative_rmsea');
      }
      if (plan.test === 'generic_f') payload.denominator_df = numeric('denominator_df');
      if (plan.test === 'generic_z') payload.alternative_sd = numeric('alternative_sd');
      if (plan.analysis_type === 'a_priori' && independentGroups.includes(plan.test)) payload.allocation_ratio = numeric('allocation_ratio');
      if (['generic_f','generic_chi','generic_t','chi_square', 'cbsem','factorial_anova','factorial_ancova','manova_special'].includes(plan.test)) payload.degrees_of_freedom = numeric('degrees_of_freedom');
      const output = await api.planPower(payload);
      if (version === requestVersion.current) {
        lastPayload.current = payload;
        setCurveSizes('');
        setCurveParameter('');
        setCurveValues('');
        setCurveError('');
        curveVersion.current++;
        setCurveBusy(false);
        setResult(output);
      }
    } catch (err) { if (version === requestVersion.current) setError(err instanceof Error ? err.message : 'Could not calculate sample size'); }
    finally { if (version === requestVersion.current) setBusy(false); }
  };
  const plotPower = async () => {
    if (!lastPayload.current || !result) return;
    const design = { ...lastPayload.current, alpha: result.alpha };
    const sample_sizes = curveSizes.split(',').map(size => size.trim() ? Number(size) : null);
    const allocation_ratio = result.group_1 && result.group_2
      ? Number(result.group_2) / Number(result.group_1)
      : undefined;
    const request = requestVersion.current;
    const id = ++curveVersion.current;
    setCurveBusy(true);
    setCurveError('');
    try {
      const output = await api.planPower({
        test: 'power_curve', design, sample_sizes, allocation_ratio,
        ...(curveParameter ? {parameter:curveParameter, values:curveValues.split(',').map(value => value.trim() ? Number(value) : null)} : {}),
      });
      if (request === requestVersion.current && id === curveVersion.current) {
        setResult((previous: Record<string, unknown>) => ({ ...previous, curve: output.curve, curveSeries: output.series }));
      }
    } catch (err) {
      if (request === requestVersion.current && id === curveVersion.current) {
        setCurveError(err instanceof Error ? err.message : 'Could not calculate the curve');
      }
    } finally {
      if (id === curveVersion.current) setCurveBusy(false);
    }
  };
  const input = (key: Exclude<keyof Plan, 'test' | 'tails' | 'analysis_type'>, label: string, help: string) => <label className="power-planner__field"><span>{label}</span><input className="settings-input" type="number" step="any" value={plan[key]} onChange={e => update(key, e.target.value)} /><small>{help}</small></label>;
  const exportCsv = () => {
    if (!result) return;
    const fields: Array<[string, unknown]> = [['Test', labels[plan.test]], ['Analysis type', result.analysis_type], ['Effect size', result.null_rmsea == null ? result.effect_size : undefined], ['Alpha', result.alpha], ['Target power', result.target_power], ['Beta / alpha ratio', result.beta_alpha_ratio], ['Beta', result.beta], ['Alternative', result.tails], ['Total sample size', result.sample_size], ['Group 1', result.group_1], ['Group 2', result.group_2], ['Per group', result.per_group], ['Achieved power', result.achieved_power], ['Numerator df', result.df1], ['Denominator df', result.df2], ['Critical t', result.critical_t], ['Critical F', result.critical_f], ['Critical z', result.critical_z], ['Critical chi-square', result.critical_chi_square], ['Noncentrality parameter', result.noncentrality]];
    if (plan.test === 'regression_coefficient') fields.push(['Total predictors',plan.predictors]);
    if (plan.test === 'regression') fields.push(['Total predictors', plan.predictors], ['Tested predictors', plan.tested_predictors]);
    if (plan.test === 'tetrachoric') fields.push(['Marginal probability X',plan.proportion_1],['Marginal probability Y',plan.proportion_2],['Null standard error',result.standard_error],['Approximate null correlation',result.null_statistic],['Approximate alternative correlation',result.alternative_statistic]);
    if (['pearson_z','pearson_exact','tetrachoric'].includes(plan.test)) fields.push(['Null correlation',result.null_value],['Lower critical r',result.lower_critical],['Upper critical r',result.upper_critical]);
    if (plan.test === 'random_regression') fields.push(['Predictors',plan.predictors],['Null population R²',result.null_r2],['Lower critical R²',result.lower_critical],['Upper critical R²',result.upper_critical]);
    if (balancedGroups.includes(plan.test)) fields.push(['Groups', plan.groups]);
    if (withCovariates.includes(plan.test)) fields.push(['Covariates', plan.covariates]);
    if (repeatedMeasures) {
      fields.push(['Measurements', plan.measurements], ['Repeated-measure correlation', plan.correlation]);
      if (plan.test !== 'rm_between') fields.push(['Nonsphericity correction', plan.epsilon]);
    }
    if (plan.test === 'mcnemar') fields.push(['Discordant proportion',result.discordance],['p12',result.p12],['p21',result.p21]);
    for (const key of glmInputs) fields.push([glmFields[key],plan[key]]);
    if (plan.test === 'generic_z') fields.push(['Alternative distribution SD',plan.alternative_sd]);
    if (glm) fields.push(['Predictor distribution',plan.predictor_law]);
    if (glm && plan.predictor_law === 'empirical') fields.push(['Predictor values',plan.predictor_values],['Predictor weights',plan.predictor_weights || 'Equal']);
    for (const key of corrInputs) fields.push([corrLabel(key),plan[key]]);
    for (const key of slopeInputs) fields.push([slopeLabels[key], plan[key]]);
    if (plan.test === 'proportions_z') fields.push(['Variance method',result.variance_method],['Continuity correction',result.continuity]);
    if (fisherTest) fields.push(['Two-sided table ordering',result.ordering]);
    if (unconditional) fields.push(['Exact ordering',result.exact_ordering],['Exact through N',result.exact_through],['Null measure',result.null_measure],['Null value',result.null_difference ?? result.null_ratio],['Upper bound on attained alpha',result.size_upper_bound]);
    if (pairProportions) fields.push(['Group 1 event probability',result.proportion_1],['Group 2 event probability',result.proportion_2]);
    if (plan.test === 'mann_whitney') fields.push(['Relative SD',result.relative_sd],['Relative efficiency',result.efficiency]);
    if (rankTest) fields.push(['Parent distribution',result.parent],['Continuity correction',result.continuity],...Object.entries(result.moments || {}));
    if (exactTest) fields.push(['Null probability',result.null_probability],['Alternative probability',result.alternative_probability],['Actual alpha',result.actual_alpha],['Lower rejection count',result.lower_critical],['Upper rejection count',result.upper_critical],['Tail allocation',result.balancing]);
    if (varianceTest) fields.push([`Lower critical ${varianceStatistic}`, result.lower_critical], [`Upper critical ${varianceStatistic}`, result.upper_critical]);
    if (hotelling.includes(plan.test)) fields.push(['Outcomes', plan.outcomes]);
    if (repeatedManova.includes(plan.test)) fields.push(['Repeated occasions',plan.measurements]);
    if (['manova_special','factorial_anova','factorial_ancova'].includes(plan.test)) fields.push(['Tested effect df',plan.degrees_of_freedom]);
    if (multivariate.includes(plan.test)) fields.push(['Outcomes', plan.outcomes], ['Multivariate statistic',result.manova_statistic],['Approximation',result.manova_algorithm],[statisticLabel,result.wilks_lambda ?? result.population_trace]);
    if (plan.test === 'cbsem') fields.push(['Null RMSEA', result.null_rmsea], ['Alternative RMSEA', result.alternative_rmsea], ['Null noncentrality', result.null_noncentrality]);
    fields.push(['Method', result.method], ['Assumptions', result.assumptions]);
    const rows: unknown[][] = fields.filter(([, value]) => value != null);
    if (Array.isArray(result.curve) && result.curve.length) {
      rows.push([], ['Series', 'Total sample size', 'Achieved power', 'Group 1', 'Group 2']);
      for (const series of result.curveSeries ?? [{points:result.curve}]) {
        const label = series.parameter ? curveParameters[series.parameter] + ' = ' + series.value : '';
        for (const point of series.points) rows.push([label,point.sample_size,point.power,point.group_1,point.group_2]);
      }
    }
    const csv = rows.map(row => row.map(value => '"' + String(value ?? '').replaceAll('"', '""') + '"').join(',')).join('\r\n');
    const url=URL.createObjectURL(new Blob([csv],{type:'text/csv;charset=utf-8'})); const link=document.createElement('a'); link.href=url; link.download='study-plan.csv'; link.click(); setTimeout(() => URL.revokeObjectURL(url),1000);
  };
  return <div className="app-body"><AppSidebar activeNav="workspace" /><main className="ws-main power-planner__main"><div className="ws-inner">
    <header className="ws-header"><div className="ws-header__left"><h1 className="ws-title-editable power-planner__title">Study Planner</h1></div></header>
    <div className="power-planner">
      <div className="power-planner__layout">
        <section className="power-planner__panel"><header className="power-planner__panel-header"><h2>Study design</h2></header>
          <PlannerTestPicker value={plan.test} labels={labels} onChange={selectTest} />
          {aPrioriOnly.includes(plan.test)
            ? <p className="power-planner__note">A priori sample size</p>
            : <PowerAnalysisSelect fixedSample={plan.test.startsWith('generic_')} hideSensitivity={manualRank || unconditional || fisherTest || plan.test === 'mcnemar'} basicOnly={unconditional || exactTest || fisherTest} value={plan.analysis_type} onChange={value => update('analysis_type', value)} />}
          {pairProportions ? <>{unconditional && <><label className="power-planner__field"><span>Null hypothesis</span><select className="settings-select" value={plan.null_measure} onChange={e => update('null_measure', e.target.value)}><option value="difference">Risk difference</option><option value="risk_ratio">Risk ratio</option><option value="odds_ratio">Odds ratio</option></select></label>
            {plan.null_measure === 'difference' ? input('null_difference','Null risk difference','Group 2 probability minus group 1 probability.') : input('null_ratio',plan.null_measure === 'risk_ratio' ? 'Null risk ratio' : 'Null odds ratio','Group 2 relative to group 1.')}</>}{unconditional && (plan.null_measure === 'difference' ? Number(plan.null_difference) === 0 : Number(plan.null_ratio) === 1) && <label className="power-planner__field"><span>Exact table ordering</span><select className="settings-select" value={plan.exact_ordering} onChange={e => update('exact_ordering',e.target.value)}>
            <option value="raw">Risk difference</option><option value="pooled">Pooled z / Mantel–Haenszel</option><option value="pooled_cc">Pooled z with continuity correction</option><option value="unpooled">Unpooled z</option><option value="unpooled_cc">Unpooled z with continuity correction</option><option value="likelihood">Likelihood ratio</option><option value="t">Pooled t</option>
          </select></label>}{unconditional && input('exact_through','Use exact calculation through total N','Optional cutoff from 0 to 120. Above it, use the normal approximation. Leave blank for exact only.')}{input('proportion_1','Group 1 event probability','Expected event probability in the first group.')}{plan.analysis_type !== 'sensitivity' && input('proportion_2','Group 2 event probability','Expected event probability in the second group.')}</> : plan.test === 'cbsem' ? <>
            {input('degrees_of_freedom', 'Model degrees of freedom', 'Degrees of freedom of the proposed covariance model.')}
            <div className="power-planner__row">
              {input('null_rmsea', 'Null RMSEA', 'Largest RMSEA considered close fit. Use 0 to test exact fit.')}
              {input('alternative_rmsea', 'Alternative RMSEA', 'Larger population RMSEA the study should detect.')}
            </div>
          </> : multivariate.includes(plan.test)
            ? <><label className="power-planner__field"><span>Multivariate statistic</span><select className="settings-select" value={plan.manova_statistic} onChange={e => update('manova_statistic',e.target.value)}><option value="wilks">Wilks’ lambda</option><option value="pillai">Pillai’s trace</option><option value="hlt1">Hotelling–Lawley T₁</option><option value="hlt2">Hotelling–Lawley T₂</option></select></label>
            <label className="power-planner__field"><span>Power approximation</span><select className="settings-select" value={plan.manova_algorithm} onChange={e => update('manova_algorithm',e.target.value)}><option value="os">O’Brien–Shieh</option><option value="mp">Muller–Peterson</option></select></label>
            {plan.analysis_type !== 'sensitivity' && input(plan.manova_statistic === 'wilks' ? 'wilks_lambda' : 'population_trace', 'Population ' + statisticLabel, 'Population statistic for the selected effect and response contrasts.')}</>
            : !manualRank && plan.analysis_type !== 'sensitivity' && input('effect_size', ...(effectFields[plan.test] ?? ['Effect size d', 'Mean difference divided by the assumed common SD.']))}
          {['binomial_generic','exact_proportion'].includes(plan.test) && input('null_probability', 'Null probability', 'Reference event probability between zero and one.')}
          {exactTest && plan.analysis_type === 'sensitivity' && <label className="power-planner__field">Alternative probability<select className="settings-select" value={plan.direction} onChange={e => update('direction',e.target.value)}><option value="increase">Above null</option><option value="decrease">Below null</option></select></label>}
          {plan.test === 'mcnemar' && <>{input('discordance','Proportion of discordant pairs','Probability that the two binary responses in a pair differ.')}<div className="power-planner__check"><Checkbox id="planner-fixed_discordance" checked={plan.fixed_discordance === 'on'} onChange={checked => update('fixed_discordance', checked ? 'on' : 'off')} /><label htmlFor="planner-fixed_discordance">Approximate with a fixed discordance count</label></div></>}
          {rankTest && <label className="power-planner__field"><span>Rank power method</span><select className="settings-select" value={plan.rank_method} onChange={e => { if (e.target.value === 'manual' && plan.analysis_type === 'sensitivity') update('analysis_type','post_hoc'); update('rank_method',e.target.value); }}><option value="lehmann">Lehmann normal approximation</option><option value="are">Asymptotic relative efficiency</option><option value="manual">Specify rank moments</option></select></label>}
          {plan.test === 'mann_whitney' && plan.rank_method === 'lehmann' && input('relative_sd','Relative SD','Group 2 SD divided by group 1 SD. Use 1 for equal scales.')}
          {rankTest && plan.rank_method === 'are' && input('rank_efficiency','Relative efficiency override','Optional. Leave blank to use the efficiency of the selected parent distribution.')}
          {manualRank && (plan.test === 'mann_whitney' ? <>
            {input('moment_p1','P(Y > X)','Probability that a group 2 observation exceeds a group 1 observation.')}
            {input('moment_p2','Group 2 conditional second moment','Mean squared conditional win probability given a group 2 observation.')}
            {input('moment_p3','Group 1 conditional second moment','Mean squared conditional win probability given a group 1 observation.')}
          </> : <>
            {input('moment_p1','P(X > 0)','Probability of a positive observation or paired difference.')}
            {input('moment_p2','P(X + Y > 0)','Probability that the sum of two independent draws is positive.')}
            {input('moment_p3','P(X + Y > 0, X + Z > 0)','Probability that both sums sharing X are positive.')}
            {input('moment_joint','P(X > 0, X + Y > 0)','Joint probability of a positive first draw and a positive sum.')}
          </>)}
          {rankTest && !manualRank && <><label className="power-planner__field">Parent distribution<select className="settings-select" value={plan.parent} onChange={e => update('parent',e.target.value)}>{['normal','laplace','logistic','uniform'].map(key => <option key={key} value={key}>{key[0].toUpperCase()+key.slice(1)}</option>)}</select></label>
            {plan.rank_method !== 'are' && <div className="power-planner__check"><Checkbox id="planner-continuity" checked={plan.continuity === 'on'} onChange={checked => update('continuity', checked ? 'on' : 'off')} /><label htmlFor="planner-continuity">Apply continuity correction</label></div>}</>}
          {exactTest && plan.tails === 'two' && <label className="power-planner__field">Tail allocation<select className="settings-select" value={plan.balancing} onChange={e => update('balancing', e.target.value)}><option value="equal">Equal nominal tails</option><option value="minor">Allocate minor tail first</option><option value="closest">Closest attainable alpha</option></select></label>}
          {manualRank && <div className="power-planner__check"><Checkbox id="planner-continuity" checked={plan.continuity === 'on'} onChange={checked => update('continuity', checked ? 'on' : 'off')} /><label htmlFor="planner-continuity">Apply continuity correction</label></div>}
          {!manualRank && plan.analysis_type !== 'sensitivity' && <PlannerEffectSize key={plan.test} test={plan.test} apply={value => update('effect_size', String(value))} />}
          {plan.test === 'proportions_z' && <><label className="power-planner__field"><span>Variance for critical difference</span><select className="settings-select" value={plan.variance_method} onChange={e => update('variance_method',e.target.value)}><option value="pooled">Pooled</option><option value="unpooled">Unpooled</option></select></label><div className="power-planner__check"><Checkbox id="planner-continuity" checked={plan.continuity === 'on'} onChange={checked => update('continuity', checked ? 'on' : 'off')} /><label htmlFor="planner-continuity">Apply continuity correction</label></div></>}
          {fisherTest && plan.tails === 'two' && <label className="power-planner__field"><span>Exact table ordering</span><select className="settings-select" value={plan.ordering} onChange={e => update('ordering',e.target.value)}><option value="fisher">Conditional probability · Fisher</option><option value="pearson">Pearson χ²</option><option value="likelihood">Likelihood ratio</option></select></label>}
          {plan.test === 'regression_coefficient' && input('predictors','Total predictors','Include the tested predictor and covariates. Exclude the intercept.')}
          {glm && <><label className="power-planner__field"><span>Power approximation</span><select className="settings-select" value={plan.procedure} onChange={e => update('procedure',e.target.value)}><option value="corrected">Demidenko · variance corrected</option><option value="wald">Demidenko · uncorrected</option><option value="expected_wald">Expected information · Wald χ²</option><option value="expected_lr">Expected responses · likelihood-ratio χ²</option>{plan.test === 'logistic_power' && ['normal','binary'].includes(plan.predictor_law) && <option value="hsieh">Hsieh approximation</option>}{plan.test === 'poisson_power' && <option value="signorini">Signorini · null variance</option>}</select></label>
          <label className="power-planner__field"><span>Predictor distribution</span><select className="settings-select" value={plan.predictor_law} onChange={e => update('predictor_law',e.target.value)}><option value="normal">Normal</option><option value="binary">Binary</option><option value="uniform">Uniform</option><option value="exponential">Exponential</option><option value="lognormal">Lognormal</option><option value="empirical">Specified predictor values</option><option value="poisson">Poisson</option></select></label>
          {plan.predictor_law === 'empirical' && <>
            <label className="power-planner__field">Predictor values<input value={plan.predictor_values} onChange={e => update('predictor_values',e.target.value)} /><small>Enter 2 to 1,000 comma-separated numbers.</small></label>
            <label className="power-planner__field">Relative weights<input value={plan.predictor_weights} onChange={e => update('predictor_weights',e.target.value)} /><small>Optional comma-separated weights in the same order. Blank gives equal weights.</small></label>
          </>}
          {glmInputs.map(key => <React.Fragment key={key}>{input(key,glmFields[key],'')}</React.Fragment>)}</>}
          {corrInputs.map(key => <React.Fragment key={key}>{input(key,corrLabel(key),'Population correlation for this pair.')}</React.Fragment>)}
          {slopeInputs.map(key => <React.Fragment key={key}>{input(key,slopeLabels[key],key.startsWith('predictor_sd') ? 'Population SD of the fixed predictor values.' : '')}</React.Fragment>)}
          {plan.test === 'tetrachoric' && <>
            <label className="power-planner__field">Correlation method<select className="settings-select" value={plan.tetrachoric_method} onChange={e => update('tetrachoric_method',e.target.value)}>
              <option value="exact">Bivariate-normal cell probabilities</option><option value="bonett_price">Bonett–Price approximation</option>
            </select></label>
            {input('proportion_1','Marginal probability X','Expected proportion coded 1 on X.')}
            {input('proportion_2','Marginal probability Y','Expected proportion coded 1 on Y.')}
            {input('null_correlation','Null latent correlation','Correlation under the null hypothesis.')}
            <PlannerTetrachoricEffect key={plan.tetrachoric_method} method={plan.tetrachoric_method} sensitivity={plan.analysis_type === 'sensitivity'} apply={estimate => {
              update('proportion_1', String(estimate.proportion_1));
              update('proportion_2', String(estimate.proportion_2));
              if (plan.analysis_type !== 'sensitivity' && estimate.effect_size != null) update('effect_size', String(estimate.effect_size));
              if (plan.analysis_type !== 'a_priori' && estimate.sample_size != null) update('sample_size', String(estimate.sample_size));
            }} />
          </>}
          {['pearson_z','pearson_exact'].includes(plan.test) && input('null_correlation','Null population correlation','Hypothesized Pearson correlation, strictly between −1 and 1.')}
          {plan.test === 'random_regression' && <><label className="power-planner__field">Distribution method<select className="settings-select" value={plan.r2_method} onChange={e => update('r2_method',e.target.value)}><option value="exact">Exact sampling distribution</option><option value="lee">Lee three-cumulant F approximation</option></select></label>{input('null_r2','Null population R²','Squared multiple correlation under the null hypothesis.')}{input('predictors','Number of predictors','Exclude the intercept.')}</>}
          {(glm || ['tetrachoric','proportions_z','pearson_z','pearson_exact','slope_one','random_regression','dependent_shared','dependent_distinct'].includes(plan.test)) && plan.analysis_type === 'sensitivity' && <label className="power-planner__field"><span>Detectable direction</span><select className="settings-select" value={plan.direction} onChange={e => update('direction',e.target.value)}><option value="increase">Above null value</option><option value="decrease">Below null value</option></select></label>}
          {!glmChiSquare && [...rankTests,'proportions_unconditional','intercept_two','regression_coefficient','proportions_z','tetrachoric','logistic_power','poisson_power','pearson_z','pearson_exact','dependent_shared','dependent_distinct','random_regression','slope_one','slope_two','generic_z','generic_t','fisher_exact','one_sample_t','paired_t','independent_t','one_sample_z','independent_z','correlation_two','point_biserial','variance_ratio','variance_one','binomial_generic','exact_sign','exact_proportion','mcnemar'].includes(plan.test) && <label className="power-planner__field"><span>Alternative hypothesis</span><select className="settings-select" value={plan.tails} onChange={e => update('tails', e.target.value)}><option value="two">Two-sided</option><option value="one">One-sided</option></select><small>For a one-sided test, the assumed effect must be in the prespecified direction.</small></label>}
          <div className="power-planner__row">{!['criterion','compromise'].includes(plan.analysis_type) && input('alpha', 'Significance level α', 'Probability of a false positive.')}{['a_priori','sensitivity','criterion'].includes(plan.analysis_type) && input('power', 'Target power', 'Probability of detecting the assumed effect.')}</div>
          {plan.analysis_type === 'compromise' && input('beta_alpha_ratio', 'β / α ratio', 'Trade-off between false negative and false positive probabilities.')}
          {plan.analysis_type !== 'a_priori' && (independentGroups.includes(plan.test) ? <div className="power-planner__row">{input('group_1', 'Group 1 size', 'Number of observations in group 1.')}{input('group_2', 'Group 2 size', 'Number of observations in group 2.')}</div> : input('sample_size', plan.test === 'exact_sign' ? 'Number of non-tied pairs' : ['paired_t','wilcoxon_paired','mcnemar'].includes(plan.test) ? 'Number of pairs' : 'Total sample size', plan.test === 'anova' ? 'Must divide evenly among the groups.' : 'Number of observations in the planned analysis.'))}
          {plan.test === 'regression' && <>{input('predictors', 'Total predictors', 'All predictors in the full regression model.')}{input('tested_predictors', 'Predictors tested', 'Use the total for the overall model, or fewer to test an R² increase.')}</>}
          {balancedGroups.includes(plan.test) && input('groups', ['factorial_anova','factorial_ancova','manova_special'].includes(plan.test) ? 'Total design cells' : 'Number of groups', 'Groups or cells are planned at equal size.')}
          {withCovariates.includes(plan.test) && input('covariates', 'Number of covariates', 'Count all independent covariate columns in the planned model.')}
          {repeatedMeasures && <>{input('measurements', 'Repeated measurements', 'Number of observations per participant.')}{input('correlation', 'Correlation among measurements', 'Assumed average correlation within a participant.')}{plan.test !== 'rm_between' && input('epsilon', 'Nonsphericity correction ε', 'Use 1 for sphericity.')}</>}
          {['factorial_anova','factorial_ancova','manova_special'].includes(plan.test) && input('degrees_of_freedom', 'Tested effect df', 'Degrees of freedom for the selected effect or contrast.')}
          {repeatedManova.includes(plan.test) && input('measurements','Repeated occasions','Number of measurements on each outcome per participant.')}
          {(multivariate.includes(plan.test) || hotelling.includes(plan.test)) && input('outcomes', 'Number of outcomes', 'Number of outcomes in the joint group test.')}
          {plan.analysis_type === 'a_priori' && independentGroups.includes(plan.test) && input('allocation_ratio', 'Group 2 / group 1', 'Expected sample size ratio.')}
          {plan.test === 'generic_f' && <>{input('degrees_of_freedom','Numerator df','Degrees of freedom for the tested effect.')}{input('denominator_df','Denominator df','Residual degrees of freedom.')}</>}
          {plan.test === 'generic_z' && input('alternative_sd','Alternative distribution SD','In null standard deviation units.')}
          {['generic_t','generic_chi'].includes(plan.test) && input('degrees_of_freedom', 'Degrees of freedom', 'Enter the degrees of freedom of the test independently of sample size.')}
          {plan.test === 'chi_square' && input('degrees_of_freedom', 'Degrees of freedom', 'For example, (rows − 1) × (columns − 1) for an independence test.')}
          <button className="btn btn-primary power-planner__calculate" type="button" disabled={busy} onClick={() => void run()}>{busy ? 'Calculating…' : 'Calculate'}</button>
          {error && <p className="power-planner__error" role="alert">{error}</p>}
        </section>
        <section className="power-planner__panel power-planner__results" aria-label="Power analysis results" aria-busy={busy}>
          <header className="power-planner__panel-header"><h2>Results</h2>{result && <button type="button" className="results-tool-btn" onClick={exportCsv}><span className="material-symbols-outlined" aria-hidden="true">download</span>Export CSV</button>}</header>
          {result ? <>
          <div className="power-planner__result">{plan.analysis_type === 'a_priori' ? result.sample_size.toLocaleString() : plan.analysis_type === 'sensitivity' ? Number(result.wilks_lambda ?? result.population_trace ?? result.effect_size).toFixed(4) : plan.analysis_type === 'criterion' || plan.analysis_type === 'compromise' ? Number(result.alpha).toFixed(4) : Number(result.achieved_power).toFixed(4)} <span>{plan.analysis_type === 'a_priori' ? (plan.test === 'exact_sign' ? 'non-tied pairs' : ['paired_t','wilcoxon_paired','mcnemar'].includes(plan.test) ? 'pairs' : 'participants') : plan.analysis_type === 'sensitivity' ? (multivariate.includes(plan.test) ? 'detectable ' + statisticLabel : 'detectable effect size') : plan.analysis_type === 'post_hoc' ? 'achieved power' : 'alpha'}</span></div>
          <table className="scientific-table"><tbody>
            {plan.analysis_type !== 'a_priori' && <tr><td>Total sample size</td><td>{result.sample_size}</td></tr>}
            {result.group_1 != null && <><tr><td>Group 1</td><td>{result.group_1}</td></tr><tr><td>Group 2</td><td>{result.group_2}</td></tr></>}
            {plan.test === 'mcnemar' && <>{[['Discordant proportion',result.discordance],['P(yes, no)',result.p12],['P(no, yes)',result.p21]].map(([label,value]) => <tr key={label}><td>{label}</td><td>{Number(value).toFixed(6)}</td></tr>)}</>}
            {rankTest && Object.entries(result.moments || {}).map(([key,value]) => <tr key={key}><td>Moment {key}</td><td>{Number(value).toFixed(6)}</td></tr>)}
            {exactTest && <>{[['Actual alpha',result.actual_alpha],['Lower rejection count (inclusive)', result.lower_critical],['Upper rejection count (inclusive)', result.upper_critical]].map(([label,value]) => value != null && <tr key={label}><td>{label}</td><td>{Number(value.toPrecision(6))}</td></tr>)}</>}
            {result.null_statistic != null && <><tr><td>Approximate null correlation</td><td>{Number(result.null_statistic).toFixed(6)}</td></tr><tr><td>Approximate alternative correlation</td><td>{Number(result.alternative_statistic).toFixed(6)}</td></tr></>}
            {plan.test === 'tetrachoric' && <tr><td>Null standard error</td><td>{Number(result.standard_error).toFixed(6)}</td></tr>}
            {['pearson_z','pearson_exact','tetrachoric'].includes(plan.test) && <>{[['Null correlation',result.null_value],['Lower critical r',result.lower_critical],['Upper critical r',result.upper_critical]].map(([key,v]) => v != null && <tr key={key}><td>{key}</td><td>{Number(v).toFixed(6)}</td></tr>)}</>}
            {plan.test === 'random_regression' && <>{[['Null population R²',result.null_r2],['Lower critical R²',result.lower_critical],['Upper critical R²',result.upper_critical]].map(([key,v]) => v != null && <tr key={key}><td>{key}</td><td>{Number(v).toFixed(6)}</td></tr>)}</>}
            {varianceTest && <><tr><td>{result.df2 == null ? 'Degrees of freedom' : 'Numerator / denominator df'}</td><td>{result.df1}{result.df2 == null ? '' : ` / ${result.df2}`}</td></tr>{[[`Lower critical ${varianceStatistic}`, result.lower_critical], [`Upper critical ${varianceStatistic}`, result.upper_critical]].map(([label,value]) => value != null && <tr key={label}><td>{label}</td><td>{Number(value).toFixed(4)}</td></tr>)}</>}
            {result.per_group != null && <tr><td>Per group</td><td>{result.per_group}</td></tr>}
            {unconditional && <><tr><td>{result.null_measure === "risk_ratio" ? "Null risk ratio" : result.null_measure === "odds_ratio" ? "Null odds ratio" : "Null risk difference"}</td><td>{result.null_difference ?? result.null_ratio}</td></tr>{result.size_upper_bound != null && <tr><td>Upper bound on attained alpha</td><td>{Number(result.size_upper_bound).toPrecision(5)}</td></tr>}</>}
            {pairProportions ? <><tr><td>Group 1 event probability</td><td>{result.proportion_1}</td></tr><tr><td>Group 2 event probability</td><td>{result.proportion_2}</td></tr></> : result.null_rmsea != null ? <>
              <tr><td>Null RMSEA</td><td>{result.null_rmsea}</td></tr>
              <tr><td>Alternative RMSEA</td><td>{result.alternative_rmsea}</td></tr>
              <tr><td>Null noncentrality</td><td>{Number(result.null_noncentrality).toFixed(4)}</td></tr>
            </> : <>
              {result.manova_statistic && <tr><td>{statisticLabel}</td><td>{result.wilks_lambda ?? result.population_trace}</td></tr>}
              {result.effect_size != null && <tr><td>{result.manova_statistic ? 'Effect size f²' : effectFields[plan.test]?.[0] ?? 'Effect size'}</td><td>{Number(result.effect_size).toFixed(4)}</td></tr>}
            </>}
            <tr><td>Alpha</td><td>{Number(result.alpha).toFixed(4)}</td></tr>{result.beta != null && <tr><td>Beta</td><td>{Number(result.beta).toFixed(4)}</td></tr>}
            <tr><td>Achieved power</td><td>{Number(result.achieved_power).toFixed(4)}</td></tr>{result.critical_f != null && result.critical_t == null && <tr><td>Numerator df</td><td>{result.df1}</td></tr>}{result.critical_chi_square != null && <tr><td>Degrees of freedom</td><td>{result.df1}</td></tr>}{result.critical_t != null && <tr><td>Degrees of freedom</td><td>{result.df2}</td></tr>}{result.critical_f != null && result.critical_t == null && <tr><td>Denominator df</td><td>{result.df2}</td></tr>}{[result.critical_z, result.critical_chi_square, result.critical_t, result.critical_f].some(Number.isFinite) && !varianceTest && <tr><td>{result.critical_z != null ? 'Critical z' : result.critical_chi_square != null ? 'Critical χ²' : result.critical_t != null ? 'Critical t' : 'Critical F'}</td><td>{Number(result.critical_z ?? result.critical_chi_square ?? result.critical_t ?? result.critical_f).toFixed(4)}</td></tr>}{result.noncentrality != null && <tr><td>Noncentrality parameter</td><td>{Number(result.noncentrality).toFixed(4)}</td></tr>}
          </tbody></table>
          {lastPayload.current && ['a_priori','post_hoc'].includes(plan.analysis_type) && !aPrioriOnly.includes(plan.test) && <details className="power-planner__chart">
            <summary>Plot custom sample sizes</summary>
            <label className="power-planner__field">Total sample sizes<input type="text" value={curveSizes} placeholder="60, 90, 120" onChange={e => { curveVersion.current++; setCurveBusy(false); setCurveError(''); setCurveSizes(e.target.value); }} /><small>Enter 2 to 12 comma-separated sizes. For balanced designs, each total must divide evenly among the groups.</small></label>
            <label className="power-planner__field">Compare series by
              <select className="settings-select" value={curveParameter} onChange={e => { curveVersion.current++; setCurveBusy(false); setCurveError(''); setCurveParameter(e.target.value); }}>
                <option value="">Single series</option>
                {Object.entries(curveParameters).filter(([key]) => lastPayload.current?.[key] != null)
                  .map(([key,label]) => <option key={key} value={key}>{label}</option>)}
              </select>
            </label>
            {curveParameter && <label className="power-planner__field">Series values<input type="text" value={curveValues} onChange={e => { curveVersion.current++; setCurveBusy(false); setCurveError(''); setCurveValues(e.target.value); }} /><small>Enter 2 to 5 comma-separated values.</small></label>}
            <button type="button" className="results-tool-btn" onClick={plotPower} disabled={curveBusy || !curveSizes.trim() || Boolean(curveParameter && !curveValues.trim())}>{curveBusy ? 'Calculating…' : 'Plot power'}</button>
            {curveError && <p className="power-planner__error" role="alert">{curveError}</p>}
          </details>}
          {result.curve?.length > 1 && <div className="power-planner__chart"><h3>Power by sample size</h3>{(() => {
            const min = result.curve[0].sample_size, max = result.curve[result.curve.length - 1].sample_size;
            const x = (n: number) => 34 + (n - min) / (max - min || 1) * 246;
            const y = (p: number) => 118 - p * 100;
            const series = result.curveSeries ?? [{points:result.curve}];
            const line = (points: {sample_size:number;power:number}[]) => points.map((point, i) => `${i ? 'L' : 'M'}${x(point.sample_size)} ${y(point.power)}`).join(' ');
            return <><svg viewBox="0 0 300 145" role="img" aria-label="Power by sample size"><line x1="34" y1="118" x2="280" y2="118" stroke="var(--color-border-strong)" />{Number.isFinite(result.target_power) && <line x1="34" y1={y(Number(result.target_power))} x2="280" y2={y(Number(result.target_power))} stroke="var(--color-text-muted)" strokeDasharray="4 4" />}{series.map((entry: {points:{sample_size:number;power:number}[]}, index:number) => <path key={index} d={line(entry.points)} fill="none" stroke={curveColors[index]} strokeWidth="2" strokeDasharray={index ? `${index + 2} 3` : undefined} />)}{series.length === 1 && !series[0].parameter && result.sample_size >= min && result.sample_size <= max && <circle cx={x(result.sample_size)} cy={y(result.achieved_power)} r="3" fill="var(--color-accent)" />}<text x="4" y="21" fontSize="9" fill="var(--color-text-muted)">1.0</text><text x="4" y="120" fontSize="9" fill="var(--color-text-muted)">0.0</text><text x="34" y="133" fontSize="9" fill="var(--color-text-muted)">{min}</text><text x="280" y="133" textAnchor="end" fontSize="9" fill="var(--color-text-muted)">{max}</text></svg>{series.length > 1 && <ul>{series.map((entry: {parameter:string;value:number}, index:number) => <li key={entry.value} style={{color:curveColors[index]}}>{curveParameters[entry.parameter]} = {entry.value}</li>)}</ul>}</>;
          })()}<p>Total sample size{Number.isFinite(result.target_power) ? " · dashed line shows target power." : ""}</p></div>}
          {result.method && <p><strong>{result.method}</strong> · {result.assumptions}</p>}
          {plan.analysis_type === 'a_priori' && <p>The reported sample size meets the target under the assumptions shown.</p>}
        </> : <div className="power-planner__empty" role="status"><span className="material-symbols-outlined" aria-hidden="true">monitoring</span><p>{busy ? 'Calculating power…' : 'Run a calculation to see results'}</p></div>}</section>
      </div>
      <PlannerDistributionCalculator />
    </div>
  </div></main></div>;
}
