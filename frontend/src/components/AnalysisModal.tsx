import { isStructuralAnalysis, structuralAnalysisTitles } from '../utils/model-families';
import React, { useState, useMemo } from 'react';
import { api } from '../utils/api';
import type { ModelSpec } from '../utils/api';
import { Checkbox } from './Checkbox';
import type { DataGroup } from '../mga/types';
import { getGroupRows } from '../mga/groupUtils';
import type { ModelCalculationSettings } from './ModelCalculationModal';
import { PlsSetupTab, DataSetupTab, CalculationTabSlider, type PlsSetupSettings, type DataSetupSettings } from './CalculationCommonTabs';
import { CalculationPreflight } from './CalculationPreflight';
import { inspectCalculation } from '../utils/calculation-preflight';

export interface AnalysisModalProps {
  isOpen: boolean;
  analysisType: string;
  consistent?: boolean;
  projectPath: string;
  modelId?: string;
  datasetId?: string;
  spec?: ModelSpec;
  comparisonModels?: { id: string; name: string }[];
  diagramLayout?: unknown;
  dataGroups?: DataGroup[];
  datasetHeaders?: string[];
  datasetRows?: unknown[][];
  initialSettings?: Partial<ModelCalculationSettings>;
  onComplete: (type: string, results: unknown) => void;
  onClose: () => void;
  onConstruct?: (id: string) => void;
  onDataset?: () => void;
  onGroups?: () => void;
}

const titles: Record<string, string> = {
  ...structuralAnalysisTitles,
  cbsem_comparison: 'CB-SEM model comparison', cbsem_mga_comparison: 'Multigroup model comparison',
  cbsem_pca: 'CB-SEM principal component analysis',
  cbsem: 'Covariance-based structural equation modeling',
  cbsem_bootstrap: 'CB-SEM bootstrapping',
  cbsem_mga: 'CB-SEM multigroup analysis',
  cbsem_invariance: 'CB-SEM measurement invariance',
  ipma: 'Importance-performance map analysis (IPMA)',
  cta: 'Confirmatory tetrad analysis (CTA)',
  predict: 'PLSpredict / CVPAT',
  pca: 'Principal component analysis (PCA)',
  ordinal_pls: 'Ordinal PLS (experimental)',
  ordinal_bootstrap: 'Ordinal bootstrap (experimental)',
  experimental_fimix: 'FIMIX prototype (experimental)',
  experimental_pos: 'POS prototype (experimental)',
};

export const AnalysisModal: React.FC<AnalysisModalProps> = ({
  isOpen,
  analysisType,
  consistent = false,
  projectPath,
  modelId = 'default',
  datasetId,
  spec,
  comparisonModels = [],
  diagramLayout,
  dataGroups = [],
  datasetHeaders = [],
  datasetRows = [],
  initialSettings,
  onComplete,
  onClose,
  onConstruct,
  onDataset,
  onGroups,
}) => {
  const constructs: Array<{ id: string; name: string }> = useMemo(() => {
    return (spec?.constructs || []).map(c => ({ id: c.id || c.name, name: c.name || c.id }));
  }, [spec]);

  const indicators = useMemo(() => {
    return Array.from(new Set((spec?.constructs || []).flatMap(c => c.indicators))).map(id => {
      const match = spec?.indicators?.find(i => i.id === id);
      return { id, label: match?.column || id };
    });
  }, [spec]);

  // Initial tab selection based on analysisType
  const initialTab = analysisType === 'pca' ? 'data' : (analysisType === 'predict' ? 'predict' : analysisType);
  const [activeTab, setActiveTab] = useState<string>(initialTab);

  // Common PLS & Data setups
  const [plsSetup, setPlsSetup] = useState<PlsSetupSettings>({
    inner_weighting: (initialSettings?.inner_weighting as any) || 'path',
    result_type: (initialSettings?.result_type as any) || 'standardized',
    initial_weights: (initialSettings?.initial_weights as any) || 'equal',
    individual_initial_weights: initialSettings?.individual_initial_weights,
    max_iter: initialSettings?.max_iter || 300,
    tolerance: initialSettings?.tolerance || 1e-7,
  });

  const [dataSetup, setDataSetup] = useState<DataSetupSettings>({
    missing_treatment: ['predict', 'pca', 'cta'].includes(analysisType)
      ? 'casewise'
      : (initialSettings?.missing_treatment === 'listwise' ? 'casewise' : (initialSettings?.missing_treatment as any) || 'mean'),
    selected_data_group_id: initialSettings?.selected_data_group_id || null,
    data_filter: initialSettings?.data_filter || null,
    weight_column: initialSettings?.weight_column || null,
  });

  // IPMA settings
  const [target, setTarget] = useState(constructs[0]?.id || '');
  const [ipmaPredecessors, setIpmaPredecessors] = useState<'all' | 'direct'>('all');
  const [scaleBounds, setScaleBounds] = useState<Record<string, { min: string; max: string }>>({});

  // CTA settings
  const [ctaConstruct, setCtaConstruct] = useState('');
  const [ctaSubsamples, setCtaSubsamples] = useState(500);
  const [ctaParallel, setCtaParallel] = useState(true);
  const [ctaTails, setCtaTails] = useState<'one' | 'two'>('two');
  const [ctaDirection, setCtaDirection] = useState<'positive' | 'negative'>('positive');
  const [ctaAlpha, setCtaAlpha] = useState(0.05);
  const [ctaRandomSeed, setCtaRandomSeed] = useState(false);
  const [ctaSeed, setCtaSeed] = useState(42);

  // PLSpredict settings
  const [folds, setFolds] = useState(10);
  const [repetitions, setRepetitions] = useState(10);
  const [antecedents, setAntecedents] = useState<'direct' | 'early'>('direct');
  const [predictRandomSeed, setPredictRandomSeed] = useState(false);
  const [predictSeed, setPredictSeed] = useState(42);
  const [ordinalColumns, setOrdinalColumns] = useState<string[]>(() => indicators.map(i => i.label));
  const [segments, setSegments] = useState(2);
  const [prototypeSeed, setPrototypeSeed] = useState(42);
  const [ordinalSamples, setOrdinalSamples] = useState(100);

  const [correlateExogenous, setCorrelateExogenous] = useState(false);
  const [groupColumn, setGroupColumn] = useState('');
  const [cbsemMaxIterations, setCbsemMaxIterations] = useState(1000);
  const [cbsemGradient, setCbsemGradient] = useState(1e-7);
  const [cbsemObjective, setCbsemObjective] = useState(1e-9);
  const [cbsemInterval, setCbsemInterval] = useState<'bias_corrected' | 'percentile'>('bias_corrected');
  const [otherModelId, setOtherModelId] = useState('');
  const [cbsemMissing, setCbsemMissing] = useState<'listwise' | 'none'>('listwise');
  const isCbsem = analysisType.startsWith('cbsem');
  const usesGroups = ['cbsem_mga', 'cbsem_invariance', 'cbsem_mga_comparison'].includes(analysisType);
  const comparesModels = analysisType.endsWith('_comparison');
  const structural = isStructuralAnalysis(analysisType);
  const isGsca = analysisType.startsWith('gsca');
  const isPath = analysisType.startsWith('path_');
  const isLogistic = analysisType === 'logistic_regression';
  const isNca = analysisType.startsWith('regression_nca');
  const resamples = analysisType.endsWith('_bootstrap') || analysisType.endsWith('_permutation');
  const [metric, setMetric] = useState(isPath ? 'centered' : 'raw');
  const [intercept, setIntercept] = useState(spec?.regression_intercept !== false);
  const [useControls, setUseControls] = useState(true);
  const [individual, setIndividual] = useState(false);
  const [weights, setWeights] = useState<Record<string, string>>({});
  const [structuralSamples, setStructuralSamples] = useState(500);
  const [ncaLevels, setNcaLevels] = useState(10);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState('');
  const preflight = useMemo(() => {
    if (!isOpen) return null;
    const perConstruct = ['pca', 'cta'].includes(analysisType);
    const setupOnly = analysisType.startsWith('ordinal_') || analysisType.startsWith('experimental_');
    const inspectedSpec = analysisType === 'cta' && ctaConstruct && spec
      ? { ...spec, constructs: spec.constructs.filter(c => c.id === ctaConstruct), paths: [] }
      : spec;
    return inspectCalculation(inspectedSpec, datasetHeaders, datasetRows, dataGroups, {
      missing: perConstruct || analysisType === 'cbsem_pca' ? 'listwise' : isCbsem || structural ? cbsemMissing : dataSetup.missing_treatment,
      selectedGroupId: isCbsem || structural || setupOnly ? undefined : dataSetup.selected_data_group_id,
      filter: isCbsem || structural || setupOnly ? undefined : dataSetup.data_filter,
      groupColumn: usesGroups ? groupColumn : undefined,
      policy: setupOnly ? 'setup-only' : perConstruct ? 'by-construct' : isCbsem || structural ? 'strict' : 'pls',
      minimum: analysisType === 'predict' ? 30 : structural || ['pca', 'cbsem_pca'].includes(analysisType) ? 3 : 2,
      moreCasesThanIndicators: isCbsem && analysisType !== 'cbsem_pca',
      excludeControls: isPath && !useControls,
      ignoreSmallBlocks: analysisType === 'cta' ? 4 : undefined,
      meanUnavailable: analysisType === 'predict',
    });
  }, [isOpen, spec, datasetHeaders, datasetRows, dataGroups, analysisType, ctaConstruct, isCbsem, structural, cbsemMissing, dataSetup, usesGroups, groupColumn, isPath, useControls]);

  const observedRanges = useMemo(() => {
    if (!isOpen || analysisType !== 'ipma') return [];
    const indList = new Set((spec?.constructs || []).flatMap(c => c.indicators).map(id => spec?.indicators?.find(ind => ind.id === id)?.column || id));
    const ranges = Array.from(indList).map(column => ({ column, index: datasetHeaders.indexOf(column), min: Infinity, max: -Infinity })).filter(v => v.index >= 0);
    for (const row of datasetRows) {
      if (!Array.isArray(row)) continue;
      for (const r of ranges) {
        const val = Number(row[r.index]);
        if (Number.isFinite(val)) {
          if (val < r.min) r.min = val;
          if (val > r.max) r.max = val;
        }
      }
    }
    return ranges;
  }, [isOpen, analysisType, spec, datasetHeaders, datasetRows]);

  if (!isOpen) return null;

  const getTabs = () => {
    if (structural) return [{ id: analysisType, label: 'Analysis setup' }];
    if (isCbsem) return [{ id: analysisType, label: 'CB-SEM setup' }];
    switch (analysisType) {
      case 'ordinal_pls': case 'ordinal_bootstrap': case 'experimental_fimix': case 'experimental_pos':
        return [{ id: analysisType, label: 'Experimental setup' }];
      case 'cta':
        return [
          { id: 'cta', label: 'CTA setup' },
          { id: 'pls', label: 'PLS setup' },
          { id: 'data', label: 'Data setup' },
        ];
      case 'ipma':
        return [
          { id: 'ipma', label: 'IPMA setup' },
          { id: 'pls', label: 'PLS setup' },
          { id: 'data', label: 'Data setup' },
        ];
      case 'predict':
        return [
          { id: 'predict', label: 'PLSpredict setup' },
          { id: 'pls', label: 'PLS setup' },
          { id: 'data', label: 'Data setup' },
        ];
      default:
        return [
          { id: 'pls', label: 'PLS setup' },
          { id: 'data', label: 'Data setup' },
        ];
    }
  };

  const tabs = getTabs();
  const issues = [...(preflight?.issues ?? [])];
  if ((isCbsem || structural) && !datasetId && datasetHeaders.length) issues.push({ message: 'Select a saved dataset for this analysis.', action: 'data' });
  if (usesGroups && !groupColumn) issues.push({ message: 'Choose the dataset column that defines the groups.', action: 'settings' });
  if (comparesModels && !otherModelId) issues.push({ message: 'Choose a saved model to compare.', action: 'settings' });
  if (analysisType.startsWith('ordinal_') && !ordinalColumns.length) issues.push({ message: 'Select at least one ordinal indicator.', action: 'settings' });
  if (analysisType === 'predict' && !spec?.paths.length) issues.push({ message: 'Draw at least one directed path for prediction.' });
  if (analysisType === 'predict' && (!Number.isInteger(folds) || folds < 2 || (preflight?.usable !== undefined && folds > preflight.usable) || !Number.isInteger(repetitions) || repetitions < 1)) {
    issues.push({ message: 'Choose between two and the usable case count for folds, and at least one repetition.', action: 'settings' });
  }
  if (analysisType === 'ipma' && !spec?.paths.some(path => path.to === target)) issues.push({ message: 'Select a target construct with an incoming path for IPMA.', action: 'settings' });
  if (['cta', 'pca', 'ipma'].includes(analysisType) && dataSetup.weight_column) issues.push({ message: 'Clear observation weights in Data setup. This analysis does not support them.', action: 'data' });
  const blocked = issues.some(issue => issue.severity !== 'warning');

  const run = async () => {
    if (blocked) return;
    setRunning(true);
    setError('');
    try {
      let chosenSeed = 42;
      if (analysisType === 'cta') {
        chosenSeed = ctaRandomSeed ? crypto.getRandomValues(new Uint32Array(1))[0] : ctaSeed;
      } else if (analysisType === 'predict') {
        chosenSeed = predictRandomSeed ? crypto.getRandomValues(new Uint32Array(1))[0] : predictSeed;
      }

      let effectiveFilter = dataSetup.data_filter;
      let effectiveRows = datasetRows;
      if (dataSetup.selected_data_group_id) {
        const group = dataGroups.find(g => g.id === dataSetup.selected_data_group_id);
        if (group) {
          if (group.terms?.length === 1 && group.terms[0].operator === 'is equal to') {
            effectiveFilter = { column: group.terms[0].column, value: group.terms[0].value1 };
          }
          if (datasetHeaders && datasetRows.length > 0) {
            const { rows: filtered } = getGroupRows(datasetHeaders, datasetRows as any[][], group);
            if (filtered.length === 0) {
              throw new Error('The selected data group has no observations.');
            }
            effectiveRows = filtered;
          }
        }
      }

      const missingTreatmentKey = dataSetup.missing_treatment === 'casewise'
        ? 'listwise'
        : (dataSetup.missing_treatment as any);

      const shared = {
        projectPath,
        modelId,
        datasetId,
        spec,
        columns: datasetHeaders,
        rows: effectiveRows,
        settings: {
          inner_weighting: plsSetup.inner_weighting,
          max_iter: plsSetup.max_iter,
          tolerance: plsSetup.tolerance,
          initial_weights: ['cta', 'pca'].includes(analysisType) ? 'equal' : plsSetup.initial_weights,
          individual_initial_weights: !['cta', 'pca'].includes(analysisType) && plsSetup.initial_weights === 'individual'
            ? plsSetup.individual_initial_weights
            : null,
          missing_treatment: ['pca', 'cta'].includes(analysisType) ? 'listwise' : missingTreatmentKey,
          ipma_predecessors: ipmaPredecessors,
          data_filter: effectiveFilter,
          weight_column: analysisType === 'predict' ? null : dataSetup.weight_column,
        },
      };

      let res: { error?: string; results?: unknown };
      if (isStructuralAnalysis(analysisType)) {
        if (!datasetId || !spec) throw new Error('Select a saved dataset and build the model first.');
        if (!Number.isSafeInteger(prototypeSeed) || prototypeSeed < 0) throw new Error('Enter a nonnegative whole number for the seed.');
        const initial = individual ? Object.fromEntries(indicators.map(({ id, label }) => {
          const value = weights[id] ?? '1';
          if (!value.trim() || !Number.isFinite(Number(value))) throw new Error(`Enter a finite initial weight for ${label}.`);
          return [id, Number(value)];
        })) : null;
        res = await api.analyzeStructural({ projectPath, modelId, datasetId, spec: { ...spec, dataset_id: datasetId }, diagramLayout, type: analysisType,
          settings: { missing_treatment: cbsemMissing, metric, intercept, use_controls: useControls, initial_weights: initial },
          options: { ...(isNca ? { levels: ncaLevels } : {}), ...(resamples ? { samples: structuralSamples, seed: prototypeSeed, interval: cbsemInterval } : {}) },
        });
      } else switch (analysisType) {
        case 'cbsem': case 'cbsem_bootstrap': case 'cbsem_mga': case 'cbsem_invariance': case 'cbsem_comparison': case 'cbsem_mga_comparison': case 'cbsem_pca':
          if (!datasetId) throw new Error('Select a saved dataset before running CB-SEM.');
          if (comparesModels && !otherModelId) throw new Error('Choose a saved CB-SEM model to compare.');
          if (usesGroups && !groupColumn) throw new Error('Choose the dataset column that defines the groups.');
          if (analysisType === 'cbsem_bootstrap' && (!Number.isSafeInteger(prototypeSeed) || prototypeSeed < 0)) throw new Error('Enter a nonnegative whole number for the seed.');
          res = await api.analyzeCbsem({
            projectPath, modelId, datasetId, spec: spec ? { ...spec, dataset_id: datasetId } : undefined, diagramLayout, type: analysisType,
            settings: { missing_treatment: analysisType === 'cbsem_pca' ? 'listwise' : cbsemMissing, correlate_exogenous: correlateExogenous, max_iterations: cbsemMaxIterations, gradient_tolerance: cbsemGradient, objective_tolerance: cbsemObjective },
            options: { ...(usesGroups ? { group_column: groupColumn } : {}), ...(comparesModels ? { other_model_id: otherModelId } : {}), ...(analysisType === 'cbsem_bootstrap' ? { samples: ordinalSamples, seed: prototypeSeed, interval: cbsemInterval } : {}) },
          });
          break;
        case 'ordinal_pls': case 'ordinal_bootstrap': case 'experimental_fimix': case 'experimental_pos': {
          if (analysisType.startsWith('ordinal_') && !ordinalColumns.length) throw new Error('Select at least one ordinal indicator.');
          const options: Record<string, number> | undefined = analysisType === 'ordinal_bootstrap' ? { samples: ordinalSamples, seed: prototypeSeed } : analysisType === 'experimental_fimix' ? { segments, starts: 5, seed: prototypeSeed } : analysisType === 'experimental_pos' ? { segments, starts: 1, max_evaluations: 100, seed: prototypeSeed } : undefined;
          res = await api.analyzePrototype({ projectPath, modelId, datasetId, spec, columns: datasetHeaders, rows: datasetRows, type: analysisType, ordinalColumns, options });
          break;
        }
        case 'pca':
          res = await api.analyzePca(shared);
          break;

        case 'ipma': {
          if (!target) throw new Error('Select a target construct for IPMA.');
          const bounds: Record<string, [number, number]> = {};
          for (const [column, range] of Object.entries(scaleBounds)) {
            if (!range.min && !range.max) continue;
            const min = Number(range.min);
            const max = Number(range.max);
            if (!Number.isFinite(min) || !Number.isFinite(max) || min >= max) {
              throw new Error(`Enter valid minimum and maximum scale values for ${column}.`);
            }
            bounds[column] = [min, max];
          }
          res = await api.analyzeIpma({ ...shared, target, level: 'both', scaleBounds: bounds });
          break;
        }

        case 'cta':
          res = await api.analyzeCta({
            ...shared,
            constructId: ctaConstruct || undefined,
            nBoot: ctaSubsamples,
            seed: chosenSeed,
            alpha: ctaAlpha,
            parallel: ctaParallel,
            tails: ctaTails,
            direction: ctaDirection,
          });
          break;

        case 'predict':
          res = await api.analyzePredict({
            ...shared,
            kFolds: folds,
            repetitions,
            cvpatResamples: 500,
            antecedents,
            seed: chosenSeed,
          });
          break;

        default:
          throw new Error('This calculation is not available.');
      }

      if (res?.error) throw new Error(res.error);
      onComplete(analysisType, res?.results || res);
      onClose();
    } catch (err: any) {
      setError(err?.message || 'Calculation failed.');
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="modal-overlay active calculation-overlay" role="presentation">
      <div
        className="modal calculation-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="analysis-modal-title"
        style={{ maxWidth: 580, width: '94vw' }}
      >
        <div className="modal__header">
          <h2 className="modal__title" id="analysis-modal-title" style={{ margin: 0, fontSize: '18px', fontWeight: 600 }}>
            {titles[analysisType] || 'Calculation'}
          </h2>
          {!running && (
            <button className="calculation-close" aria-label="Close" onClick={onClose}>
              ×
            </button>
          )}
        </div>

        <div className="modal__body">
          {error && <div className="results-notice results-notice--danger">{error}</div>}

          {tabs.length > 1 && (
            <CalculationTabSlider
              tabs={tabs}
              activeTab={activeTab}
              onChange={setActiveTab}
            />
          )}

          {structural && <div style={{ display: 'grid', gap: 14 }}>
            <p className="calculation-note">{isGsca
              ? 'Estimate component weights, loadings and paths jointly from standardized reflective indicators.'
              : isPath ? 'Average each component’s indicators and fit one regression for each outcome.'
              : isNca ? 'Estimate ceiling lines for each predictor and the observed outcome.'
              : isLogistic ? 'Use a binary outcome coded 0 and 1. Coefficients describe the log odds of class 1.'
              : 'Fit an ordinary least squares regression with one observed outcome.'}</p>
            {isGsca && <>
              <label className="modal__field"><span className="modal__label">Initial weights</span>
                <select className="modal__input" value={individual ? 'individual' : 'default'} onChange={e => setIndividual(e.target.value === 'individual')}>
                  <option value="default">Default (equal weights)</option><option value="individual">Individual</option>
                </select>
              </label>
              {individual && <div style={{ maxHeight: 180, overflowY: 'auto' }}>{indicators.map(({ id, label }) => <label key={id} className="modal__field">
                <span className="modal__label">{label}</span><input className="modal__input" type="number" step="any" value={weights[id] ?? '1'} onChange={e => setWeights(previous => ({ ...previous, [id]: e.target.value }))} />
              </label>)}</div>}
            </>}
            {!isGsca && !isNca && !isLogistic && <label className="modal__field"><span className="modal__label">Data metric</span>
              <select className="modal__input" value={metric} onChange={e => setMetric(e.target.value)}>
                <option value="raw">Unstandardized</option><option value="centered">Mean centered</option><option value="standardized">Standardized</option>
              </select>
            </label>}
            {!isGsca && !isPath && !isNca && <label className="calculation-check"><Checkbox checked={intercept} onChange={setIntercept} /> Include intercept</label>}
            {isPath && <label className="calculation-check" title="Mark controls from the variable’s canvas menu and connect them to the equations they should adjust."><Checkbox checked={useControls} onChange={setUseControls} /> Include control variables</label>}
            <label className="modal__field"><span className="modal__label">Missing observations</span>
              <select className="modal__input" value={cbsemMissing} onChange={e => setCbsemMissing(e.target.value === 'none' ? 'none' : 'listwise')}>
                <option value="listwise">Exclude incomplete rows</option><option value="none">Require complete data</option>
              </select>
            </label>
            {isNca && <label className="modal__field"><span className="modal__label">Bottleneck table steps</span>
              <input className="modal__input" type="number" min={2} max={100} value={ncaLevels} onChange={e => setNcaLevels(Number(e.target.value))} />
            </label>}
            {resamples && <>
              <label className="modal__field"><span className="modal__label">{isNca ? 'Permutations' : 'Bootstrap samples'}</span>
                <input className="modal__input" type="number" min={100} max={isNca ? 10000 : 5000} value={structuralSamples} onChange={e => setStructuralSamples(Number(e.target.value))} />
              </label>
              <label className="modal__field"><span className="modal__label">Seed</span><input className="modal__input" type="number" min={0} value={prototypeSeed} onChange={e => setPrototypeSeed(Number(e.target.value))} /></label>
              {!isNca && <label className="modal__field"><span className="modal__label">95% confidence interval</span>
                <select className="modal__input" value={cbsemInterval} onChange={e => setCbsemInterval(e.target.value === 'percentile' ? 'percentile' : 'bias_corrected')}>
                  <option value="percentile">Percentile</option><option value="bias_corrected">Bias-corrected percentile</option>
                </select>
              </label>}
            </>}
          </div>}
          {isCbsem && <div style={{ display: 'grid', gap: 14 }}>
            <p className="calculation-note">{analysisType === 'cbsem_pca' ? 'Decompose the indicator correlation matrix for the full model and each factor with multiple indicators. Uses one common set of complete rows.'
              : comparesModels ? 'Compare two saved CB-SEM specifications on the same dataset and indicator set.'
              : analysisType === 'cbsem_invariance'
              ? 'Fit configural, metric, scalar and strict models across groups. Use a CFA without structural paths.'
              : analysisType === 'cbsem_mga'
                ? 'Test equality of structural paths across groups under equal factor loadings.'
                : analysisType === 'cbsem_bootstrap'
                  ? 'Resample complete observations and refit the model to estimate 95% confidence intervals.'
                  : 'Fit a reflective factor model to the observed covariance matrix using normal-theory maximum likelihood.'}</p>
            {analysisType !== 'cbsem_pca' && <>
            <label className="modal__field" title="Maximum number of optimizer steps before a fit is marked as unconverged."><span className="modal__label">Maximum iterations</span><input className="modal__input" type="number" min={10} max={5000} value={cbsemMaxIterations} onChange={e => setCbsemMaxIterations(Number(e.target.value))} /></label>
            <label className="modal__field" title="The largest absolute gradient component must be at or below this value."><span className="modal__label">Gradient tolerance</span>
              <select className="modal__input" value={cbsemGradient} onChange={e => setCbsemGradient(Number(e.target.value))}>
                {[1e-6, 1e-7, 1e-8, 1e-9].map(value => <option key={value} value={value}>{value.toExponential()}</option>)}
              </select>
            </label>
            <label className="modal__field" title="The absolute objective change must be at or below this value, in addition to the gradient criterion."><span className="modal__label">Objective tolerance</span>
              <select className="modal__input" value={cbsemObjective} onChange={e => setCbsemObjective(Number(e.target.value))}>
                {[1e-7, 1e-8, 1e-9, 1e-10].map(value => <option key={value} value={value}>{value.toExponential()}</option>)}
              </select>
            </label>
            <label className="calculation-check" title="When enabled, estimate covariance between every pair of factors without incoming structural paths."><Checkbox checked={correlateExogenous} onChange={setCorrelateExogenous} /> Estimate covariances among exogenous factors</label>
            <label className="modal__field"><span className="modal__label">Missing observations</span>
              <select className="modal__input" value={cbsemMissing} onChange={e => setCbsemMissing(e.target.value === 'none' ? 'none' : 'listwise')}>
                <option value="listwise">Exclude incomplete rows</option><option value="none">Require complete data</option>
              </select>
            </label>
            </>}
            {comparesModels && <label className="modal__field"><span className="modal__label">Comparison model</span>
              <select className="modal__input" value={otherModelId} onChange={e => setOtherModelId(e.target.value)}>
                <option value="">{comparisonModels.length ? 'Choose a model' : 'No other CB-SEM models in this study'}</option>
                {comparisonModels.map(model => <option key={model.id} value={model.id}>{model.name}</option>)}
              </select>
            </label>}
            {usesGroups && <label className="modal__field" title="Each distinct value of this variable defines one independent group.">
              <span className="modal__label">Group variable</span>
              <select className="modal__input" value={groupColumn} onChange={e => setGroupColumn(e.target.value)}>
                <option value="">Choose a variable</option>{datasetHeaders.filter(column => !indicators.some(indicator => indicator.label === column)).map(column => <option key={column} value={column}>{column}</option>)}
              </select>
            </label>}
            {analysisType === 'cbsem_bootstrap' && <>
              <label className="modal__field"><span className="modal__label">Confidence interval method</span>
                <select className="modal__input" value={cbsemInterval} onChange={e => setCbsemInterval(e.target.value === 'percentile' ? 'percentile' : 'bias_corrected')}>
                  <option value="bias_corrected">Bias-corrected percentile</option><option value="percentile">Percentile</option>
                </select>
              </label>
              <label className="modal__field"><span className="modal__label">Bootstrap samples (100–1,000)</span><input className="modal__input" type="number" min={100} max={1000} value={ordinalSamples} onChange={e => setOrdinalSamples(Number(e.target.value))} /></label>
              <label className="modal__field"><span className="modal__label">Seed</span><input className="modal__input" type="number" min={0} value={prototypeSeed} onChange={e => setPrototypeSeed(Number(e.target.value))} /></label>
            </>}
          </div>}
          {/* CTA setup */}
          {['ordinal_pls', 'ordinal_bootstrap', 'experimental_fimix', 'experimental_pos'].includes(activeTab) && <div style={{ display: 'flex', flexDirection: 'column', gap: 14 }}>
            <p className="calculation-note">Experimental: results are under validation. Complete cases are used. Review the limitations shown with the results.</p>
            {activeTab.startsWith('ordinal_') && <><p className="calculation-note">Select ordinal indicators; unselected indicators are treated as continuous. Ordinal PLSc and model-fit measures are not available.</p>
              <div style={{ maxHeight: 220, overflowY: 'auto' }}>{indicators.map(ind => <label key={ind.id} className="calculation-check"><Checkbox checked={ordinalColumns.includes(ind.label)} onChange={checked => setOrdinalColumns(previous => checked ? [...new Set([...previous, ind.label])] : previous.filter(v => v !== ind.label))} /> {ind.label}</label>)}</div></>}
            {activeTab === 'ordinal_bootstrap' && <label className="modal__field"><span className="modal__label">Bootstrap samples (20–1000)</span><input className="modal__input" type="number" min={20} max={1000} value={ordinalSamples} onChange={e => setOrdinalSamples(Number(e.target.value))} /></label>}
            {activeTab.startsWith('experimental_') && <><p className="calculation-note">{activeTab === 'experimental_fimix' ? 'Fixed-overall-score structural mixture; it is not a complete FIMIX-PLS implementation.' : 'Bounded in-sample R² search; it is not the complete published PLS-POS procedure and supports up to 250 cases.'}</p><label className="modal__field"><span className="modal__label">Segments</span><input className="modal__input" type="number" min={2} max={10} value={segments} onChange={e => setSegments(Number(e.target.value))} /></label></>}
            {activeTab !== 'ordinal_pls' && <label className="modal__field"><span className="modal__label">Seed</span><input className="modal__input" type="number" min={0} value={prototypeSeed} onChange={e => setPrototypeSeed(Number(e.target.value))} /></label>}
          </div>}
          {activeTab === 'cta' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
              <label className="modal__field" style={{ marginBottom: 0 }}>
                <span className="modal__label">Subsamples</span>
                <input
                  type="number"
                  min={100}
                  step={100}
                  className="modal__input"
                  value={ctaSubsamples}
                  onChange={e => setCtaSubsamples(Number(e.target.value))}
                />
              </label>

              <div className="calculation-check">
                <Checkbox id="cta-parallel" checked={ctaParallel} onChange={setCtaParallel} />
                <label htmlFor="cta-parallel">Parallel processing</label>
              </div>

              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '12px' }}>
                <label className="modal__field" style={{ marginBottom: 0 }}>
                  <span className="modal__label">Test type</span>
                  <select
                    className="modal__input"
                    value={ctaTails}
                    onChange={e => setCtaTails(e.target.value as 'one' | 'two')}
                  >
                    <option value="two">Two-tailed</option>
                    <option value="one">One-tailed</option>
                  </select>
                </label>

                <label className="modal__field" style={{ marginBottom: 0 }}>
                  <span className="modal__label">Significance level</span>
                  <select
                    className="modal__input"
                    value={ctaAlpha}
                    onChange={e => setCtaAlpha(Number(e.target.value))}
                  >
                    <option value={0.1}>0.10</option>
                    <option value={0.05}>0.05</option>
                    <option value={0.01}>0.01</option>
                  </select>
                </label>
              </div>

              {ctaTails === 'one' && (
                <label className="modal__field" style={{ marginBottom: 0 }}>
                  <span className="modal__label">Expected tetrad direction</span>
                  <select
                    className="modal__input"
                    value={ctaDirection}
                    onChange={e => setCtaDirection(e.target.value as 'positive' | 'negative')}
                  >
                    <option value="positive">Positive (+)</option>
                    <option value="negative">Negative (-)</option>
                  </select>
                </label>
              )}

              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                <div className="calculation-check">
                  <Checkbox id="cta-random-seed" checked={ctaRandomSeed} onChange={setCtaRandomSeed} />
                  <label htmlFor="cta-random-seed">Random seed</label>
                </div>
                {!ctaRandomSeed && (
                  <label className="modal__field" style={{ marginBottom: 0 }}>
                    <span className="modal__label">Fixed seed</span>
                    <input
                      type="number"
                      min={0}
                      className="modal__input"
                      value={ctaSeed}
                      onChange={e => setCtaSeed(Number(e.target.value))}
                    />
                  </label>
                )}
              </div>
            </div>
          )}

          {/* IPMA setup */}
          {activeTab === 'ipma' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
              <label className="modal__field" style={{ marginBottom: 0 }}>
                <span className="modal__label">Target construct</span>
                <select
                  className="modal__input"
                  value={target}
                  onChange={e => setTarget(e.target.value)}
                >
                  <option value="">Select a construct</option>
                  {constructs.map(c => (
                    <option key={c.id} value={c.id}>
                      {c.name}
                    </option>
                  ))}
                </select>
              </label>

              <label className="modal__field" style={{ marginBottom: 0 }}>
                <span className="modal__label">Predecessors</span>
                <select
                  className="modal__input"
                  value={ipmaPredecessors}
                  onChange={e => setIpmaPredecessors(e.target.value as 'all' | 'direct')}
                >
                  <option value="all">All predecessors (direct and indirect)</option>
                  <option value="direct">Direct predecessors only</option>
                </select>
              </label>

              <div>
                <label className="modal__label" style={{ display: 'block', marginBottom: '6px' }}>
                  Indicator scale ranges
                </label>
                <div style={{ fontSize: '11px', color: 'var(--color-text-secondary)', marginBottom: '8px' }}>
                  Set minimum and maximum possible scale values to unscale indicator scores to 0-100.
                </div>
                <div style={{ maxHeight: 180, overflowY: 'auto', border: '1px solid var(--color-border-subtle)', borderRadius: 6 }}>
                  <table style={{ width: '100%', fontSize: '12px', borderCollapse: 'collapse' }}>
                    <thead style={{ background: 'var(--color-bg-subtle)', position: 'sticky', top: 0 }}>
                      <tr>
                        <th style={{ padding: '6px 8px', textAlign: 'left' }}>Indicator</th>
                        <th style={{ padding: '6px 8px', textAlign: 'left' }}>Observed range</th>
                        <th style={{ padding: '6px 8px', textAlign: 'left' }}>Scale min</th>
                        <th style={{ padding: '6px 8px', textAlign: 'left' }}>Scale max</th>
                      </tr>
                    </thead>
                    <tbody>
                      {observedRanges.map(r => (
                        <tr key={r.column} style={{ borderTop: '1px solid var(--color-border-subtle)' }}>
                          <td style={{ padding: '4px 8px', fontWeight: 500 }}>{r.column}</td>
                          <td style={{ padding: '4px 8px', color: 'var(--color-text-muted)' }}>
                            {Number.isFinite(r.min) ? `${r.min} - ${r.max}` : '-'}
                          </td>
                          <td style={{ padding: '4px 6px' }}>
                            <input
                              type="number"
                              className="modal__input"
                              style={{ height: '26px', fontSize: '11px', width: '70px' }}
                              placeholder={Number.isFinite(r.min) ? String(r.min) : ''}
                              value={scaleBounds[r.column]?.min || ''}
                              onChange={e => setScaleBounds(prev => ({
                                ...prev,
                                [r.column]: { min: e.target.value, max: prev[r.column]?.max || '' },
                              }))}
                            />
                          </td>
                          <td style={{ padding: '4px 6px' }}>
                            <input
                              type="number"
                              className="modal__input"
                              style={{ height: '26px', fontSize: '11px', width: '70px' }}
                              placeholder={Number.isFinite(r.max) ? String(r.max) : ''}
                              value={scaleBounds[r.column]?.max || ''}
                              onChange={e => setScaleBounds(prev => ({
                                ...prev,
                                [r.column]: { min: prev[r.column]?.min || '', max: e.target.value },
                              }))}
                            />
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            </div>
          )}

          {/* PLSpredict setup */}
          {activeTab === 'predict' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '14px' }}>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '12px' }}>
                <label className="modal__field" style={{ marginBottom: 0 }}>
                  <span className="modal__label">Number of folds (k-folds)</span>
                  <input
                    type="number"
                    min={2}
                    className="modal__input"
                    value={folds}
                    onChange={e => setFolds(Number(e.target.value))}
                  />
                </label>

                <label className="modal__field" style={{ marginBottom: 0 }}>
                  <span className="modal__label">Number of repetitions</span>
                  <input
                    type="number"
                    min={1}
                    className="modal__input"
                    value={repetitions}
                    onChange={e => setRepetitions(Number(e.target.value))}
                  />
                </label>
              </div>

              <label className="modal__field" style={{ marginBottom: 0 }}>
                <span className="modal__label">Prediction type</span>
                <select
                  className="modal__input"
                  value={antecedents}
                  onChange={e => setAntecedents(e.target.value as 'direct' | 'early')}
                >
                  <option value="direct">Direct antecedents</option>
                  <option value="early">Earliest antecedents</option>
                </select>
              </label>

              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                <div className="calculation-check">
                  <Checkbox id="predict-random-seed" checked={predictRandomSeed} onChange={setPredictRandomSeed} />
                  <label htmlFor="predict-random-seed">Random seed</label>
                </div>
                {!predictRandomSeed && (
                  <label className="modal__field" style={{ marginBottom: 0 }}>
                    <span className="modal__label">Fixed seed</span>
                    <input
                      type="number"
                      min={0}
                      className="modal__input"
                      value={predictSeed}
                      onChange={e => setPredictSeed(Number(e.target.value))}
                    />
                  </label>
                )}
              </div>
            </div>
          )}

          {/* PLS setup tab */}
          {activeTab === 'pls' && (
            <PlsSetupTab
              settings={plsSetup}
              onChange={setPlsSetup}
              indicators={indicators}
            />
          )}

          {/* Data setup tab */}
          {activeTab === 'data' && (
            <DataSetupTab
              settings={dataSetup}
              onChange={setDataSetup}
              dataGroups={dataGroups}
              datasetHeaders={datasetHeaders}
              hideWeightingVector={analysisType === 'predict'}
              completeCasesOnly={analysisType === 'pca' || analysisType === 'cta'}
            />
          )}
        </div>

        {!running && <CalculationPreflight estimator={titles[analysisType] || 'Calculation'}
          summary={preflight?.summary ?? ''} issues={issues} onConstruct={onConstruct} onGroups={onGroups}
          onSettings={() => setActiveTab(tabs[0].id)}
          onData={!datasetHeaders.length || ((isCbsem || structural) && !datasetId) ? onDataset : () => setActiveTab(tabs.find(tab => tab.id === 'data')?.id ?? tabs[0].id)} />}
        <div className="modal__footer">
          <button className="modal__btn-cancel" disabled={running} onClick={onClose}>
            Cancel
          </button>
          <button className="modal__btn-create" disabled={running || blocked} onClick={() => void run()}>
            {running ? 'Running…' : 'Run calculation'}
          </button>
        </div>
      </div>
    </div>
  );
};
export default AnalysisModal;
