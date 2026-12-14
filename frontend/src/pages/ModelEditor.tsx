import { EditableCanvasZoom } from '../components/CanvasZoomControl';
import { ResultsExportMenu } from '../components/ResultsExportMenu';
import { SearchAction } from '../components/SearchAction';
import { allResultSections, currentResultSections, type ResultExportFormat } from '../utils/resultExport';
import { exportResultFile, type ReportConfig } from '../utils/reportGenerator';
import { NodeAppearance, type NodeStyle } from '../components/NodeAppearance';
import { ConnectionAppearance, type ConnectionStyle } from '../components/ConnectionAppearance';
import { PathTemplateModal } from '../components/PathTemplateModal';
import { familyAnalyses, isStructuralAnalysis, modelFamily } from '../utils/model-families';
import { ModelCalculationModal } from '../components/ModelCalculationModal';
import type { ModelCalculationSettings } from '../components/ModelCalculationModal';
import React, { useEffect, useState, useRef, useMemo } from 'react';
import { useNavigate } from 'react-router-dom';
import { useStore, getStudyDatasets } from '../store';
import { initModelCanvas, exportModelSpec, getModelCanvasState, loadModelCanvasState, setCanvasResults, renderModelCanvas, clearModelCanvas, resetModelStyles, setCanvasDatasetColumns, updateModeratingEffect, deleteModeratingEffect, getSelectedModeratingEffect, hasInvalidLatentVariables, getCanvasGridColors, fitToScreen } from '../utils/model-canvas';
import { getDisconnectedConstructIds, selectCanvasNodeById } from '../utils/model-canvas';
import { BootstrapModal } from '../components/BootstrapModal';
import { AnalysisModal } from '../components/AnalysisModal';
import { CalculationMenu } from '../components/CalculationMenu';
import { ModelFitResults } from '../components/ModelFitResults';
import { ResultsNavigation, getResultExportPages, resultCalculationLabel } from '../components/ResultsNavigation';
import { HypothesisTestingPanel } from '../components/HypothesisTestingPanel';
import type { Hypotheses, Hypothesis } from '../utils/hypotheses';
import { SpecificIndirectResults } from '../components/SpecificIndirectResults';
import { ModerationDetails, moderationSections } from '../components/ModerationDetails';
import { RunDetails } from '../components/RunDetails';
import { hasRunDetails } from '../utils/run-details';
import { AnalysisRunDetails, StandaloneAnalysisResults, standaloneAnalysisTitles, standaloneAnalysisSections, standaloneAnalysisSectionIndex } from '../components/StandaloneAnalysisResults';
import { BootstrapInference, bootstrapResultPages } from '../components/BootstrapInference';
import { ModelDataResults, modelDataResultPages, fullTableExportTabs } from '../components/ModelDataResults';
import { CollinearityResults } from '../components/CollinearityResults';
import RedundancyWizardModal from '../components/RedundancyWizardModal';
import { DiagramExportModal } from '../components/DiagramExportModal';
import { ReportExportModal } from '../components/ReportExportModal';
import { copyAllTablesFromContainer } from '../utils/tableExport';
import { PermutationDialog } from '../mga/PermutationDialog';
import { MgaDialog } from '../mga/MgaDialog';
import { MgaActiveTableView } from '../mga/MgaActiveTableView';
import { createMgaPlsResults, getMgaCanvasResultForMode } from '../mga/mgaToCanvas';
import { getGroupRows } from '../mga/groupUtils';
import type { ParsedDataset } from '../utils/dataset-parser';
import { parseDatasetFile, processData } from '../utils/dataset-parser';
import { api, type ValidationResponse } from '../utils/api';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';
import { makeResultIndicatorNames } from '../utils/result-indicator-names';

import {
  Upload, Trash2, RotateCcw, AlertTriangle, History, Check,
  GitCompare, Copy, Download, Save
} from 'lucide-react';
import AppSidebar from '../components/AppSidebar';
import '../model-canvas.css';
import '../results.css';



function isModelTopologyEqual(specA: any, specB: any): boolean {
  if (!specA || !specB) return false;

  // 1. Constructs: ID, measurement type, and attached indicators
  const cA = (specA.constructs || []).map((c: any) => {
    const rawType = typeof c.type === 'string' ? c.type : (c.type?.value || 'reflective');
    const inds = (c.indicators || []).slice().sort().join(',');
    return `${c.id}:${rawType.toLowerCase()}:${inds}:${Boolean(c.is_control)}`;
  }).sort();

  const cB = (specB.constructs || []).map((c: any) => {
    const rawType = typeof c.type === 'string' ? c.type : (c.type?.value || 'reflective');
    const inds = (c.indicators || []).slice().sort().join(',');
    return `${c.id}:${rawType.toLowerCase()}:${inds}:${Boolean(c.is_control)}`;
  }).sort();

  if (cA.length !== cB.length || cA.some((val: string, idx: number) => val !== cB[idx])) {
    return false;
  }

  if ((specA.regression_intercept !== false) !== (specB.regression_intercept !== false)) return false;

  // 2. Indicators
  const iA = (specA.indicators || []).map((i: any) => `${i.id}:${i.column || i.name || i.id}`).sort();
  const iB = (specB.indicators || []).map((i: any) => `${i.id}:${i.column || i.name || i.id}`).sort();
  if (iA.length !== iB.length || iA.some((val: string, idx: number) => val !== iB[idx])) {
    return false;
  }

  // 3. Paths (support both from/to and from_node/to_node)
  const pA = (specA.paths || []).map((p: any) => `${p.from || p.from_node}->${p.to || p.to_node}`).sort();
  const pB = (specB.paths || []).map((p: any) => `${p.from || p.from_node}->${p.to || p.to_node}`).sort();
  if (pA.length !== pB.length || pA.some((val: string, idx: number) => val !== pB[idx])) {
    return false;
  }

  // Effect positions are visual only; their endpoints and methods change the model.
  for (const [key, fields] of [
    ['moderating_effects', ['id', 'source', 'target', 'moderator', 'method', 'standardize', 'attachToModId']],
    ['quadratic_effects', ['id', 'predictor_construct', 'target_construct']],
    ['gaussian_copulas', ['id', 'source_construct', 'target_construct']],
    ['cbsem_covariances', ['from', 'to']],
  ] as Array<[string, string[]]>) {
    const normalize = (spec: any) => (spec[key] || []).map((effect: any) => JSON.stringify(fields.map(field => effect[field] ?? null))).sort();
    const left = normalize(specA);
    const right = normalize(specB);
    if (left.length !== right.length || left.some((value: string, index: number) => value !== right[index])) return false;
  }

  return true;
}

function calculationList(analyses: string[]): string[] {
  const allowed = new Set(['pls', '_saved_consistent_pls', '_saved_mga', '_saved_consistent_mga', '_saved_permutation', '_saved_consistent_permutation', 'cta', 'ipma', 'predict', 'pca', 'cbsem', 'cbsem_bootstrap', 'cbsem_mga', 'cbsem_invariance', 'cbsem_mga_comparison', 'cbsem_comparison', 'cbsem_pca', 'ordinal_pls', 'ordinal_bootstrap', 'experimental_fimix', 'experimental_pos']);
  return Array.from(new Set(analyses.map(id => id === '_saved_bootstrap' ? 'pls' : id === '_saved_consistent_bootstrap' ? '_saved_consistent_pls' : id === '_saved_pls' && !analyses.includes('pls') ? 'pls' : id).filter(id => allowed.has(id) || isStructuralAnalysis(id))));
}

const ModelEditor = () => {
  const navigate = useNavigate();
  const {
    workspaces,
    activeWorkspaceId,
    studies,
    activeStudyId,
    activeModelId,
    models,
    datasetsByStudy,
    setStudyDataset,
    addStudyDataset,
    setStudyDatasets,
    setModelDatasetId,
    lastUsedDatasetByStudy,
    setStudyLastDatasetId,
    touchStudy,
    openTab,
    addStudySnapshot,
    setStudySnapshots,
    modelResultsCache,
    setModelResultCache,
    addModel,
    setActiveModel,
    theme,
    settings,
    tabs,
    activeTabId,
    setModelTabLocation,
  } = useStore();
  
  const currentTab = tabs.find(t => t.id === activeTabId);
  const effectiveModelId = currentTab?.modelId || activeModelId;
  const effectiveStudyId = currentTab?.studyId || activeStudyId;
  const activeWorkspace = workspaces.find(w => w.id === (currentTab?.workspaceId || activeWorkspaceId));
  const activeStudy = studies.find(s => s.id === effectiveStudyId);
  const activeModel = models.find(model => model.id === effectiveModelId);
  const family = modelFamily(activeModel?.type);
  const isCbsem = family === 'CB-SEM';
  const isRegression = family === 'Regression';
  const isStandaloneFamily = family !== 'PLS-SEM';
  const hypothesisModel = effectiveModelId || 'default';
  const hypothesisPath = isStandaloneFamily ? undefined : activeStudy?.path;
  const hypothesisScope = JSON.stringify([hypothesisPath, hypothesisModel]);
  const [hypothesisState, setHypothesisState] = useState<{ scope: string; entries?: Hypotheses; error?: string }>();
  const activeHypotheses = hypothesisState?.scope === hypothesisScope ? hypothesisState : undefined;
  useEffect(() => {
    if (!hypothesisPath) return;
    let ignore = false;
    api.loadHypotheses(hypothesisPath, hypothesisModel).then(entries => {
      if (!ignore) setHypothesisState({ scope: hypothesisScope, entries });
    }).catch(cause => {
      if (!ignore) setHypothesisState({ scope: hypothesisScope, error: cause instanceof Error ? cause.message : 'Could not load hypotheses.' });
    });
    return () => { ignore = true; };
  }, [hypothesisPath, hypothesisModel, hypothesisScope]);

  async function saveModelHypothesis(key: string, value: Hypothesis | null) {
    if (!hypothesisPath || !activeHypotheses?.entries) throw new Error('Open a saved model to link hypotheses.');
    await api.saveHypothesis(hypothesisPath, hypothesisModel, key, value);
    setHypothesisState(previous => {
      if (previous?.scope !== hypothesisScope) return previous;
      const entries = { ...previous.entries };
      if (value) entries[key] = value;
      else delete entries[key];
      return { scope: hypothesisScope, entries };
    });
  }
  const isStructured = Boolean(familyAnalyses[family]);
  const isCanvasLoadingRef = useRef(true);
  const suppressStaleCheckRef = useRef(true);

  const studyDatasets = useMemo(
    () => getStudyDatasets(datasetsByStudy, effectiveStudyId || ''),
    [datasetsByStudy, effectiveStudyId]
  );

  const canvasGridColors = useMemo(() => {
    return getCanvasGridColors(settings?.canvasBgColor);
  }, [settings?.canvasBgColor, theme, settings?.theme]);

  useEffect(() => {
    renderModelCanvas();
  }, [theme, settings?.theme, settings?.darkVariant]);

  const [currentView, setCurrentView] = useState<'model' | 'results'>(() => currentTab?.modelView || 'model');
  const currentViewRef = useRef(currentView);
  currentViewRef.current = currentView;
  const canvasTopologyRef = useRef<any>(null);
  const [activeDataset, setActiveDataset] = useState<ParsedDataset | null>(() => {
    if (!effectiveStudyId) return null;
    const list = getStudyDatasets(datasetsByStudy, effectiveStudyId || '');
    if (activeModel?.datasetId) {
      const found = list.find(d => d.id === activeModel.datasetId);
      if (found) return found;
    }
    const lastUsedDsId = lastUsedDatasetByStudy[effectiveStudyId]
      || models.find(m => m.studyId === effectiveStudyId && m.datasetId)?.datasetId;
    if (lastUsedDsId) {
      const found = list.find(d => d.id === lastUsedDsId);
      if (found) return found;
    }
    if (list.length === 1) return list[0];
    return null;
  });

  const activeDatasetRef = useRef<ParsedDataset | null>(activeDataset);
  useEffect(() => {
    activeDatasetRef.current = activeDataset;
  }, [activeDataset]);

  const [isDatasetMenuOpen, setIsDatasetMenuOpen] = useState(false);
  const datasetDropdownRef = useRef<HTMLDivElement>(null);
  const datasetButtonRef = useRef<HTMLButtonElement>(null);

  const [isImporting, setIsImporting] = useState(false);
  const [isBootstrapModalOpen, setIsBootstrapModalOpen] = useState(false);
  const [bootstrapConsistent, setBootstrapConsistent] = useState(false);
  const [modelSettingsOpen, setModelSettingsOpen] = useState(false);
  const [modelSettingsConsistent, setModelSettingsConsistent] = useState(false);
  const [isPermutationModalOpen, setIsPermutationModalOpen] = useState(false);
  const [permutationConsistent, setPermutationConsistent] = useState(false);
  const [isMgaModalOpen, setIsMgaModalOpen] = useState(false);
  const [mgaConsistent, setMgaConsistent] = useState(false);
  const [mgaCanvasMode, setMgaCanvasMode] = useState<'group_a' | 'group_b' | 'difference'>('group_a');
  const [isAnalysisModalOpen, setIsAnalysisModalOpen] = useState(false);
  const [savingGscaScores, setSavingGscaScores] = useState(false);
  const [showPathTemplate, setShowPathTemplate] = useState(false);
  const [analysisModalType, setAnalysisModalType] = useState<string>('predict');
  const [analysisResultsMap, setAnalysisResultsMap] = useState<Record<string, any>>({});
  const [availableAnalyses, setAvailableAnalyses] = useState<string[]>([]);
  const [savedCalculations, setSavedCalculations] = useState<string[]>([]);
  const [activeCalculation, setActiveCalculation] = useState(() => {
    const savedCalculation = currentTab?.resultCalculation;
    if (savedCalculation === '_saved_bootstrap') return 'pls';
    if (savedCalculation === '_saved_consistent_bootstrap') return '_saved_consistent_pls';
    return savedCalculation || (isCbsem ? 'cbsem' : familyAnalyses[family]?.[0] ?? 'pls');
  });
  const openCurrentCalculationSettings = () => {
    if (activeResultTab.startsWith('bootstrap_')) {
      setBootstrapConsistent(activeCalculation === '_saved_consistent_pls' || activeCalculation === '_saved_consistent_bootstrap');
      setIsBootstrapModalOpen(true);
      return;
    }
    if (isStructuralAnalysis(activeCalculation)) {
      setAnalysisModalType(activeCalculation);
      setIsAnalysisModalOpen(true);
      return;
    }
    switch (activeCalculation) {
      case 'pls':
      case '_saved_pls':
      case '_saved_consistent_pls':
        setModelSettingsConsistent(activeCalculation === '_saved_consistent_pls');
        setModelSettingsOpen(true);
        break;
      case '_saved_bootstrap':
      case '_saved_consistent_bootstrap':
        setBootstrapConsistent(activeCalculation === '_saved_consistent_bootstrap');
        setIsBootstrapModalOpen(true);
        break;
      case '_saved_mga':
      case '_saved_consistent_mga':
        setMgaConsistent(activeCalculation === '_saved_consistent_mga');
        setIsMgaModalOpen(true);
        break;
      case '_saved_permutation':
      case '_saved_consistent_permutation':
        setPermutationConsistent(activeCalculation === '_saved_consistent_permutation');
        setIsPermutationModalOpen(true);
        break;
      case 'cta': case 'ipma': case 'predict': case 'pca': case 'cbsem': case 'cbsem_bootstrap': case 'cbsem_mga': case 'cbsem_invariance': case 'cbsem_mga_comparison': case 'cbsem_comparison': case 'cbsem_pca': case 'ordinal_pls': case 'ordinal_bootstrap': case 'experimental_fimix': case 'experimental_pos':
        setAnalysisModalType(activeCalculation);
        setIsAnalysisModalOpen(true);
        break;
      default:
        setSaveToast('This calculation cannot be rerun from here. Choose it from Calculate.');
    }
  };
  const refreshSavedCalculations = async () => {
    if (!activeStudy?.path) return;
    const requestedModel = analysisModelKey;
    const analyses = await api.listProjectAnalyses(activeStudy.path, effectiveModelId || undefined);
    if (analysisModelKeyRef.current === requestedModel) setSavedCalculations(calculationList(analyses));
  };
  const [analysisLoading, setAnalysisLoading] = useState<Record<string, boolean>>({});
  const [analysisErrors, setAnalysisErrors] = useState<Record<string, string>>({});
  const [analysisStale, setAnalysisStale] = useState<Record<string, boolean>>({});
  const [, setLatestAnalysis] = useState<{ id: string; revision: number }>();
  const analysisModelKey = `${activeStudy?.path || ''}::${effectiveModelId || 'default'}`;
  const analysisModelKeyRef = useRef(analysisModelKey);
  analysisModelKeyRef.current = analysisModelKey;
  const resultSelectionRequestRef = useRef(0);
  const loadCalculation = async (projectPath: string, modelId: string | undefined, id: string) => {
    const baseId = id === '_saved_bootstrap' ? 'pls' : id === '_saved_consistent_bootstrap' ? '_saved_consistent_pls' : id;
    const base = await api.loadProjectResults(projectPath, 'pls', modelId, baseId);
    if (base.error) return base;
    if (baseId !== 'pls' && baseId !== '_saved_consistent_pls') return base;
    const legacyId = baseId === 'pls' ? '_saved_bootstrap' : '_saved_consistent_bootstrap';
    const legacy = await api.loadProjectResults(projectPath, 'pls', modelId, legacyId);
    if (!base.results) {
      if (legacy.error) return legacy;
      if (legacy.results) return legacy;
      if (baseId === 'pls') return api.loadProjectResults(projectPath, 'pls', modelId, '_saved_pls');
      return base;
    }
    if (legacy.results && !base.results.bootstrap && base.spec && legacy.spec &&
        JSON.stringify(base.spec) === JSON.stringify(legacy.spec) &&
        base.dataset_id === legacy.dataset_id &&
        JSON.stringify(base.results.settings) === JSON.stringify(legacy.results.settings) &&
        (legacy.created_at || '') >= (base.created_at || '')) return legacy;
    return base;
  };
  useEffect(() => {
    let cancelled = false;
    setAnalysisResultsMap({});
    setAvailableAnalyses([]);
    setSavedCalculations([]);
    setAnalysisLoading({});
    setAnalysisErrors({});
    setAnalysisStale({});
    setLatestAnalysis(undefined);
    if (activeStudy?.path) {
      const projectPath = activeStudy.path;
      void api.listProjectAnalyses(projectPath, effectiveModelId || undefined).then(async analyses => {
        if (cancelled) return;
        setSavedCalculations(calculationList(analyses));
        const visibleAnalyses = analyses.filter(id => isStructured ? (familyAnalyses[family] || []).some(value => value === id) : isCbsem ? id.startsWith('cbsem') : id !== 'pls' && !id.startsWith('_saved_'));
        if (isStandaloneFamily && visibleAnalyses.length) {
          const id = currentTab?.resultCalculation && visibleAnalyses.includes(currentTab.resultCalculation)
            ? currentTab.resultCalculation : visibleAnalyses[0];
          setActiveCalculation(id);
          const savedTab = currentTab?.resultSection;
          setActiveResultTab(savedTab?.startsWith('analysis_') && currentTab?.resultCalculation === id ? savedTab : `analysis_${id}`);
        }
        setAvailableAnalyses(previous => Array.from(new Set([...previous, ...visibleAnalyses])));
        const saved = await Promise.all(visibleAnalyses.map(async id => ({
          id,
          response: await api.loadProjectResults(projectPath, 'pls', effectiveModelId || undefined, id),
        })));
        if (cancelled) return;
        setAnalysisResultsMap(previous => ({ ...Object.fromEntries(saved.filter(({ response }) => response.results != null).map(({ id, response }) => [id, response.results])), ...previous }));
        setAnalysisStale(previous => ({ ...Object.fromEntries(saved.filter(({ response }) => response.results != null).map(({ id, response }) => [id, Boolean(response.stale)])), ...previous }));
      });
    }
    return () => { cancelled = true; };
  }, [effectiveModelId, activeStudy?.path, family]);

  const saveGscaScores = async () => {
    if (!activeStudy?.path || !effectiveStudyId || savingGscaScores) return;
    setSavingGscaScores(true);
    try {
      const result = await api.saveGscaScoreDataset(activeStudy.path, effectiveModelId || undefined);
      if (result.error || !result.dataset_id || !result.columns || !result.rows) throw new Error(result.error || 'Could not save component scores.');
      const dataset = processData(result.dataset_name || 'GSCA scores', result.columns, result.rows);
      dataset.id = result.dataset_id;
      addStudyDataset(effectiveStudyId, dataset);
      openTab({ type: 'dataset', title: dataset.filename, datasetId: dataset.id, studyId: effectiveStudyId, workspaceId: activeWorkspaceId });
    } catch (error) {
      setSaveToast(error instanceof Error ? error.message : 'Could not save component scores.');
    } finally {
      setSavingGscaScores(false);
    }
  };

  const loadAnalysis = async (id: string) => {
    if (!activeStudy?.path) return;
    const requestedModel = analysisModelKey;
    setAnalysisLoading(previous => ({ ...previous, [id]: true }));
    setAnalysisErrors(previous => ({ ...previous, [id]: '' }));
    const response = await api.loadProjectResults(activeStudy.path, 'pls', effectiveModelId || undefined, id);
    if (analysisModelKeyRef.current !== requestedModel) return;
    setAnalysisLoading(previous => ({ ...previous, [id]: false }));
    if (response?.results != null) {
      setAnalysisResultsMap(previous => ({ ...previous, [id]: response.results }));
      setAnalysisStale(previous => ({ ...previous, [id]: Boolean(response.stale) }));
    } else {
      setAnalysisErrors(previous => ({ ...previous, [id]: response?.error || 'Could not load this analysis.' }));
    }
  };
  useEffect(() => {
    if (isStandaloneFamily) {
      const base = isCbsem ? 'cbsem' : isRegression && activeCalculation === 'logistic_regression' ? 'logistic_regression' : familyAnalyses[family]?.[0];
      const fallback = isRegression ? 'logistic_regression' : undefined;
      const id = base && analysisResultsMap[base] ? base : fallback;
      setCanvasResults(id && !analysisStale[id] ? analysisResultsMap[id] || null : null);
    }
  }, [family, effectiveModelId, analysisResultsMap, analysisStale, activeCalculation]);

  const [variableFilter, setVariableFilter] = useState('');
  const [isVarSearchOpen, setIsVarSearchOpen] = useState(false);
  const [isCalcMenuOpen, setIsCalcMenuOpen] = useState(false);
  const exportTableArea = useRef<HTMLDivElement>(null);
  const [areCategoriesCollapsed, setAreCategoriesCollapsed] = useState(false);
  const [collapsedCategories, setCollapsedCategories] = useState<Set<string>>(new Set());
  const [selectedVarNames, setSelectedVarNames] = useState<Set<string>>(new Set());
  const [lastSelectedVar, setLastSelectedVar] = useState<string | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const calcDropdownRef = useRef<HTMLDivElement>(null);
  const autoSaveTimerRef = useRef<any>(null);
  const [isRulesDrawerOpen, setIsRulesDrawerOpen] = useState(false);
  const [isGlossaryModalOpen, setIsGlossaryModalOpen] = useState(false);
  const [selectedModeration, setSelectedModeration] = useState<any | null>(null);

  const moderationHelper = useMemo(() => {
    if (!selectedModeration) return null;
    let canvasNodes: any[] = [];
    try {
      const state = getModelCanvasState();
      canvasNodes = state?.nodes || [];
    } catch (e) {}

    const modNode = canvasNodes.find((n: any) => n.id === selectedModeration.moderator);
    const predNode = canvasNodes.find((n: any) => n.id === selectedModeration.source);
    const outNode = canvasNodes.find((n: any) => n.id === selectedModeration.target);

    const modLabel = modNode?.label || selectedModeration.moderator;
    const predLabel = predNode?.label || selectedModeration.source;
    const outLabel = outNode?.label || selectedModeration.target;

    const isModSingleItem = (modNode?.indicators?.length ?? 1) === 1;
    const isPredMultiItem = (predNode?.indicators?.length ?? 1) > 1;
    const showWarning = isModSingleItem && isPredMultiItem && (selectedModeration.method === 'orthogonalizing' || selectedModeration.method === 'product_indicator');

    return {
      modLabel,
      predLabel,
      outLabel,
      isModSingleItem,
      isPredMultiItem,
      showWarning
    };
  }, [selectedModeration]);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (calcDropdownRef.current && !calcDropdownRef.current.contains(e.target as Node)) {
        setIsCalcMenuOpen(false);
      }
      if (
        datasetDropdownRef.current &&
        !datasetDropdownRef.current.contains(e.target as Node) &&
        datasetButtonRef.current &&
        !datasetButtonRef.current.contains(e.target as Node)
      ) {
        setIsDatasetMenuOpen(false);
      }
    };
    if (isCalcMenuOpen || isDatasetMenuOpen) {
      document.addEventListener('mousedown', handleClickOutside);
    }
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
    };
  }, [isCalcMenuOpen, isDatasetMenuOpen]);

  useEffect(() => {
    // Default to collapsed sidebar in canvas/results page to maximize space if not locked
    if (!useStore.getState().settings.lockExpandedSidebar) {
      useStore.getState().setSidebarCollapsed(true);
    }
  }, []);

  const [connectionStyle, setConnectionStyle] = useState<ConnectionStyle | null>(null);
  const [nodeStyle, setNodeStyle] = useState<NodeStyle | null>(null);
  const [openDropdown, setOpenDropdown] = useState<string | null>(null);

  useEffect(() => {
    const handleClose = (e: MouseEvent) => {
      if (!(e.target as Element | null)?.closest('.appearance-toolbar')) setOpenDropdown(null);
    };
    const handleEscape = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenDropdown(null);
    };
    let selection: string | undefined;
    const handleSelectionChange = () => {
      const node = (window as any).getSelectedNodeInfo?.() ?? null;
      const edge = node ? null : (window as any).getSelectedEdgeInfo?.() ?? null;
      const nextSelection = (node || edge)?.id;
      if (nextSelection !== selection) setOpenDropdown(null);
      selection = nextSelection;
      setConnectionStyle(edge);
      setNodeStyle(node);
    };
    window.addEventListener('click', handleClose);
    window.addEventListener('keydown', handleEscape);
    window.addEventListener('canvas-appearance-selection', handleSelectionChange);
    return () => {
      window.removeEventListener('click', handleClose);
      window.removeEventListener('keydown', handleEscape);
      window.removeEventListener('canvas-appearance-selection', handleSelectionChange);
    };
  }, []);

  const [autoSaveStatus, setAutoSaveStatus] = useState<'saved' | 'saving' | 'error' | null>('saved');
  const [autoSaveError, setAutoSaveError] = useState<string | null>(null);
  const [isSaving, setIsSaving] = useState(false);
  const [saveToast, setSaveToast] = useState<string | null>(null);
  const [isValidating, setIsValidating] = useState(false);
  const [isCalculating, setIsCalculating] = useState(false);
  const [validationModal, setValidationModal] = useState<ValidationResponse | null>(null);
  const [validationSuccessToast, setValidationSuccessToast] = useState<string | null>(null);
  const [plsResults, setPlsResults] = useState<any>(null);
  const plsResultsRef = useRef<any>(null);
  const [activeResultTab, setActiveResultTab] = useState<string>(() => currentTab?.resultSection || 'path_coefficients');
  const [tableModes, setTableModes] = useState<Record<string, 'matrix' | 'list'>>({});

  const getTableMode = (key: string): 'matrix' | 'list' => tableModes[key] || 'list';
  const setTableMode = (key: string, mode: 'matrix' | 'list') => {
    setTableModes(prev => ({ ...prev, [key]: mode }));
  };

  // Model tabs behave like browser tabs: preserve the exact view and result section
  // while another workspace or document is active.
  useEffect(() => {
    if (currentTab?.type === 'model') {
      setModelTabLocation(currentTab.id, currentView, activeResultTab, activeCalculation);
    }
  }, [currentTab?.id, currentTab?.type, currentView, activeResultTab, activeCalculation, setModelTabLocation]);

  // Canvas HUD confirmation popovers ('reset' | 'clear' | null)
  const [hudConfirm, setHudConfirm] = useState<'reset' | 'clear' | null>(null);

  // Model Outdated & Revert Tracking
  const [isModelOutdated, setIsModelOutdated] = useState(false);
  const [lastCalculatedModel, setLastCalculatedModel] = useState<{ spec: any; layout: any } | null>(null);
  const lastCalculatedModelRef = useRef<{ spec: any; layout: any } | null>(null);

  // Live Auto-Recalculate After First Calculation
  const [hasCalculatedOnce, setHasCalculatedOnce] = useState(false);
  const hasCalculatedOnceRef = useRef(false);
  const isAutoCalculatingRef = useRef(false);

  // Snapshot modal state
  const [isSnapshotModalOpen, setIsSnapshotModalOpen] = useState(false);

  // Redundancy Analysis Wizard state
  const [isRedundancyWizardOpen, setIsRedundancyWizardOpen] = useState(false);
  const [wizardTargetConstructId, setWizardTargetConstructId] = useState<string | null>(null);

  useEffect(() => {
    (window as any)._openRedundancyWizard = (constructId: string) => {
      setWizardTargetConstructId(constructId);
      setIsRedundancyWizardOpen(true);
    };
    return () => {
      delete (window as any)._openRedundancyWizard;
    };
  }, []);
  const [snapshotName, setSnapshotName] = useState('');
  const [snapshotTargetStudyId, setSnapshotTargetStudyId] = useState<string>('');
  const [isSavingSnapshot, setIsSavingSnapshot] = useState(false);
  const [isExportModalOpen, setIsExportModalOpen] = useState(false);
  const [reportExportConfig, setReportExportConfig] = useState<ReportConfig | null>(null);
  const exportingResults = useRef(false);
  const [copiedPageTable, setCopiedPageTable] = useState(false);

  useEffect(() => {
    (window as any).openExportDiagramModal = () => setIsExportModalOpen(true);
    (window as any)._customClearCanvasHandler = (e: any) => {
      e?.preventDefault?.();
      e?.stopPropagation?.();
      setHudConfirm('clear');
    };
    (window as any)._customResetStylesHandler = (e: any) => {
      e?.preventDefault?.();
      e?.stopPropagation?.();
      setHudConfirm('reset');
    };
    return () => {
      delete (window as any)._customClearCanvasHandler;
      delete (window as any)._customResetStylesHandler;
    };
  }, []);

  // Auto-close confirmation popups when tapping/clicking outside (e.g. on canvas) or pressing Escape
  useEffect(() => {
    if (!hudConfirm) return;

    const handlePointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement | null;
      if (!target) return;
      if (
        target.closest('.canvas-hud-confirm-popover') ||
        target.closest('#hud-reset') ||
        target.closest('#hud-clear')
      ) {
        return;
      }
      setHudConfirm(null);
    };

    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setHudConfirm(null);
      }
    };

    window.addEventListener('pointerdown', handlePointerDown, true);
    window.addEventListener('keydown', handleKeyDown);

    return () => {
      window.removeEventListener('pointerdown', handlePointerDown, true);
      window.removeEventListener('keydown', handleKeyDown);
    };
  }, [hudConfirm]);


  useEffect(() => {
    if (!effectiveStudyId) {
      setActiveDataset(null);
      activeDatasetRef.current = null;
      return;
    }

    const currentDatasets = getStudyDatasets(datasetsByStudy, effectiveStudyId || '');

    if (currentDatasets.length > 0) {
      // 1. If model has an assigned datasetId, use it
      if (activeModel?.datasetId) {
        const found = currentDatasets.find(d => d.id === activeModel.datasetId);
        if (found) {
          setActiveDataset(found);
          activeDatasetRef.current = found;
          return;
        }
      }

      // 2. If study has a last-used dataset or any model in this study used a dataset, or only 1 dataset, remember and use it!
      const lastUsedDsId = lastUsedDatasetByStudy[effectiveStudyId]
        || models.find(m => m.studyId === effectiveStudyId && m.datasetId)?.datasetId;
      const fallbackDs = (lastUsedDsId && currentDatasets.find(d => d.id === lastUsedDsId))
        || (currentDatasets.length === 1 ? currentDatasets[0] : null);

      if (fallbackDs) {
        setActiveDataset(fallbackDs);
        activeDatasetRef.current = fallbackDs;
        if (effectiveModelId && fallbackDs.id) {
          setModelDatasetId(effectiveModelId, fallbackDs.id);
        }
        return;
      }

      // 3. Otherwise (multiple datasets and none chosen yet for this study), show picker
      setActiveDataset(null);
      activeDatasetRef.current = null;
      return;
    }

    // If store has no datasets for this study yet, try to load from backend SQLite
    if (activeStudy?.path) {
      api.listProjectDatasets(activeStudy.path).then(async (res) => {
        if (res && Array.isArray(res.datasets) && res.datasets.length > 0) {
          const loaded: ParsedDataset[] = [];
          for (const summary of res.datasets) {
            try {
              const dataRes = await api.loadProjectData(activeStudy.path, summary.id);
              if (dataRes && Array.isArray(dataRes.columns) && Array.isArray(dataRes.rows)) {
                const parsed = processData(dataRes.dataset_name || summary.name || 'Dataset', dataRes.columns, dataRes.rows);
                parsed.id = summary.id;
                parsed.dataGroups = dataRes.dataGroups || dataRes.data_groups || [];
                loaded.push(parsed);
              }
            } catch (err) {
              console.warn('Failed loading dataset item:', summary.id, err);
            }
          }
          if (loaded.length > 0) {
            setStudyDatasets(effectiveStudyId, loaded);
            const targetDsId = activeModel?.datasetId
              || lastUsedDatasetByStudy[effectiveStudyId]
              || models.find(m => m.studyId === effectiveStudyId && m.datasetId)?.datasetId;
            const found = (targetDsId && loaded.find(d => d.id === targetDsId))
              || (loaded.length === 1 ? loaded[0] : null);
            if (found) {
              setActiveDataset(found);
              activeDatasetRef.current = found;
              if (effectiveModelId && found.id) {
                setModelDatasetId(effectiveModelId, found.id);
              }
            } else {
              setActiveDataset(null);
              activeDatasetRef.current = null;
            }
          }
        } else {
          // Fallback to legacy single loadProjectData
          api.loadProjectData(activeStudy.path).then((dataRes) => {
            if (dataRes && Array.isArray(dataRes.columns) && Array.isArray(dataRes.rows) && dataRes.rows.length > 0) {
              const datasetName = dataRes.dataset_name || `${activeStudy.name} Data`;
              const parsed = processData(datasetName, dataRes.columns, dataRes.rows);
              parsed.id = (dataRes as any).dataset_id || dataRes.id || `ds_${Date.now()}`;
              parsed.dataGroups = dataRes.dataGroups || dataRes.data_groups || [];
              setStudyDatasets(effectiveStudyId, [parsed]);
              setActiveDataset(parsed);
              activeDatasetRef.current = parsed;
              if (effectiveModelId && parsed.id) {
                setModelDatasetId(effectiveModelId, parsed.id);
              }
            } else {
              setActiveDataset(null);
              activeDatasetRef.current = null;
            }
          }).catch(() => {
            setActiveDataset(null);
            activeDatasetRef.current = null;
          });
        }
      }).catch(console.warn);
    } else {
      setActiveDataset(null);
      activeDatasetRef.current = null;
    }
  }, [effectiveStudyId, activeModel?.datasetId, activeStudy?.path, datasetsByStudy, lastUsedDatasetByStudy]);

  useEffect(() => {
    const cols = activeDataset?.variables?.map(v => v.name) || [];
    setCanvasDatasetColumns(cols);
  }, [activeDataset]);

  const handleSelectDataset = async (dataset: ParsedDataset) => {
    setActiveDataset(dataset);
    activeDatasetRef.current = dataset;
    if (effectiveModelId && dataset.id) {
      setModelDatasetId(effectiveModelId, dataset.id);
    }
    if (effectiveStudyId && dataset.id) {
      setStudyLastDatasetId(effectiveStudyId, dataset.id);
    }
    const cols = dataset.variables.map(v => v.name);
    setCanvasDatasetColumns(cols);

    // Save model spec with dataset_id directly to disk immediately!
    if (activeStudy?.path) {
      try {
        const spec = exportModelSpec();
        spec.dataset_id = dataset.id;
        const layout = getModelCanvasState();
        await api.saveProjectModel(activeStudy.path, spec, layout, effectiveModelId || undefined);
        setAutoSaveStatus('saved');
      } catch (err) {
        console.warn('Failed to save dataset_id with model:', err);
      }
    }
  };

  const handleFileUpload = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    try {
      setIsImporting(true);
      const parsed = await parseDatasetFile(file);
      await handleImportComplete(parsed);
      if (effectiveStudyId) {
        openTab({
          type: 'dataset',
          title: parsed.filename,
          studyId: effectiveStudyId,
          datasetId: parsed.id,
          workspaceId: activeWorkspaceId,
        });
      }
    } catch (err) {
      alert("Error importing file: " + err);
    } finally {
      setIsImporting(false);
      if (fileInputRef.current) fileInputRef.current.value = '';
    }
  };

  const handleImportComplete = async (dataset: ParsedDataset) => {
    const dsId = dataset.id || `ds_${Date.now()}`;
    const newDs = { ...dataset, id: dsId };
    setActiveDataset(newDs);
    activeDatasetRef.current = newDs;
    if (effectiveStudyId) {
      addStudyDataset(effectiveStudyId, newDs);
      setStudyLastDatasetId(effectiveStudyId, dsId);
      touchStudy(effectiveStudyId);
      if (effectiveModelId) {
        setModelDatasetId(effectiveModelId, dsId);
      }
      if (activeStudy?.path) {
        try {
          const headers = newDs.variables.map(v => v.name);
          await api.saveProjectDataJson(activeStudy.path, newDs.filename, headers, newDs.rows, undefined, undefined, dsId);
          // Also save model spec with dataset_id
          const spec = exportModelSpec();
          spec.dataset_id = dsId;
          const layout = getModelCanvasState();
          await api.saveProjectModel(activeStudy.path, spec, layout, effectiveModelId || undefined);
        } catch (err) {
          console.warn('Failed to save dataset to project in ModelEditor:', err);
        }
      }
    }
    const cols = newDs.variables.map(v => v.name);
    setCanvasDatasetColumns(cols);
    if (autoSaveTimerRef.current) clearTimeout(autoSaveTimerRef.current);
    autoSaveTimerRef.current = setTimeout(performAutoSave, 300);
  };

  const visibleVariables = (activeDataset?.variables ?? []).filter(variable =>
    variable?.selected && (!variableFilter || String(variable.name ?? '').toLocaleLowerCase().includes(variableFilter.toLocaleLowerCase()))
  );
  const categories = Array.from(new Set(visibleVariables.map(variable => String(variable.category ?? 'General'))));

  const toggleCategory = (category: string) => {
    setCollapsedCategories(current => {
      const next = new Set(current);
      if (next.has(category)) next.delete(category);
      else next.add(category);
      return next;
    });
  };

  const handleVariableClick = (event: React.MouseEvent, variableName: string) => {
    let next: Set<string>;
    if (event.shiftKey && lastSelectedVar) {
      const allNames = visibleVariables.map(v => String(v.name));
      const idx1 = allNames.indexOf(lastSelectedVar);
      const idx2 = allNames.indexOf(variableName);
      if (idx1 !== -1 && idx2 !== -1) {
        const start = Math.min(idx1, idx2);
        const end = Math.max(idx1, idx2);
        const range = allNames.slice(start, end + 1);
        next = new Set(range);
        setSelectedVarNames(next);
        (window as any).selectCanvasNodesByVarNames?.(Array.from(next));
        return;
      }
    }
    if (event.metaKey || event.ctrlKey) {
      next = new Set(selectedVarNames);
      if (next.has(variableName)) next.delete(variableName);
      else next.add(variableName);
      setLastSelectedVar(variableName);
    } else {
      next = new Set([variableName]);
      setLastSelectedVar(variableName);
    }
    setSelectedVarNames(next);
    (window as any).selectCanvasNodesByVarNames?.(Array.from(next));
  };

  const handleVariableDragStart = (event: React.DragEvent<HTMLDivElement>, variableName: string) => {
    let itemsToDrag: string[] = [variableName];
    if (selectedVarNames.has(variableName) && selectedVarNames.size > 1) {
      itemsToDrag = Array.from(selectedVarNames);
    } else {
      setSelectedVarNames(new Set([variableName]));
      setLastSelectedVar(variableName);
    }

    const payload = JSON.stringify({ type: 'variable-list', vars: itemsToDrag });
    try {
      event.dataTransfer.setData('text/plain', payload);
      event.dataTransfer.setData('application/json', payload);
      event.dataTransfer.effectAllowed = 'copy';
    } catch (e) {}
    (window as any).__draggedPayload = payload;
  };

  const handleCategoryDragStart = (event: React.DragEvent<HTMLDivElement>, category: string, catVars: string[]) => {
    const payload = JSON.stringify({
      type: 'variable-group',
      name: category,
      vars: catVars
    });
    try {
      event.dataTransfer.setData('text/plain', payload);
      event.dataTransfer.setData('application/json', payload);
      event.dataTransfer.effectAllowed = 'copy';
    } catch (e) {}
    (window as any).__draggedPayload = payload;
  };

  const handleCanvasDrop = (event: React.DragEvent<any>) => {
    event.preventDefault();
    event.stopPropagation();
    let payload = '';
    try {
      payload = event.dataTransfer?.getData('application/json') || event.dataTransfer?.getData('text/plain') || '';
    } catch (e) {}
    if (!payload) {
      payload = (window as any).__draggedPayload || '';
    }
    (window as any).__draggedPayload = null;
    if (payload) {
      (window as any).dropModelVariable?.(payload, event.clientX, event.clientY);
    }
  };

  const performAutoSave = async () => {
    if (isCanvasLoadingRef.current || !activeStudy?.path) return;
    try {
      setAutoSaveStatus('saving');
      const spec = exportModelSpec();
      const currentDs = activeDatasetRef.current || activeDataset;
      if (currentDs?.id) {
        spec.dataset_id = currentDs.id;
      }
      const layout = getModelCanvasState();
      const res = await api.saveProjectModel(activeStudy.path, spec, layout, effectiveModelId || undefined);
      if (res.error) {
        console.warn('Auto-save failed:', res.error);
        setAutoSaveError(res.error);
        setAutoSaveStatus('error');
      } else {
        setAutoSaveError(null);
        setAutoSaveStatus('saved');
        if (hasCalculatedOnceRef.current && !plsResultsRef.current?.is_mga && !plsResultsRef.current?.is_bootstrap) {
          performSilentRecalculate();
        }
      }
    } catch (err: any) {
      console.warn('Auto-save error:', err);
      setAutoSaveError(err?.message || 'Unknown save error');
      setAutoSaveStatus('error');
    }
  };

  const performSilentRecalculate = async () => {
    if (isStandaloneFamily) return;
    if (!hasCalculatedOnceRef.current || isAutoCalculatingRef.current || !activeStudy?.path) return;
    if (plsResultsRef.current?.is_mga || plsResultsRef.current?.is_bootstrap || plsResultsRef.current?.bootstrap) return;
    if (hasInvalidLatentVariables()) {
      setIsModelOutdated(true);
      return;
    }
    try {
      isAutoCalculatingRef.current = true;
      const requestedModel = analysisModelKey;
      const requestId = resultSelectionRequestRef.current;
      const spec = exportModelSpec();
      const currentDs = activeDatasetRef.current || activeDataset;
      if (currentDs?.id) {
        spec.dataset_id = currentDs.id;
      }
      const layout = getModelCanvasState();
      const datasetHeaders = currentDs?.variables?.map(v => v.name);

      // Validate quietly - if model is currently invalid/incomplete while editing, skip gracefully
      const valRes = await api.validateModel(spec, activeStudy.path, datasetHeaders);
      if (!valRes.is_valid) {
        setIsModelOutdated(true);
        return;
      }

      const runRes = await api.runPlsModel(activeStudy.path, spec, {
        columns: datasetHeaders,
        rows: currentDs?.rows,
        dataset_name: currentDs?.filename,
        model_id: effectiveModelId || undefined,
        diagram_layout: layout,
        consistent: !!plsResultsRef.current?.is_consistent,
        settings: plsResultsRef.current?.settings,
      });

      if (runRes && runRes.results) {
        if (analysisModelKeyRef.current !== requestedModel || resultSelectionRequestRef.current !== requestId) return;
        setPlsResults(runRes.results);
        plsResultsRef.current = runRes.results;
        setCanvasResults(runRes.results);
        const calculatedSnapshot = { spec, layout };
        setLastCalculatedModel(calculatedSnapshot);
        lastCalculatedModelRef.current = calculatedSnapshot;
        setIsModelOutdated(false);
        void refreshSavedCalculations();
      }
    } catch (err) {
      console.debug('Silent recalculate skipped:', err);
    } finally {
      isAutoCalculatingRef.current = false;
    }
  };

  const triggerDebouncedAutoSave = () => {
    if (autoSaveTimerRef.current) {
      clearTimeout(autoSaveTimerRef.current);
    }
    setAutoSaveStatus('saving');
    autoSaveTimerRef.current = setTimeout(() => {
      performAutoSave();
    }, 600);
  };

  const switchView = (view: 'model' | 'results') => {
    setCurrentView(view);
    const viewSlider = document.getElementById('main-view-slider');
    const viewModel = document.getElementById('view-model');
    const viewResults = document.getElementById('view-results');
    const sliderBtns = viewSlider?.querySelectorAll('.view-slider__btn');
    const sliderBg = viewSlider?.querySelector('.view-slider__bg');
    if (viewModel && viewResults) {
      if (view === 'model') {
        (viewModel as HTMLElement).style.display = 'flex';
        (viewResults as HTMLElement).style.display = 'none';
        const res = plsResultsRef.current || plsResults;
        if (res) {
          if (res.is_mga) {
            setCanvasResults(getMgaCanvasResultForMode(res, mgaCanvasMode));
          } else {
            setCanvasResults(res);
          }
        }
        if (sliderBg && sliderBtns && sliderBtns.length >= 2) {
          (sliderBg as HTMLElement).style.transform = 'translateX(0)';
          sliderBtns[0]?.classList.add('active');
          sliderBtns[1]?.classList.remove('active');
        }
      } else {
        (viewModel as HTMLElement).style.display = 'none';
        (viewResults as HTMLElement).style.display = 'flex';
        if (sliderBg && sliderBtns && sliderBtns.length >= 2) {
          (sliderBg as HTMLElement).style.transform = 'translateX(100%)';
          sliderBtns[1]?.classList.add('active');
          sliderBtns[0]?.classList.remove('active');
        }
      }
    }
  };

  const handleSaveModel = async () => {
    if (!activeStudy?.path) {
      alert('Please open or select an active project study first.');
      return;
    }
    try {
      setIsSaving(true);
      await performAutoSave();
      setSaveToast('Model saved successfully');
      setTimeout(() => setSaveToast(null), 2500);
    } catch (err: any) {
      alert('Error saving model: ' + err?.message);
    } finally {
      setIsSaving(false);
    }
  };

  const handleCalculate = async (consistent = false, settings?: ModelCalculationSettings) => {
    if (!activeStudy?.path) {
      alert('Please open or select an active project study first.');
      return;
    }
    if (hasInvalidLatentVariables()) {
      alert('Cannot calculate model: all latent variables must be connected and have indicators assigned.');
      return;
    }
    try {
      setIsCalculating(true);
      const spec = exportModelSpec();
      if (activeDataset?.id) {
        spec.dataset_id = activeDataset.id;
      }
      const layout = getModelCanvasState();

      // Ensure dataset is saved to project file if activeDataset is present
      const datasetHeaders = activeDataset?.variables?.map(v => v.name);
      if (activeDataset && Array.isArray(activeDataset.rows) && activeDataset.rows.length > 0) {
        try {
          await api.saveProjectDataJson(
            activeStudy.path,
            activeDataset.filename || 'dataset',
            datasetHeaders || [],
            activeDataset.rows,
            undefined,
            undefined,
            activeDataset.id,
            activeDataset.dataGroups
          );
        } catch (err) {
          console.warn('Failed auto-saving active dataset before calculate:', err);
        }
      }

      // 1. Validate model spec with backend
      const valRes = await api.validateModel(spec, activeStudy.path, datasetHeaders);
      if (!valRes.is_valid) {
        setValidationModal(valRes);
        return;
      }

      // 2. Auto-save model
      await api.saveProjectModel(activeStudy.path, spec, layout, effectiveModelId || undefined);

      // 3. Execute PLS-SEM algorithm
      let calculateRows = activeDataset?.rows;
      if (settings?.selected_data_group_id && datasetHeaders && calculateRows) {
        const group = activeDataset?.dataGroups?.find(g => g.id === settings.selected_data_group_id);
        if (group) {
          const { rows: filtered } = getGroupRows(datasetHeaders, calculateRows, group);
          if (filtered.length === 0) {
            alert('The selected data group has no observations.');
            setIsCalculating(false);
            return;
          }
          calculateRows = filtered;
        }
      }

      const runRes = await api.runPlsModel(activeStudy.path, spec, {
        columns: datasetHeaders,
        rows: calculateRows,
        dataset_name: activeDataset?.filename,
        model_id: effectiveModelId || undefined,
        diagram_layout: layout,
        consistent,
        settings: settings || plsResultsRef.current?.settings,
      });
      if (runRes.error) {
        alert('PLS-SEM calculation failed: ' + runRes.error);
        return;
      }

      if (runRes.results) {
        setPlsResults(runRes.results);
        plsResultsRef.current = runRes.results;
        setCanvasResults(runRes.results);
        const calculatedSnapshot = { spec, layout };
        setLastCalculatedModel(calculatedSnapshot);
        lastCalculatedModelRef.current = calculatedSnapshot;
        setIsModelOutdated(false);
        setHasCalculatedOnce(true);
        hasCalculatedOnceRef.current = true;
        if (effectiveModelId) setModelResultCache(effectiveModelId, runRes.results);
        setActiveCalculation(consistent ? '_saved_consistent_pls' : 'pls');
        void refreshSavedCalculations();
        setActiveResultTab('path_coefficients');
      }

      setValidationSuccessToast(`PLS-SEM Calculation Complete! Converged in ${runRes.results?.iterations || 0} iterations`);
      setTimeout(() => setValidationSuccessToast(null), 3500);

      switchView('results');
    } catch (err: any) {
      alert('Error calculating model: ' + err?.message);
    } finally {
      setIsCalculating(false);
    }
  };

  useEffect(() => {
    if (!effectiveModelId) return;
    const cached = modelResultsCache[effectiveModelId];
    if (cached) {
      setPlsResults(cached);
      plsResultsRef.current = cached;
      setHasCalculatedOnce(true);
      hasCalculatedOnceRef.current = true;
      const toApply = cached.is_mga
        ? getMgaCanvasResultForMode(cached, mgaCanvasMode)
        : cached;
      setCanvasResults(toApply);
      setIsModelOutdated(false);
      const viewSlider = document.getElementById('main-view-slider');
      if (viewSlider) {
        (viewSlider as HTMLElement).style.display = 'flex';
      }
    }
  }, [effectiveModelId]);

  useEffect(() => {
    let cancelled = false;
    if (isStandaloneFamily) {
      setPlsResults(null);
      plsResultsRef.current = null;
      setHasCalculatedOnce(false);
      hasCalculatedOnceRef.current = false;
      return;
    }
    const requestId = ++resultSelectionRequestRef.current;
    if (activeStudy?.path) {
      loadCalculation(activeStudy.path, effectiveModelId || undefined, ['cta', 'ipma', 'predict', 'pca', 'cbsem', 'cbsem_bootstrap', 'cbsem_mga', 'cbsem_invariance', 'cbsem_mga_comparison', 'cbsem_comparison', 'cbsem_pca', 'ordinal_pls', 'ordinal_bootstrap', 'experimental_fimix', 'experimental_pos'].includes(currentTab?.resultCalculation || '') ? 'pls' : (currentTab?.resultCalculation || 'pls')).then((res) => {
        if (cancelled || requestId !== resultSelectionRequestRef.current) return;
        if (res && res.results) {
          const finalResults = res.results;
          setPlsResults(finalResults);
          plsResultsRef.current = finalResults;
          if (effectiveModelId) {
            setModelResultCache(effectiveModelId, finalResults);
          }
          setHasCalculatedOnce(true);
          hasCalculatedOnceRef.current = true;
          const calculatedSpec = res.spec || exportModelSpec();
          const calculatedLayout = res.diagram_layout || getModelCanvasState();
          const calculatedSnapshot = { spec: calculatedSpec, layout: calculatedLayout };
          setLastCalculatedModel(calculatedSnapshot);
          lastCalculatedModelRef.current = calculatedSnapshot;

          const toApply = finalResults.is_mga
            ? getMgaCanvasResultForMode(finalResults, mgaCanvasMode)
            : finalResults;

          // Loading stored results must not mark the model stale. Actual edits are
          // evaluated by the canvas-change listener after restoration completes.
          setCanvasResults(toApply);
          setIsModelOutdated(false);

          const viewSlider = document.getElementById('main-view-slider');
          if (viewSlider) {
            (viewSlider as HTMLElement).style.display = 'flex';
          }
        } else {
          // If in-memory cache has results for this model, don't wipe them
          if (effectiveModelId && modelResultsCache[effectiveModelId]) return;
          setHasCalculatedOnce(false);
          hasCalculatedOnceRef.current = false;
          setPlsResults(null);
          plsResultsRef.current = null;
          setCanvasResults(null);
          setLastCalculatedModel(null);
          lastCalculatedModelRef.current = null;
          setIsModelOutdated(false);
        }
      }).catch(() => {
        if (cancelled || requestId !== resultSelectionRequestRef.current) return;
        setHasCalculatedOnce(false);
        hasCalculatedOnceRef.current = false;
        setPlsResults(null);
        plsResultsRef.current = null;
        setCanvasResults(null);
        setLastCalculatedModel(null);
        lastCalculatedModelRef.current = null;
        setIsModelOutdated(false);
      });
    } else {
      setPlsResults(null);
      plsResultsRef.current = null;
      setCanvasResults(null);
      setLastCalculatedModel(null);
      lastCalculatedModelRef.current = null;
      setIsModelOutdated(false);
    }
    return () => { cancelled = true; };
  }, [activeStudy?.path, effectiveModelId, family]);

  const handleConfirmClearCanvas = () => {
    setHudConfirm(null);
    clearModelCanvas();
    setPlsResults(null);
    setCanvasResults(null);
    setLastCalculatedModel(null);
    lastCalculatedModelRef.current = null;
    setIsModelOutdated(false);
    triggerDebouncedAutoSave();
    setSaveToast('Canvas and results cleared');
    setTimeout(() => setSaveToast(null), 2500);
  };

  const snapshotWorkspaceId = activeStudy?.workspaceId ?? activeWorkspace?.id;
  const snapshotStudies = studies.filter(study => study.workspaceId === snapshotWorkspaceId && study.path);
  const snapshotTargetStudy = snapshotStudies.find(study => study.id === snapshotTargetStudyId);

  const handleOpenSnapshotModal = () => {
    const defaultName = `${activeModel?.name || 'Model'} - Snapshot ${new Date().toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: 'numeric' })}`;
    setSnapshotName(defaultName);
    setSnapshotTargetStudyId(snapshotStudies.find(study => study.id === effectiveStudyId)?.id ?? snapshotStudies[0]?.id ?? '');
    setIsSnapshotModalOpen(true);
  };

  const handleSaveSnapshot = async () => {
    const targetStudy = snapshotTargetStudy;
    const analysisId = activeResultTab.startsWith('analysis_') ? activeCalculation : null;
    if (!targetStudy?.path || (!plsResults && !analysisId)) return;
    try {
      setIsSavingSnapshot(true);
      const savedAnalysis = analysisId && activeStudy?.path
        ? await api.loadProjectResults(activeStudy.path, 'pls', effectiveModelId || undefined, analysisId)
        : null;
      if (analysisId && !savedAnalysis?.results) throw new Error(savedAnalysis?.error || 'The selected analysis has not been saved yet.');
      if (analysisId && !savedAnalysis?.diagram_layout && savedAnalysis?.spec && !isModelTopologyEqual(savedAnalysis.spec, exportModelSpec())) {
        throw new Error('This analysis has no saved diagram and the model has changed. Recalculate it before saving a snapshot.');
      }
      const spec = analysisId ? (savedAnalysis?.spec || exportModelSpec()) : (lastCalculatedModel?.spec || exportModelSpec());
      const layout = analysisId ? (savedAnalysis?.diagram_layout || getModelCanvasState()) : (lastCalculatedModel?.layout || getModelCanvasState());
      const snapshotHypotheses = !analysisId && !plsResults?.is_mga && hypothesisPath
        ? await api.loadHypotheses(hypothesisPath, hypothesisModel)
        : null;
      const snapshotResults = analysisId ? { _statsemAnalysisSnapshot: { id: analysisId, data: savedAnalysis?.results } }
        : { ...plsResults, ...(snapshotHypotheses ? { _statsemHypotheses: snapshotHypotheses } : {}) };
      const res = await api.saveSnapshot({
        projectPath: targetStudy.path,
        name: snapshotName.trim() || `Snapshot ${new Date().toLocaleDateString()}`,
        description: '',
        algorithm: analysisId || 'pls',
        results: snapshotResults,
        spec,
        diagramLayout: layout,
        sourceModelId: effectiveModelId || undefined,
      });
      if (res.error) {
        alert('Failed to save snapshot: ' + res.error);
        return;
      }
      const snapshotObj = res.snapshot || (res.id ? res : null);
      if (snapshotObj) {
        addStudySnapshot(targetStudy.path, snapshotObj);
        if (targetStudy.id) {
          addStudySnapshot(targetStudy.id, snapshotObj);
        }
      }
      // Re-fetch snapshots from SQLite to ensure store is completely authoritative
      api.listSnapshots(targetStudy.path).then(snaps => {
        if (Array.isArray(snaps)) {
          setStudySnapshots(targetStudy.path, snaps);
          if (targetStudy.id) setStudySnapshots(targetStudy.id, snaps);
        }
      }).catch(() => {});
      setIsSnapshotModalOpen(false);
      setSaveToast('Snapshot saved successfully');
      setTimeout(() => setSaveToast(null), 3000);
    } catch (err: any) {
      alert('Error saving snapshot: ' + err?.message);
    } finally {
      setIsSavingSnapshot(false);
    }
  };

  const handleCreateDataFile = () => {
    if (!plsResults) {
      alert('Please calculate results first before creating a data file.');
      return;
    }
    try {
      const scores = plsResults.construct_scores || {};
      const constructs = Object.keys(scores);
      if (constructs.length === 0) {
        alert('No construct scores available to create a data file.');
        return;
      }
      const nSamples = plsResults.n_samples || 0;
      const cnamesMap = plsResults.construct_names || {};

      // SmartPLS 4 naming: LV scores - <CONSTRUCT>
      const scoreColNames = constructs.map(c => `LV scores - ${cnamesMap[c] || c}`);

      // Collect original data columns and rows
      const origVars = activeDataset ? activeDataset.variables.map(v => v.name) : [];
      const origRows = activeDataset ? activeDataset.rows : [];

      const combinedHeaders = [...origVars, ...scoreColNames];
      const combinedRows: any[][] = [];

      for (let i = 0; i < nSamples; i++) {
        const rowBase = origRows && origRows[i] ? [...origRows[i]] : [];
        const scoreVals = constructs.map(c => {
          const val = scores[c]?.[i];
          if (val !== undefined && val !== null && !isNaN(Number(val))) {
            return Number(val);
          }
          return '';
        });
        combinedRows.push([...rowBase, ...scoreVals]);
      }

      // Generate CSV string with proper escaping
      const escapeCsv = (v: any) => {
        if (v === null || v === undefined) return '';
        const s = String(v);
        if (s.includes(',') || s.includes('"') || s.includes('\n')) {
          return `"${s.replace(/"/g, '""')}"`;
        }
        return s;
      };
      let csvContent = combinedHeaders.map(escapeCsv).join(',') + '\n';
      for (const row of combinedRows) {
        csvContent += row.map(escapeCsv).join(',') + '\n';
      }

      // Download CSV
      const blob = new Blob([csvContent], { type: 'text/csv' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `${activeModel?.name || 'Model'}_with_LV_scores.csv`;
      a.click();
      URL.revokeObjectURL(url);

      // Save dataset into project and store so it is immediately available
      const newDatasetName = `${activeStudy?.name || 'Dataset'} with LV scores`;
      const newDsId = `ds_lv_${Date.now()}`;
      const newParsed = processData(newDatasetName, combinedHeaders, combinedRows);
      newParsed.id = newDsId;

      if (effectiveStudyId) {
        addStudyDataset(effectiveStudyId, newParsed);
      }

      if (activeStudy?.path) {
        api.saveProjectDataJson(
          activeStudy.path,
          newDatasetName,
          combinedHeaders,
          combinedRows,
          undefined,
          undefined,
          newDsId
        ).catch(err => console.warn('Auto-save LV scores dataset failed:', err));
      }

      setSaveToast('Created data file with LV scores and added to project');
      setTimeout(() => setSaveToast(null), 3000);
    } catch (e: any) {
      alert('Error creating data file: ' + e?.message);
    }
  };

  const handleRedundancyModelsCreated = (createdModels: any[], calculateNow: boolean) => {
    if (!createdModels || createdModels.length === 0) return;

    createdModels.forEach(m => {
      addModel({
        id: m.model_id,
        studyId: effectiveStudyId || '',
        name: m.name,
        type: 'pls',
        datasetId: activeDataset?.id,
        lastModified: 'Just now',
      });
    });

    if (effectiveStudyId) {
      touchStudy(effectiveStudyId);
    }

    const first = createdModels[0];
    if (first) {
      setActiveModel(first.model_id);
      openTab({
        type: 'model',
        title: first.name,
        modelId: first.model_id,
        studyId: effectiveStudyId || '',
        workspaceId: activeWorkspaceId,
      });

      if (calculateNow && first.results) {
        setPlsResults(first.results);
        setCanvasResults(first.results);
        setCurrentView('results');
      }
    }

    setSaveToast(
      createdModels.length === 1
        ? `Created model "${first?.name}"`
        : `Created ${createdModels.length} redundancy analysis models`
    );
    setTimeout(() => setSaveToast(null), 3000);
  };

  const decimalDigits = normalizeDecimalDigits(settings.decimalDigits);
  const decimalSystem = settings.decimalSystem;

  const fmt = (val: any, decimals: number = decimalDigits): string =>
    formatNumber(val, decimals, decimalSystem);

  const fmtP = (val: any, decimals: number = decimalDigits): string =>
    formatPValue(val, decimals, decimalSystem);

  const { constructNameMap, indicatorNameMap, legacyConstructNames } = useMemo(() => {
    const cMap: Record<string, string> = {};
    const iMap: Record<string, string> = {};
    const aliases: Record<string, string> = {};

    const cleanStem = (name: string) => {
      if (!name) return '';
      return name.replace(/[_\-\s.]*\d+$/i, '').trim() || name;
    };

    const deriveName = (indicatorNames: string[]) => {
      if (!indicatorNames || indicatorNames.length === 0) return '';
      const stems = indicatorNames.map(cleanStem).filter(Boolean);
      if (stems.length === 0) return '';
      const first = stems[0].toUpperCase();
      if (stems.every(s => s.toUpperCase() === first)) return first;
      let prefix = stems[0];
      for (let i = 1; i < stems.length; i++) {
        while (!stems[i].toUpperCase().startsWith(prefix.toUpperCase()) && prefix.length > 0) {
          prefix = prefix.slice(0, -1);
        }
      }
      prefix = prefix.replace(/[_\-\s.]+$/, '').trim();
      return prefix.length >= 2 ? prefix.toUpperCase() : first;
    };

    // 1. From canvas state
    try {
      const canvasState = getModelCanvasState();
      if (canvasState && Array.isArray(canvasState.nodes)) {
        const latentNodes = canvasState.nodes.filter((n: any) => n.isLatent !== false && !n.isText);
        const indNodes = canvasState.nodes.filter((n: any) => n.isLatent === false && !n.isText);

        indNodes.forEach((ind: any) => {
          iMap[ind.id] = ind.label;
        });

        latentNodes.forEach((ln: any) => {
          const childInds = indNodes.filter((i: any) => i.parentId === ln.id).map((i: any) => i.label);
          let name = ln.label;
          if (!name || name.startsWith('node_') || name.toUpperCase().startsWith('LATENT') || name.toUpperCase().startsWith('LV_')) {
            const derived = deriveName(childInds);
            if (derived) name = derived;
          }
          cMap[ln.id] = name || ln.id;
        });
      }
    } catch (e) {}

    // 2. From plsResults if backend returned them
    if (plsResults?.construct_names) {
      Object.entries(plsResults.construct_names).forEach(([cid, cname]) => {
        if (!cMap[cid] || cMap[cid].startsWith('node_')) {
          cMap[cid] = String(cname);
        }
      });
    }
    if (plsResults?.indicator_names) {
      Object.entries(plsResults.indicator_names).forEach(([iid, iname]) => {
        if (!iMap[iid]) {
          iMap[iid] = String(iname);
        }
      });
    }

    if (Array.isArray(plsResults?.latent_variables)) {
      plsResults.latent_variables.forEach((latent: any) => {
        const oldName = String(latent?.name || '');
        const currentName = cMap[String(latent?.id || '')];
        if (oldName && currentName && oldName !== currentName) aliases[oldName] = currentName;
      });
    }

    return { constructNameMap: cMap, indicatorNameMap: iMap, legacyConstructNames: aliases };
  }, [plsResults]);

  const getConstructName = (cid: string): string => {
    if (!cid) return '';
    if (constructNameMap[cid]) return constructNameMap[cid];
    if (cid.includes(' x ')) {
      return cid.split(' x ').map(part => legacyConstructNames[part] || constructNameMap[part] || part).join(' x ');
    }
    return legacyConstructNames[cid] || cid;
  };
  const generatedIndicatorNames = useMemo(() => makeResultIndicatorNames(plsResults, getConstructName), [plsResults, constructNameMap, legacyConstructNames]);
  const getIndicatorName = (iid: string): string => generatedIndicatorNames[iid] || indicatorNameMap[iid] || iid;

  const isInteractionConstruct = (cid: string): boolean => {
    if (!cid) return false;
    if (cid.includes(' x ')) return true;
    if (Array.isArray(plsResults?.latent_variables)) {
      const lv = plsResults.latent_variables.find((v: any) => v.id === cid || v.name === cid);
      if (lv?.is_interaction) return true;
    }
    return false;
  };

  const isCopulaConstruct = (cid: string): boolean => {
    if (!cid) return false;
    if (cid.startsWith('GC (') || cid.startsWith('gc_')) return true;
    if (Array.isArray(plsResults?.latent_variables)) {
      const lv = plsResults.latent_variables.find((v: any) => v.id === cid || v.name === cid);
      if (lv?.is_copula) return true;
    }
    return false;
  };

  const isQuadraticConstruct = (cid: string) => {
    if (!plsResults) return false;
    if (cid.includes(' x ') && cid.split(' x ')[0].trim() === cid.split(' x ')[1].trim()) return true;
    if (Array.isArray(plsResults.latent_variables)) {
      const lv = plsResults.latent_variables.find((v: any) => v.id === cid || v.name === cid);
      if (lv?.is_quadratic) return true;
    }
    return false;
  };

  const renderConstructLabel = (cid: string, customName?: string) => {
    const isQuad = isQuadraticConstruct(cid);
    const isInt = !isQuad && isInteractionConstruct(cid);
    const isCop = isCopulaConstruct(cid);
    const label = customName || getConstructName(cid);
    return (
      <div className="construct-label" style={{ display: 'inline-flex', alignItems: 'center', gap: '6px' }}>
        <div className="construct-dot" style={{ background: isQuad ? '#10b981' : (isInt ? '#ec4899' : (isCop ? '#8b5cf6' : (constructPalette[cid] || '#6366f1'))) }} />
        <span className="construct-name">{label}</span>
        {isQuad && (
          <span
            className="quadratic-badge"
            style={{
              fontSize: '10px',
              fontWeight: 600,
              padding: '1px 5px',
              borderRadius: '4px',
              background: 'rgba(16, 185, 129, 0.15)',
              color: '#059669',
              border: '1px solid rgba(16, 185, 129, 0.3)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              lineHeight: 1.3,
            }}
          >
            x²
          </span>
        )}
        {isInt && (
          <span
            className="interaction-badge"
            style={{
              fontSize: '10px',
              fontWeight: 600,
              padding: '1px 5px',
              borderRadius: '4px',
              background: 'rgba(236, 72, 153, 0.12)',
              color: '#db2777',
              border: '1px solid rgba(236, 72, 153, 0.25)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              lineHeight: 1.3,
            }}
          >
            interaction
          </span>
        )}
        {isCop && (
          <span
            className="copula-badge"
            style={{
              fontSize: '10px',
              fontWeight: 600,
              padding: '1px 5px',
              borderRadius: '4px',
              background: 'rgba(139, 92, 246, 0.15)',
              color: '#7c3aed',
              border: '1px solid rgba(139, 92, 246, 0.3)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              lineHeight: 1.3,
            }}
          >
            copula
          </span>
        )}
      </div>
    );
  };

  const resultConstructs: string[] = useMemo(() => {
    if (!plsResults) return [];
    const set = new Set<string>();

    if (Array.isArray(plsResults.latent_variables)) {
      plsResults.latent_variables.forEach((lv: any) => {
        if (lv?.id) set.add(String(lv.id));
      });
    }

    if (plsResults.structural?.path_coefficients) {
      Object.entries(plsResults.structural.path_coefficients).forEach(([tgt, sources]: [string, any]) => {
        set.add(tgt);
        if (sources && typeof sources === 'object') {
          Object.keys(sources).forEach(s => set.add(s));
        }
      });
    }

    Object.keys(plsResults.measurement?.outer_loadings || {}).forEach(c => set.add(c));
    Object.keys(plsResults.measurement?.outer_weights || {}).forEach(c => set.add(c));
    Object.keys(plsResults.construct_scores || {}).forEach(c => set.add(c));
    Object.keys(plsResults.structural?.r_squared || {}).forEach(c => set.add(c));
    Object.keys(plsResults.reliability_and_validity?.ave || {}).forEach(c => set.add(c));

    const ordered: string[] = [];
    if (Array.isArray(plsResults.latent_variables)) {
      plsResults.latent_variables.forEach((lv: any) => {
        const id = lv?.id ? String(lv.id) : '';
        if (id && set.has(id)) {
          ordered.push(id);
          set.delete(id);
        }
      });
    }
    Array.from(set).sort().forEach(c => ordered.push(c));
    return ordered;
  }, [plsResults]);

  const targetConstructs: string[] = useMemo(() => {
    return resultConstructs.filter(c => !isInteractionConstruct(c) && !isCopulaConstruct(c));
  }, [resultConstructs]);

  const measurementConstructs: string[] = useMemo(() => {
    return resultConstructs.filter(c => !isInteractionConstruct(c) && !isCopulaConstruct(c));
  }, [resultConstructs]);

  const constructPalette: Record<string, string> = useMemo(() => {
    const colors = ['#6366f1', '#0ea5e9', '#f59e0b', '#10b981', '#a855f7', '#f43f5e', '#14b8a6', '#ec4899', '#8b5cf6'];
    const map: Record<string, string> = {};
    resultConstructs.forEach((c, idx) => {
      map[c] = colors[idx % colors.length];
    });
    return map;
  }, [resultConstructs]);

  const allIndicators = useMemo(() => {
    if (!plsResults) return [];
    const set = new Set<string>();
    Object.values(plsResults.measurement?.outer_loadings || {}).forEach((m: any) => {
      Object.keys(m || {}).forEach(k => set.add(k));
    });
    Object.values(plsResults.measurement?.outer_weights || {}).forEach((m: any) => {
      Object.keys(m || {}).forEach(k => set.add(k));
    });
    return Array.from(set).sort();
  }, [plsResults]);

  const bootstrapPages = useMemo(() => bootstrapResultPages(plsResults), [plsResults]);
  const modelDataPages = useMemo(() => modelDataResultPages(plsResults), [plsResults]);

  const reportTabDetails = useMemo(() => {
    if (activeResultTab.startsWith('analysis_')) {
      const title = activeResultTab === 'analysis_run_details' ? 'Run details' : standaloneAnalysisSections(activeCalculation, analysisResultsMap[activeCalculation])[standaloneAnalysisSectionIndex(activeResultTab)] || standaloneAnalysisTitles[activeCalculation] || 'Analysis';
      return { title, badge: '' };
    }
    if (activeResultTab.startsWith('moderation::')) {
      return { title: moderationSections(plsResults?.moderation, plsResults).find(item => item.id === activeResultTab)?.label || 'Moderation effects', badge: 'Moderation' };
    }
    const supplemental = [...bootstrapPages, ...modelDataPages].find(([id]) => id === activeResultTab);
    if (supplemental && !plsResults?.is_mga) return { title: supplemental[1], badge: '' };
    if (plsResults?.is_mga) {
      const [baseTab, subKey] = activeResultTab.includes('__')
        ? activeResultTab.split('__')
        : [activeResultTab, plsResults.mga_type === 'permutation' ? 'permutation_test' : 'bootstrap_mga'];
      const subLabel =
        subKey === 'parametric' ? 'Parametric test'
        : subKey === 'welch' ? 'Welch-Satterthwaite test'
        : subKey === 'confidence_intervals' ? 'Confidence intervals'
        : subKey === 'bootstrapping_results' ? 'Bootstrapping results'
        : subKey === 'permutation_test' ? 'Permutation test'
        : 'Bootstrap MGA';
      const badge = subLabel;
      switch (baseTab) {
        case 'path_coefficients':
          return { title: 'Path coefficients', badge };
        case 'total_effects':
          return { title: 'Total effects', badge };
        case 'total_indirect_effects':
          return { title: 'Total indirect effects', badge };
        case 'specific_indirect_effects':
          return { title: 'Specific indirect effects', badge };
        case 'outer_loadings':
          return { title: 'Outer loadings', badge };
        case 'outer_weights':
          return { title: 'Outer weights', badge };
        case 'micom':
          return { title: 'MICOM (Invariance)', badge: 'Permutation' };
        case 'run_details':
          return { title: 'Run details', badge: 'MGA' };
      }
    }
    const tab = activeResultTab.split('__')[0];
    switch (tab) {
      case 'path_coefficients':
        return {
          title: 'Path coefficients',
          badge: 'β (beta)',
        };
      case 'specific_indirect_effects':
        return { title: 'Specific indirect effects', badge: 'Indirect' };
      case 'moderation':
        return { title: 'Moderation effects', badge: '' };
      case 'run_details':
        return { title: 'Run details', badge: 'Run information' };
      case 'total_indirect_effects':
        return {
          title: 'Total indirect effects',
          badge: 'Indirect',
        };
      case 'total_effects':
        return {
          title: 'Total effects',
          badge: 'Direct + Indirect',
        };
      case 'outer_loadings':
        return {
          title: 'Outer loadings',
          badge: 'λ (lambda)',
        };
      case 'outer_weights':
        return {
          title: 'Outer weights',
          badge: 'w',
        };
      case 'r_squared':
        return {
          title: 'R-square (R²)',
          badge: 'R² & Adj R²',
        };
      case 'f_squared':
        return {
          title: 'f-square (f²)',
          badge: 'f²',
        };
      case 'reliability':
      case 'construct_reliability':
        return {
          title: 'Construct reliability & validity',
          badge: 'α, CR, ρA, AVE',
        };
      case 'discriminant':
        return {
          title: 'Discriminant validity',
          badge: 'HTMT & Fornell-Larcker',
        };
      case 'collinearity':
      case 'collinearity_inner':
      case 'collinearity_outer':
        return {
          title: activeResultTab === 'collinearity_outer' ? 'Outer model collinearity' : 'Inner model collinearity',
          badge: 'VIF',
        };
      case 'construct_scores':
        return {
          title: 'Construct scores',
          badge: 'Y (standardized)',
        };
      case 'model_fit':
        return { title: 'Model fit', badge: '' };
      case 'bootstrap_significance':
      case 'bootstrap_paths':
        return {
          title: 'Structural paths',
          badge: 'Bootstrap inference',
        };
      case 'bootstrap_loadings':
        return { title: 'Indicator loadings', badge: 'Bootstrap inference' };
      case 'hypotheses':
        return { title: 'Hypotheses', badge: 'Structural relationships' };
      case 'discriminant_htmt':
        return { title: 'HTMT', badge: 'Discriminant validity' };
      case 'discriminant_fornell':
        return { title: 'Fornell-Larcker', badge: 'Discriminant validity' };
      case 'convergent_validity_redundancy':
        return {
          title: 'Convergent validity (redundancy)',
          badge: 'Redundancy',
        };
      default:
        return {
          title: 'PLS-SEM Results',
          badge: 'PLS',
        };
    }
  }, [activeResultTab, bootstrapPages, modelDataPages, plsResults, activeCalculation, analysisResultsMap]);


  useEffect(() => {
    if (plsResults && !activeResultTab.startsWith('analysis_')) {
      if (!plsResults.is_mga && activeResultTab.includes('__')) {
        setActiveResultTab(activeResultTab.split('__')[0]);
      } else if (plsResults.is_mga && !activeResultTab.includes('__') && activeResultTab !== 'run_details' && activeResultTab !== 'micom') {
        const sub = plsResults.mga_type === 'permutation' ? 'permutation_test' : 'bootstrap_mga';
        setActiveResultTab(`${activeResultTab}__${sub}`);
      }
    }
  }, [plsResults]);

  const handleCopyCurrentTable = async () => {
    const tableContainer = exportTableArea.current;
    const res = await copyAllTablesFromContainer(tableContainer, reportTabDetails.title);
    if (res.success) {
      setCopiedPageTable(true);
      setTimeout(() => setCopiedPageTable(false), 2200);
      setValidationSuccessToast(
        res.tableCount > 1
          ? `Copied all ${res.tableCount} tables on this page to clipboard (${res.rowCount} rows)`
          : `Table copied to clipboard (${res.rowCount} rows)`
      );
      setTimeout(() => setValidationSuccessToast(null), 2500);
    } else {
      setValidationSuccessToast('No table found on this page to copy.');
      setTimeout(() => setValidationSuccessToast(null), 2500);
    }
  };

  const handleExportModel = () => {
    try {
      const spec = exportModelSpec();
      const jsonStr = JSON.stringify(spec, null, 2);
      const blob = new Blob([jsonStr], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `${activeStudy?.name || 'model'}_spec.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err: any) {
      alert('Error exporting model: ' + err?.message);
    }
  };

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const isInput = e.target instanceof HTMLElement && (
        e.target.tagName === 'INPUT' ||
        e.target.tagName === 'TEXTAREA' ||
        e.target.isContentEditable ||
        (e.target as any).dataset?.editable
      );

      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's' && !isInput) {
        e.preventDefault();
        handleSaveModel();
      }
    };
    window.addEventListener('keydown', handleKeyDown);
    return () => window.removeEventListener('keydown', handleKeyDown);
  }, [activeStudy?.path]);

  useEffect(() => {
    isCanvasLoadingRef.current = true;
    suppressStaleCheckRef.current = true;
    loadModelCanvasState({ nodes: [], edges: [] });

    // Add a tiny delay to ensure DOM is ready
    const timer = setTimeout(async () => {
      initModelCanvas({ cbsem: isCbsem, family });

      if (activeStudy?.path) {
        try {
          const modelRes = await api.loadProjectModel(activeStudy.path, effectiveModelId || undefined);
          if (modelRes && modelRes.diagram_layout && modelRes.diagram_layout.nodes) {
            loadModelCanvasState(modelRes.diagram_layout);
            fitToScreen();
          } else {
            loadModelCanvasState({ nodes: [], edges: [] });
          }
          if (modelRes && modelRes.spec && modelRes.spec.dataset_id && effectiveModelId) {
            const boundDsId = modelRes.spec.dataset_id;
            setModelDatasetId(effectiveModelId, boundDsId);
            if (effectiveStudyId) {
              setStudyLastDatasetId(effectiveStudyId, boundDsId);
            }
            const currentList = getStudyDatasets(useStore.getState().datasetsByStudy, effectiveStudyId || '');
            let matching = currentList.find(d => d.id === boundDsId);
            if (!matching && activeStudy?.path && effectiveStudyId) {
              try {
                const dataRes = await api.loadProjectData(activeStudy.path, boundDsId);
                if (dataRes && Array.isArray(dataRes.columns) && Array.isArray(dataRes.rows)) {
                  matching = processData(dataRes.dataset_name || 'Dataset', dataRes.columns, dataRes.rows);
                  matching.id = boundDsId;
                  matching.dataGroups = dataRes.dataGroups || dataRes.data_groups || [];
                  addStudyDataset(effectiveStudyId, matching);
                }
              } catch (e) {
                console.warn('Could not load bound dataset directly:', e);
              }
            }
            if (matching) {
              setActiveDataset(matching);
              activeDatasetRef.current = matching;
              setCanvasDatasetColumns(matching.variables.map(v => v.name));
            }
          }
        } catch (err) {
          console.warn('Could not load saved model layout:', err);
        } finally {
          isCanvasLoadingRef.current = false;
          // Restoring a tab is never itself a model edit. Calculation specs may
          // be internally expanded, so comparing them here gives false stale warnings.
          setIsModelOutdated(false);
          if (plsResultsRef.current || plsResults) {
            setCanvasResults(plsResultsRef.current || plsResults);
          }
          // Canvas setup itself emits change events. Let those settle before
          // treating later user-originated edits as stale-result changes.
          requestAnimationFrame(() => {
            canvasTopologyRef.current = exportModelSpec();
            suppressStaleCheckRef.current = false;
          });
        }
      } else {
        isCanvasLoadingRef.current = false;
        requestAnimationFrame(() => {
          canvasTopologyRef.current = exportModelSpec();
          suppressStaleCheckRef.current = false;
        });
      }

      const viewSlider = document.getElementById('main-view-slider');
      const sliderBtns = viewSlider?.querySelectorAll('.view-slider__btn');
      if (sliderBtns) {
        sliderBtns.forEach(btn => {
          btn.addEventListener('click', (e) => {
            const target = e.currentTarget as HTMLElement | null;
            switchView(target?.dataset?.view === 'results' ? 'results' : 'model');
          });
        });
      }
    }, 120);


    const handleCanvasChanged = () => {
      if (isCanvasLoadingRef.current || suppressStaleCheckRef.current) return;
      if (currentViewRef.current !== 'model') return;
      triggerDebouncedAutoSave();
      try {
        const currentSpec = exportModelSpec();
        const previousSpec = canvasTopologyRef.current;
        canvasTopologyRef.current = currentSpec;
        if (previousSpec && !isModelTopologyEqual(currentSpec, previousSpec)) {
          if (hasCalculatedOnceRef.current) setIsModelOutdated(true);
          setAnalysisStale(previous => Object.fromEntries(Object.keys(previous).map(id => [id, true])));
        }
      } catch (e) {}
    };

    window.addEventListener('canvas-changed', handleCanvasChanged);

    const handleModSelected = (e: any) => {
      setSelectedModeration(e.detail?.moderation || null);
    };
    const handleSelectionChange = (e: any) => {
      if (e.detail?.type !== 'moderation') {
        setSelectedModeration(null);
      }
    };
    const handleKeyDownMod = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setSelectedModeration(null);
      }
    };

    window.addEventListener('moderation-selected', handleModSelected);
    window.addEventListener('selectionChange', handleSelectionChange);
    window.addEventListener('keydown', handleKeyDownMod);

    return () => {
      clearTimeout(timer);
      if (autoSaveTimerRef.current) clearTimeout(autoSaveTimerRef.current);
      window.removeEventListener('canvas-changed', handleCanvasChanged);
      window.removeEventListener('moderation-selected', handleModSelected);
      window.removeEventListener('selectionChange', handleSelectionChange);
      window.removeEventListener('keydown', handleKeyDownMod);
      setCanvasResults(null);
      loadModelCanvasState({ nodes: [], edges: [] });
      (window as any).__canvasCleanup?.();
    };
  }, [activeStudy?.path, effectiveModelId, family]);


  async function exportResults(scope: 'current' | 'all', format: ResultExportFormat) {
    if (exportingResults.current) return;
    exportingResults.current = true;
    try {
      const analysis = activeResultTab.startsWith('analysis_') ? { id: activeCalculation, data: analysisResultsMap[activeCalculation] } : null;
      let mediation = analysisResultsMap.mediation;
      if (scope === 'all' && !analysis && !plsResults?.is_mga && !mediation && availableAnalyses.includes('mediation') && activeStudy?.path) {
        const loaded = await api.loadProjectResults(activeStudy.path, 'pls', effectiveModelId || undefined, 'mediation');
        if (!loaded.results) throw new Error(loaded.error || 'Could not load the saved mediation tables.');
        mediation = loaded.results;
      }
      const groups = moderationSections(plsResults?.moderation, plsResults);
      const pages = getResultExportPages({
        snapshot: false,
        hasHypotheses: !!Object.keys(activeHypotheses?.entries ?? {}).length,
        hasRunDetails: hasRunDetails(plsResults),
        hasRedundancy: !!plsResults?.convergent_validity_redundancy,
        bootstrapPages,
        modelDataPages,
        hasSpecificIndirect: plsResults?.is_mga ? !!plsResults?.mga_report?.specificIndirectEffects?.length
          : !!(plsResults?.effects_decomposition?.specific_indirect?.length || plsResults?.structural?.specific_indirect?.length || mediation),
        isMga: !!plsResults?.is_mga,
        hasMicom: plsResults?.mga_type === 'permutation',
        hasModeration: groups.length > 0,
        moderationSections: groups,
      });
      const paginate = activeResultTab === 'construct_scores' || fullTableExportTabs.has(activeResultTab)
        || (analysis?.data?.case_results?.length > 100 && standaloneAnalysisSectionIndex(activeResultTab) === 2);
      const sections = scope === 'current' ? paginate
        ? allResultSections([{ id: 'current', title: reportTabDetails.title, group: reportTabDetails.title,
          content: renderResultTables(activeResultTab, true) }])
        : currentResultSections(exportTableArea.current, reportTabDetails.title)
        : allResultSections(analysis ? [
          { id: 'analysis', title: resultCalculationLabel(analysis.id), group: 'Results',
            content: <StandaloneAnalysisResults id={analysis.id} data={analysis.data} /> },
          { id: 'run_details', title: 'Run details', group: 'Run details',
            content: <AnalysisRunDetails id={analysis.id} data={analysis.data} /> },
        ] : pages.map(page => ({ ...page, content: renderResultTables(page.id, true, mediation) })));
      if (!sections.length) {
        setSaveToast('No result tables are available to export.');
        return;
      }
      const config: ReportConfig = {
        modelName: activeModel?.name || 'Model',
        studyName: activeStudy?.name,
        datasetName: activeDataset?.filename,
        svgElement: scope === 'all' ? document.querySelector<SVGSVGElement>('#view-model #model-svg') : null,
        calculationName: analysis ? resultCalculationLabel(analysis.id) : plsResults?.is_mga
          ? (plsResults?.mga_type === 'permutation' ? 'Permutation MGA' : 'Bootstrap MGA')
          : (plsResults?.is_consistent ? 'Consistent PLS-SEM' : 'PLS-SEM'),
        reportTitle: scope === 'current' ? reportTabDetails.title : 'Results report',
        includeDiagram: scope === 'all',
        plsResults: analysis ? analysis.data : plsResults,
        providedSections: sections,
      };
      if (format === 'report') setReportExportConfig(config);
      else if (await exportResultFile(config, format)) {
        setSaveToast(`${sections.length} ${sections.length === 1 ? 'table' : 'tables'} exported`);
        setTimeout(() => setSaveToast(null), 3000);
      }
    } catch (error) {
      console.error('Results export failed:', error);
      setSaveToast(error instanceof Error ? error.message : 'Could not export the results.');
    } finally {
      exportingResults.current = false;
    }
  }

  function renderResultTables(activeResultTab: string, forExport = false, mediation = analysisResultsMap.mediation) {
    const currentTabId = !plsResults?.is_mga && activeResultTab.includes('__') ? activeResultTab.split('__')[0] : activeResultTab;
    const isStandardTable = !currentTabId.startsWith('analysis_');
    return (
      <div className="table-container">
        <div className={isStandardTable ? 'scientific-table-wrap' : undefined}
          tabIndex={!forExport && isStandardTable ? 0 : undefined} role={isStandardTable ? 'region' : undefined}
          aria-label={isStandardTable ? reportTabDetails.title : undefined}>
          {currentTabId.startsWith('analysis_') ? (
            analysisLoading[activeCalculation] ? <p className="results-empty-note">Loading analysis output…</p> : analysisErrors[activeCalculation] ? <p className="results-empty-note">{analysisErrors[activeCalculation]} <button type="button" onClick={() => void loadAnalysis(activeCalculation)}>Retry</button></p> : currentTabId === 'analysis_run_details' ? <div className="scientific-table-wrap"><AnalysisRunDetails id={activeCalculation} data={analysisResultsMap[activeCalculation]} /></div> : <>{activeCalculation === 'gsca' && standaloneAnalysisSectionIndex(activeResultTab) === 0 && analysisResultsMap.gsca?.component_scores && (
              <button type="button" className="results-tool-btn" disabled={savingGscaScores} onClick={() => void saveGscaScores()}>
                {savingGscaScores ? 'Saving scores…' : 'Save component scores as dataset'}
              </button>
            )}<StandaloneAnalysisResults id={activeCalculation} data={analysisResultsMap[activeCalculation]} section={standaloneAnalysisSectionIndex(activeResultTab)} forExport={forExport} /></>
          ) : plsResults?.is_mga && plsResults?.mga_report ? (
            <MgaActiveTableView
              key={activeResultTab}
              report={plsResults.mga_report}
              activeTab={activeResultTab}
            />
          ) : currentTabId === 'hypotheses' ? (
            <HypothesisTestingPanel key={hypothesisScope} results={plsResults} model={lastCalculatedModel?.layout}
              hypotheses={activeHypotheses?.entries} onSave={!forExport && hypothesisPath ? saveModelHypothesis : undefined}
              available={!!activeHypotheses?.entries} loadError={!forExport ? activeHypotheses?.error : undefined} />
          ) : currentTabId.startsWith('moderation') && plsResults?.moderation ? (
            <ModerationDetails data={plsResults.moderation} results={plsResults} section={currentTabId.split('::')[1] ?? '0'} />
          ) : currentTabId === 'specific_indirect_effects' && (plsResults || analysisResultsMap.mediation || analysisLoading.mediation || analysisErrors.mediation) ? (
            <>
              {analysisLoading.mediation && <p className="results-empty-note">Loading mediation results...</p>}
              {analysisErrors.mediation && <p className="results-empty-note">{analysisErrors.mediation} <button type="button" onClick={() => void loadAnalysis('mediation')}>Retry</button></p>}
              <SpecificIndirectResults results={plsResults} mediation={mediation} mediationStale={analysisStale.mediation} />
            </>
          ) : !plsResults ? (
            <div style={{ padding: '60px 20px', textAlign: 'center', color: '#64748b' }}>
              <svg style={{ width: 48, height: 48, margin: '0 auto 16px', color: '#94a3b8' }} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.5}>
                <path d="M9 17v-2m3 2v-4m3 4v-6m2 10H7a2 2 0 01-2-2V5a2 2 0 012-2h5.586a1 1 0 01.707.293l5.414 5.414a1 1 0 01.293.707V19a2 2 0 01-2 2z" />
              </svg>
              <h3 style={{ margin: '0 0 8px', fontSize: '16px', fontWeight: 600, color: '#334155' }}>Model estimates unavailable</h3>
              <p style={{ margin: 0, fontSize: '13px' }}>{isStructured ? 'Choose Calculate to estimate this model.' : isCbsem ? 'Run CB-SEM to estimate factor loadings, structural paths and model fit.' : 'Run the PLS-SEM algorithm to display the core model estimates. Any completed analysis output is shown below.'}</p>
            </div>
          ) : currentTabId === 'path_coefficients' ? (
            getTableMode('path_coefficients') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Source / Target
                    </th>
                    {targetConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {resultConstructs.map(sourceC => (
                    <tr key={sourceC}>
                      <td>
                        {renderConstructLabel(sourceC)}
                      </td>
                      {targetConstructs.map(targetC => {
                        const val = plsResults.structural?.path_coefficients?.[targetC]?.[sourceC];
                        if (val !== undefined && val !== null) {
                          return (
                            <td key={targetC} className="cell-sig">
                              <div className="cell-value">{fmt(val)}</div>
                            </td>
                          );
                        }
                        return <td key={targetC} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Predictor (From)
                    </th>
                    <th>Target (To)</th>
                    <th>Path Coefficient (β)</th>
                    <th>f² Effect Size</th>
                    <th>Inner VIF</th>
                  </tr>
                </thead>
                <tbody>
                  {Object.entries(plsResults.structural?.path_coefficients || {}).flatMap(([target, preds]: [string, any]) =>
                    Object.entries(preds || {}).map(([pred, val]: [string, any]) => {
                      const f2 = plsResults.structural?.f_squared?.[target]?.[pred];
                      const vif = plsResults.structural?.inner_vif?.[target]?.[pred];
                      return (
                        <tr key={`${pred}->${target}`}>
                          <td>
                            {renderConstructLabel(pred)}
                          </td>
                          <td>
                            {renderConstructLabel(target)}
                          </td>
                          <td className="cell-sig">
                            <div className="cell-value">{fmt(val)}</div>
                          </td>
                          <td>{f2 !== undefined ? fmt(f2) : '—'}</td>
                          <td>{vif != null ? fmt(vif) : '—'}</td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            )
          ) : currentTabId === 'total_indirect_effects' ? (
            getTableMode('total_indirect_effects') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Source / Target
                    </th>
                    {targetConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {resultConstructs.map(sourceC => (
                    <tr key={sourceC}>
                      <td>
                        {renderConstructLabel(sourceC)}
                      </td>
                      {targetConstructs.map(targetC => {
                        if (sourceC === targetC) return <td key={targetC} className="cell-empty">—</td>;
                        const eff = (plsResults.structural?.effects || []).find((e: any) => e.from === sourceC && e.to === targetC);
                        if (eff && eff.indirect !== undefined && eff.indirect !== null) {
                          return (
                            <td key={targetC} className="cell-sig">
                              <div className="cell-value">{fmt(eff.indirect)}</div>
                            </td>
                          );
                        }
                        return <td key={targetC} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Source (From)
                    </th>
                    <th>Target (To)</th>
                    <th>Indirect Effect</th>
                  </tr>
                </thead>
                <tbody>
                  {(plsResults.structural?.effects || []).map((eff: any, idx: number) => (
                    <tr key={idx}>
                      <td>
                        {renderConstructLabel(eff.from)}
                      </td>
                      <td>
                        {renderConstructLabel(eff.to)}
                      </td>
                      <td className="cell-sig">
                        <div className="cell-value">{fmt(eff.indirect)}</div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : currentTabId === 'total_effects' ? (
            getTableMode('total_effects') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Source / Target
                    </th>
                    {targetConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {resultConstructs.map(sourceC => (
                    <tr key={sourceC}>
                      <td>
                        {renderConstructLabel(sourceC)}
                      </td>
                      {targetConstructs.map(targetC => {
                        if (sourceC === targetC) return <td key={targetC} className="cell-empty">—</td>;
                        const eff = (plsResults.structural?.effects || []).find((e: any) => e.from === sourceC && e.to === targetC);
                        if (eff && eff.total !== undefined && eff.total !== null) {
                          return (
                            <td key={targetC} className="cell-sig">
                              <div className="cell-value">{fmt(eff.total)}</div>
                            </td>
                          );
                        }
                        return <td key={targetC} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Source (From)
                    </th>
                    <th>Target (To)</th>
                    <th>Direct Effect</th>
                    <th>Indirect Effect</th>
                    <th>Total Effect</th>
                  </tr>
                </thead>
                <tbody>
                  {(plsResults.structural?.effects || []).map((eff: any, idx: number) => (
                    <tr key={idx}>
                      <td>
                        {renderConstructLabel(eff.from)}
                      </td>
                      <td>
                        {renderConstructLabel(eff.to)}
                      </td>
                      <td>{fmt(eff.direct)}</td>
                      <td>{fmt(eff.indirect)}</td>
                      <td className="cell-sig">
                        <div className="cell-value">{fmt(eff.total)}</div>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : currentTabId === 'outer_loadings' ? (
            getTableMode('outer_loadings') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Indicator / Construct
                    </th>
                    {resultConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {allIndicators.map(iid => (
                    <tr key={iid}>
                      <td><strong>{getIndicatorName(iid)}</strong></td>
                      {resultConstructs.map(cid => {
                        const val = plsResults.measurement?.outer_loadings?.[cid]?.[iid];
                        if (val !== undefined && val !== null) {
                          const num = Number(val);
                          const isHigh = num >= 0.708;
                          return (
                            <td key={cid} className={isHigh ? 'cell-sig' : 'cell-ns'}>
                              <div className="cell-value">{fmt(num)}</div>
                            </td>
                          );
                        }
                        return <td key={cid} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Construct
                    </th>
                    <th>Indicator</th>
                    <th>Outer Loading (λ)</th>
                    <th>Indicator Reliability (λ²)</th>
                    <th>Status</th>
                  </tr>
                </thead>
                <tbody>
                  {Object.entries(plsResults.measurement?.outer_loadings || {}).flatMap(([cid, loads]: [string, any]) =>
                    Object.entries(loads || {}).map(([iid, val]: [string, any]) => {
                      const loadNum = Number(val);
                      const rel = plsResults.measurement?.indicator_reliability?.[cid]?.[iid] ?? (loadNum * loadNum);
                      const isHigh = loadNum >= 0.708;
                      return (
                        <tr key={`${cid}-${iid}`}>
                          <td>
                            <div className="construct-label">
                              <div className="construct-dot" style={{ background: constructPalette[cid] || '#6366f1' }} />
                              <span className="construct-name">{getConstructName(cid)}</span>
                            </div>
                          </td>
                          <td><strong>{getIndicatorName(iid)}</strong></td>
                          <td className={isHigh ? 'cell-sig' : 'cell-ns'}>
                            <div className="cell-value">{fmt(loadNum)}</div>
                          </td>
                          <td>{fmt(rel)}</td>
                          <td>
                            <span style={{
                              padding: '2px 8px',
                              borderRadius: '4px',
                              fontSize: '11px',
                              fontWeight: 600,
                              backgroundColor: isHigh ? '#dcfce7' : (loadNum >= 0.6 ? '#fef3c7' : '#fee2e2'),
                              color: isHigh ? '#166534' : (loadNum >= 0.6 ? '#92400e' : '#991b1b')
                            }}>
                              {isHigh ? 'Established (λ ≥ 0.708)' : (loadNum >= 0.6 ? 'Acceptable' : 'Low (< 0.60)')}
                            </span>
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            )
          ) : currentTabId === 'outer_weights' ? (
            getTableMode('outer_weights') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Indicator / Construct
                    </th>
                    {resultConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {allIndicators.map(iid => (
                    <tr key={iid}>
                      <td><strong>{getIndicatorName(iid)}</strong></td>
                      {resultConstructs.map(cid => {
                        const val = plsResults.measurement?.outer_weights?.[cid]?.[iid];
                        if (val !== undefined && val !== null) {
                          return (
                            <td key={cid} className="cell-sig">
                              <div className="cell-value">{fmt(val)}</div>
                            </td>
                          );
                        }
                        return <td key={cid} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Construct
                    </th>
                    <th>Indicator</th>
                    <th>Outer Weight (w)</th>
                    <th>Outer VIF</th>
                  </tr>
                </thead>
                <tbody>
                  {Object.entries(plsResults.measurement?.outer_weights || {}).flatMap(([cid, weights]: [string, any]) =>
                    Object.entries(weights || {}).map(([iid, val]: [string, any]) => {
                      const vif = plsResults.measurement?.outer_vif?.[cid]?.[iid];
                      return (
                        <tr key={`${cid}-${iid}`}>
                          <td>
                            <div className="construct-label">
                              <div className="construct-dot" style={{ background: constructPalette[cid] || '#6366f1' }} />
                              <span className="construct-name">{getConstructName(cid)}</span>
                            </div>
                          </td>
                          <td><strong>{getIndicatorName(iid)}</strong></td>
                          <td className="cell-sig">
                            <div className="cell-value">{fmt(val)}</div>
                          </td>
                          <td>{vif != null ? fmt(vif) : '—'}</td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            )
          ) : currentTabId === 'r_squared' ? (
            <table className="scientific-table">
              <thead>
                <tr>
                  <th>Endogenous Construct</th>
                  <th>R-Square (R²)</th>
                  <th>R-Square Adjusted</th>
                  <th>Variance Explained</th>
                  <th>Explanatory Power</th>
                </tr>
              </thead>
              <tbody>
                {Object.entries(plsResults.structural?.r_squared || {}).map(([cid, val]: [string, any]) => {
                  const r2 = Number(val);
                  const r2Adj = Number(plsResults.structural?.r_squared_adj?.[cid] ?? r2);
                  const power = r2 >= 0.67 ? 'Substantial' : (r2 >= 0.33 ? 'Moderate' : (r2 >= 0.19 ? 'Weak' : 'Very weak'));
                  return (
                    <tr key={cid}>
                      <td>
                        <div className="construct-label">
                          <div className="construct-dot" style={{ background: constructPalette[cid] || '#6366f1' }} />
                          <span className="construct-name">{getConstructName(cid)}</span>
                        </div>
                      </td>
                      <td className="cell-sig">
                        <div className="cell-value">{fmt(r2)}</div>
                      </td>
                      <td>{fmt(r2Adj)}</td>
                      <td>{fmt(r2 * 100)}%</td>
                      <td>
                        <span style={{
                          padding: '2px 8px',
                          borderRadius: '4px',
                          fontSize: '11px',
                          fontWeight: 600,
                          backgroundColor: r2 >= 0.33 ? '#dcfce7' : '#fef3c7',
                          color: r2 >= 0.33 ? '#166534' : '#92400e'
                        }}>
                          {power}
                        </span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : currentTabId === 'f_squared' ? (
            getTableMode('f_squared') === 'matrix' ? (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Predictor / Target
                    </th>
                    {targetConstructs.map(c => (
                      <th key={c}>{getConstructName(c)}</th>
                    ))}
                  </tr>
                </thead>
                <tbody>
                  {resultConstructs.map(pred => (
                    <tr key={pred}>
                      <td>
                        {renderConstructLabel(pred)}
                      </td>
                      {targetConstructs.map(tgt => {
                        const val = plsResults.structural?.f_squared?.[tgt]?.[pred];
                        if (val !== undefined && val !== null) {
                          const f2 = Number(val);
                          const isHigh = f2 >= 0.15;
                          return (
                            <td key={tgt} className={isHigh ? 'cell-sig' : ''}>
                              <div className="cell-value">{fmt(f2)}</div>
                            </td>
                          );
                        }
                        return <td key={tgt} className="cell-empty">—</td>;
                      })}
                    </tr>
                  ))}
                </tbody>
              </table>
            ) : (
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>
                      Predictor (From)
                    </th>
                    <th>Target (To)</th>
                    <th>f² Value</th>
                    <th>Effect Size Interpretation</th>
                  </tr>
                </thead>
                <tbody>
                  {Object.entries(plsResults.structural?.f_squared || {}).flatMap(([target, preds]: [string, any]) =>
                    Object.entries(preds || {}).map(([pred, val]: [string, any]) => {
                      const f2 = Number(val);
                      const interp = f2 >= 0.35 ? 'Large effect (≥ 0.35)' : (f2 >= 0.15 ? 'Medium effect (≥ 0.15)' : (f2 >= 0.02 ? 'Small effect (≥ 0.02)' : 'Negligible (< 0.02)'));
                      return (
                        <tr key={`${pred}->${target}`}>
                          <td>
                            {renderConstructLabel(pred)}
                          </td>
                          <td>
                            {renderConstructLabel(target)}
                          </td>
                          <td className="cell-sig">
                            <div className="cell-value">{fmt(f2)}</div>
                          </td>
                          <td>
                            <span style={{
                              padding: '2px 8px',
                              borderRadius: '4px',
                              fontSize: '11px',
                              fontWeight: 600,
                              backgroundColor: f2 >= 0.15 ? '#dcfce7' : (f2 >= 0.02 ? '#fef3c7' : '#f1f5f9'),
                              color: f2 >= 0.15 ? '#166534' : (f2 >= 0.02 ? '#92400e' : '#475569')
                            }}>
                              {interp}
                            </span>
                          </td>
                        </tr>
                      );
                    })
                  )}
                </tbody>
              </table>
            )) : currentTabId === 'reliability' ? (
            <table className="scientific-table">
              <thead>
                <tr>
                  <th>Construct</th>
                  <th>Cronbach's Alpha (α)</th>
                  <th>Composite Reliability (CR)</th>
                  <th>rho_A (ρA)</th>
                  <th>AVE</th>
                  <th>Evaluation</th>
                </tr>
              </thead>
              <tbody>
                {measurementConstructs.map(cid => {
                  const rv = plsResults.reliability_and_validity || {};
                  const construct = (plsResults.latent_variables || []).find((item: any) => item.id === cid);
                  const formative = String(construct?.type || '').toLowerCase() === 'formative';
                  const alpha = formative ? null : rv.cronbachs_alpha?.[cid] ?? null;
                  const cr = formative ? null : rv.composite_reliability?.[cid] ?? null;
                  const rhoA = formative ? null : rv.rho_a?.[cid] ?? null;
                  const ave = formative ? null : rv.ave?.[cid] ?? null;
                  const isGood = cr == null || ave == null ? null : cr >= 0.7 && ave >= 0.5;
                  return (
                    <tr key={cid}>
                      <td>
                        <div className="construct-label">
                          <div className="construct-dot" style={{ background: constructPalette[cid] || '#6366f1' }} />
                          <span className="construct-name">{getConstructName(cid)}</span>
                        </div>
                      </td>
                      <td className={alpha == null ? '' : alpha >= 0.7 ? 'cell-sig' : 'cell-ns'}>{fmt(alpha)}</td>
                      <td className={cr == null ? '' : cr >= 0.7 ? 'cell-sig' : 'cell-ns'}>{fmt(cr)}</td>
                      <td>{fmt(rhoA)}</td>
                      <td className={ave == null ? '' : ave >= 0.5 ? 'cell-sig' : 'cell-ns'}>{fmt(ave)}</td>
                      <td>
                        <span style={{
                          padding: '2px 8px',
                          borderRadius: '4px',
                          fontSize: '11px',
                          fontWeight: 600,
                          backgroundColor: isGood == null ? 'var(--color-bg-raised)' : isGood ? '#dcfce7' : '#fee2e2',
                          color: isGood == null ? 'var(--color-text-muted)' : isGood ? '#166534' : '#991b1b'
                        }}>
                          {formative ? 'Not applicable to formative constructs' : isGood == null ? 'Not available' : isGood ? 'Meets CR and AVE references' : 'Review model'}
                        </span>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          ) : ['discriminant', 'discriminant_htmt', 'discriminant_fornell'].includes(currentTabId) ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '28px' }}>
              {currentTabId !== 'discriminant_fornell' && <div style={{ overflowX: 'auto' }}>
                {getTableMode('htmt') === 'matrix' ? (
                  <table className="scientific-table">
                    <thead>
                      <tr>
                        <th>
                          Construct
                        </th>
                        {measurementConstructs.map(c => <th key={c}>{getConstructName(c)}</th>)}
                      </tr>
                    </thead>
                    <tbody>
                      {measurementConstructs.map(c1 => (
                        <tr key={c1}>
                          <td>
                            <div className="construct-label">
                              <div className="construct-dot" style={{ background: constructPalette[c1] || '#6366f1' }} />
                              <span className="construct-name">{getConstructName(c1)}</span>
                            </div>
                          </td>
                          {measurementConstructs.map(c2 => {
                            if (c1 === c2) return <td key={c2} className="cell-empty">—</td>;
                            const htmtVal = plsResults.reliability_and_validity?.htmt?.[c1]?.[c2];
                            if (htmtVal !== undefined && htmtVal !== null) {
                              const num = Number(htmtVal);
                              const ok = num < 0.85;
                              return (
                                <td key={c2} className={ok ? 'cell-sig' : 'cell-ns'}>
                                  <div className="cell-value">{fmt(num)}</div>
                                </td>
                              );
                            }
                            return <td key={c2} className="cell-empty">—</td>;
                          })}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                ) : (
                  <table className="scientific-table">
                    <thead>
                      <tr>
                        <th>
                          Construct 1
                        </th>
                        <th>Construct 2</th>
                        <th>HTMT Ratio</th>
                        <th>Evaluation</th>
                      </tr>
                    </thead>
                    <tbody>
                      {measurementConstructs.flatMap((c1, i) =>
                        measurementConstructs.slice(i + 1).map(c2 => {
                          const val = plsResults.reliability_and_validity?.htmt?.[c1]?.[c2] ??
                                      plsResults.reliability_and_validity?.htmt?.[c2]?.[c1];
                          if (val === undefined || val === null) return null;
                          const num = Number(val);
                          const isOk = num < 0.85;
                          const isAcceptable = num < 0.90;
                          return (
                            <tr key={`${c1}-${c2}`}>
                              <td>
                                <div className="construct-label">
                                  <div className="construct-dot" style={{ background: constructPalette[c1] || '#6366f1' }} />
                                  <span className="construct-name">{getConstructName(c1)}</span>
                                </div>
                              </td>
                              <td>
                                <div className="construct-label">
                                  <div className="construct-dot" style={{ background: constructPalette[c2] || '#0ea5e9' }} />
                                  <span className="construct-name">{getConstructName(c2)}</span>
                                </div>
                              </td>
                              <td className={isOk ? 'cell-sig' : 'cell-ns'}>
                                <div className="cell-value">{fmt(num)}</div>
                              </td>
                              <td>
                                <span style={{
                                  padding: '2px 8px',
                                  borderRadius: '4px',
                                  fontSize: '11px',
                                  fontWeight: 600,
                                  backgroundColor: isOk ? '#dcfce7' : (isAcceptable ? '#fef3c7' : '#fee2e2'),
                                  color: isOk ? '#166534' : (isAcceptable ? '#92400e' : '#991b1b')
                                }}>
                                  {isOk ? 'Established (< 0.85)' : (isAcceptable ? 'Acceptable (< 0.90)' : 'High (≥ 0.90)')}
                                </span>
                              </td>
                            </tr>
                          );
                        })
                      ).filter(Boolean)}
                    </tbody>
                  </table>
                )}
              </div>}

              {currentTabId === 'discriminant_fornell' && <div style={{ overflowX: 'auto' }}>
                {getTableMode('fornell_larcker') === 'matrix' ? <table className="scientific-table">
                  <thead>
                    <tr>
                      <th>Construct</th>
                      {measurementConstructs.map(c => <th key={c}>{getConstructName(c)}</th>)}
                    </tr>
                  </thead>
                  <tbody>
                    {measurementConstructs.map(c1 => (
                      <tr key={c1}>
                        <td>
                          <div className="construct-label">
                            <div className="construct-dot" style={{ background: constructPalette[c1] || '#6366f1' }} />
                            <span className="construct-name">{getConstructName(c1)}</span>
                          </div>
                        </td>
                        {measurementConstructs.map(c2 => {
                          const flVal = plsResults.reliability_and_validity?.fornell_larcker?.[c1]?.[c2];
                          if (flVal !== undefined) {
                            const isDiag = c1 === c2;
                            return (
                              <td key={c2} style={isDiag ? { backgroundColor: '#f1f5f9', fontWeight: 700 } : {}}>
                                <div>{fmt(flVal)}</div>
                              </td>
                            );
                          }
                          return <td key={c2} className="cell-empty">—</td>;
                        })}
                      </tr>
                    ))}
                  </tbody>
                </table> : <table className="scientific-table">
                  <thead><tr><th>Construct 1</th><th>Construct 2</th><th>Correlation</th></tr></thead>
                  <tbody>{measurementConstructs.flatMap((c1, index) => measurementConstructs.slice(index + 1).map(c2 => {
                    const value = plsResults.reliability_and_validity?.fornell_larcker?.[c1]?.[c2] ?? plsResults.reliability_and_validity?.fornell_larcker?.[c2]?.[c1];
                    return <tr key={`${c1}-${c2}`}><td>{getConstructName(c1)}</td><td>{getConstructName(c2)}</td><td>{fmt(value)}</td></tr>;
                  }))}</tbody>
                </table>}
              </div>}
            </div>
          ) : ['collinearity', 'collinearity_inner', 'collinearity_outer'].includes(currentTabId) ? (
            <CollinearityResults results={plsResults} section={currentTabId === 'collinearity_outer' ? 'outer' : 'inner'} constructName={getConstructName} indicatorName={getIndicatorName} />
          ) : currentTabId === 'convergent_validity_redundancy' ? (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                <h4 style={{ margin: 0, fontSize: '14px', fontWeight: 600, color: '#1e293b' }}>
                  Convergent Validity of Formative Constructs (Redundancy Analysis)
                </h4>
              </div>
              <table className="scientific-table">
                <thead>
                  <tr>
                    <th>Formative construct</th>
                    <th>Global item construct</th>
                    <th>Path coefficient</th>
                    {plsResults.convergent_validity_redundancy?.some((r: any) => r.bootstrap) && (
                      <>
                        <th>Mean</th>
                        <th>SD</th>
                        <th>t Value</th>
                        <th>p Value</th>
                        <th>95% CI</th>
                      </>
                    )}
                    <th>R² of global item</th>
                    <th>Threshold</th>
                    <th>Result</th>
                  </tr>
                </thead>
                <tbody>
                  {(plsResults.convergent_validity_redundancy || []).map((row: any, idx: number) => {
                    const isSupported = row.supported || (row.path_coefficient >= 0.70);
                    const b = row.bootstrap;
                    return (
                      <tr key={idx}>
                        <td>
                          <strong>{row.formative_construct}</strong>
                        </td>
                        <td>
                          <strong>{row.global_construct}</strong>
                        </td>
                        <td className="cell-sig">
                          <div className="cell-value">{fmt(row.path_coefficient)}</div>
                        </td>
                        {plsResults.convergent_validity_redundancy?.some((r: any) => r.bootstrap) && (
                          <>
                            <td>{b ? fmt(b.mean) : '—'}</td>
                            <td>{b ? fmt(b.se) : '—'}</td>
                            <td>{b ? fmt(b.t_stat) : '—'}</td>
                            <td className={b && b.p_value < 0.05 ? 'cell-sig' : ''}>
                              {b ? fmtP(b.p_value) : '—'}
                            </td>
                            <td>
                              {b && b.ci_low !== undefined ? `[${fmt(b.ci_low)}, ${fmt(b.ci_high)}]` : '—'}
                            </td>
                          </>
                        )}
                        <td>{fmt(row.r_squared)}</td>
                        <td>&ge; 0.70</td>
                        <td>
                          <span style={{
                            padding: '3px 10px',
                            borderRadius: '6px',
                            fontSize: '11px',
                            fontWeight: 600,
                            backgroundColor: isSupported ? 'rgba(34, 197, 94, 0.15)' : 'rgba(239, 68, 68, 0.15)',
                            color: isSupported ? '#15803d' : '#b91c1c',
                            border: `1px solid ${isSupported ? 'rgba(34, 197, 94, 0.3)' : 'rgba(239, 68, 68, 0.3)'}`
                          }}>
                            {row.result || (isSupported ? 'Supported (>= 0.70)' : 'Not supported (< 0.70)')}
                          </span>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              <div style={{
                padding: '12px 16px',
                borderRadius: '8px',
                backgroundColor: 'var(--color-bg-base)',
                border: '1px solid var(--color-border-subtle)',
                fontSize: '12px',
                lineHeight: '1.5',
                color: 'var(--color-text-secondary)'
              }}>
                <div style={{ fontWeight: 600, marginBottom: '4px', color: 'var(--color-text-primary)' }}>
                  Assessment Guide (Hair et al., 2022)
                </div>
                <div>
                  Hair et al. (2022): path coefficient of at least 0.70 (R² of at least 0.50). If not met, consider adding indicators that cover the domain of the construct.
                </div>
              </div>
            </div>
          ) : currentTabId === 'construct_scores' ? (
            <table className="scientific-table">
              <thead>
                <tr>
                  <th>Observation #</th>
                  {resultConstructs.map(c => (
                    <th key={c}>
                      <div style={{ display: 'inline-flex', alignItems: 'center', gap: '4px' }}>
                        <span>{getConstructName(c)}</span>
                        {isInteractionConstruct(c) && (
                          <span
                            className="interaction-badge"
                            style={{
                              fontSize: '9px',
                              fontWeight: 600,
                              padding: '1px 4px',
                              borderRadius: '3px',
                              background: 'rgba(236, 72, 153, 0.12)',
                              color: '#db2777',
                              textTransform: 'uppercase',
                            }}
                          >
                            interaction
                          </span>
                        )}
                      </div>
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {Array.from({ length: Math.min(forExport ? Infinity : 25, Math.max(0, ...Object.values(plsResults.construct_scores || {}).map((scores: any) => scores?.length || 0))) }).map((_, rIdx) => (
                  <tr key={rIdx}>
                    <td><strong>Case #{rIdx + 1}</strong></td>
                    {resultConstructs.map(c => {
                      const val = plsResults.construct_scores?.[c]?.[rIdx];
                      return <td key={c}>{fmt(val)}</td>;
                    })}
                  </tr>
                ))}
              </tbody>
            </table>
          ) : currentTabId.startsWith('bootstrap_') ? (
            <BootstrapInference key={currentTabId} results={plsResults} section={currentTabId} constructName={getConstructName} indicatorName={getIndicatorName} forExport={forExport} />
          ) : modelDataPages.some(([id]) => id === currentTabId) ? (
            <ModelDataResults key={currentTabId} results={plsResults} section={currentTabId} constructName={getConstructName} indicatorName={getIndicatorName} forExport={forExport} />
          ) : currentTabId === 'run_details' ? (
            <RunDetails results={plsResults} />
          ) : currentTabId === 'model_fit' ? (
            <ModelFitResults results={plsResults} />
          ) : null}
        </div>
        {!forExport && !plsResults?.is_mga && ({'path_coefficients':'path_coefficients','total_indirect_effects':'total_indirect_effects','total_effects':'total_effects','outer_loadings':'outer_loadings','outer_weights':'outer_weights','f_squared':'f_squared','discriminant_htmt':'htmt','discriminant':'htmt','discriminant_fornell':'fornell_larcker','htmt':'htmt','fornell_larcker':'fornell_larcker'} as Record<string,string>)[currentTabId] && (() => {
          const key = ({'path_coefficients':'path_coefficients','total_indirect_effects':'total_indirect_effects','total_effects':'total_effects','outer_loadings':'outer_loadings','outer_weights':'outer_weights','f_squared':'f_squared','discriminant_htmt':'htmt','discriminant':'htmt','discriminant_fornell':'fornell_larcker','htmt':'htmt','fornell_larcker':'fornell_larcker' } as Record<string,string>)[currentTabId];
          return <div className="results-table-view-switch" role="group" aria-label="Table view">
            <button type="button" aria-pressed={getTableMode(key) === 'matrix'} onClick={() => setTableMode(key, 'matrix')}>Matrix</button>
            <button type="button" aria-pressed={getTableMode(key) === 'list'} onClick={() => setTableMode(key, 'list')}>List</button>
          </div>;
        })()}
      </div>
    );
  }

  const showDatasetForPreflight = () => {
    switchView('model');
    setIsVarSearchOpen(false);
    setIsDatasetMenuOpen(Boolean(activeDataset));
    requestAnimationFrame(() => (datasetButtonRef.current ?? document.querySelector<HTMLElement>('.dataset-picker-intro'))?.focus());
  };

  const showConstructForPreflight = (id: string) => {
    switchView('model');
    requestAnimationFrame(() => selectCanvasNodeById(id));
  };

  const showGroupsForPreflight = () => {
    if (!activeDataset || !effectiveStudyId) return;
    openTab({ type: 'dataset', title: activeDataset.filename, datasetId: activeDataset.id,
      studyId: effectiveStudyId, workspaceId: activeWorkspaceId, datasetView: 'groups' });
  };

  return (
    <div className="app-body" style={{ width: '100%', height: '100%', overflow: 'hidden' }}>
      <AppSidebar activeNav="workspace" />
      <div style={{ flex: 1, minWidth: 0, height: '100%', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>

  {/* ═══ SUB-HEADER / CONTROL BAR ═══ */}
  <div className="subheader">
    <div className="subheader__breadcrumb">
      <span
        className="subheader__breadcrumb-link"
        id="current-model-workspace"
        onClick={() => {
          if (activeWorkspaceId) {
            openTab({ type: 'workspace', title: activeWorkspace?.name || 'Workspace', workspaceId: activeWorkspaceId });
          }
        }}
      >
        {activeWorkspace?.name || 'Active_Workspace'}
      </span>
      <span className="subheader__breadcrumb-sep">/</span>
      <span
        className="subheader__breadcrumb-link"
        id="current-model-study"
        onClick={() => {
          if (activeWorkspaceId) {
            openTab({ type: 'workspace', title: activeWorkspace?.name || 'Workspace', workspaceId: activeWorkspaceId });
          }
        }}
      >
        {activeStudy?.name || 'Active_Study'}
      </span>
      <span className="subheader__breadcrumb-sep">/</span>
      <span className="subheader__breadcrumb-link" style={{color: 'var(--color-accent)', fontWeight: 600}}>
        {activeModel ? `${activeModel.name}.stsm` : 'Untitled model.stsm'}
      </span>

      <div className="subheader__divider" style={{ margin: '0 8px' }} />

      {/* Auto-Save Live Status Indicator docked beside breadcrumb */}
      <div
        className="subheader__autosave-status"
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '6px',
          fontSize: '11px',
          color: autoSaveStatus === 'error' ? '#ef4444' : 'var(--color-text-muted)',
          userSelect: 'none',
        }}
        title={
          autoSaveStatus === 'saving'
            ? 'Saving changes...'
            : autoSaveStatus === 'error'
            ? (autoSaveError ? `Auto-save error: ${autoSaveError}` : 'Failed to auto-save')
            : 'All changes saved automatically'
        }
      >
        <span
          style={{
            width: '6px',
            height: '6px',
            borderRadius: '50%',
            backgroundColor: autoSaveStatus === 'saving' ? '#eab308' : (autoSaveStatus === 'error' ? '#ef4444' : '#22c55e'),
            display: 'inline-block',
            flexShrink: 0
          }}
        />
        <span style={{ whiteSpace: 'nowrap' }}>{autoSaveStatus === 'saving' ? 'Saving...' : (autoSaveStatus === 'error' ? 'Save error' : 'Saved')}</span>
      </div>
    </div>
    <div className="subheader__actions">
      {/* MGA Canvas Group Selector (SmartPLS parity, docked in subheader) */}
      {plsResults?.is_mga && currentView === 'model' && (
        <div className="subheader__switcher" style={{ marginRight: '4px' }}>
          <button
            type="button"
            className={`subheader__switcher-btn ${mgaCanvasMode === 'group_a' ? 'active' : ''}`}
            onClick={() => {
              setMgaCanvasMode('group_a');
              setCanvasResults(getMgaCanvasResultForMode(plsResults, 'group_a'));
            }}
          >
            {plsResults.groupAName || 'Group A'}
          </button>
          <button
            type="button"
            className={`subheader__switcher-btn ${mgaCanvasMode === 'group_b' ? 'active' : ''}`}
            onClick={() => {
              setMgaCanvasMode('group_b');
              setCanvasResults(getMgaCanvasResultForMode(plsResults, 'group_b'));
            }}
          >
            {plsResults.groupBName || 'Group B'}
          </button>
          <button
            type="button"
            className={`subheader__switcher-btn ${mgaCanvasMode === 'difference' ? 'active' : ''}`}
            onClick={() => {
              setMgaCanvasMode('difference');
              setCanvasResults(getMgaCanvasResultForMode(plsResults, 'difference'));
            }}
          >
            Difference
          </button>
        </div>
      )}

      {currentView === 'results' && (
        <button
          className="subheader__icon-btn"
          type="button"
          onClick={handleOpenSnapshotModal}
          aria-label="Save snapshot"
          title="Save snapshot"
        >
          <Save size={15} aria-hidden="true" />
        </button>
      )}

      {/* Inline Model | Results Switcher */}
      <div className="subheader__switcher subheader__switcher--view">
        <button
          type="button"
          className={`subheader__switcher-btn ${currentView === 'model' ? 'active' : ''}`}
          onClick={() => switchView('model')}
        >
          Model
        </button>
        <button
          type="button"
          className={`subheader__switcher-btn ${currentView === 'results' ? 'active' : ''}`}
          onClick={() => {
            if (plsResults || availableAnalyses.length || Object.keys(analysisResultsMap).length) {
              switchView('results');
            }
          }}
          disabled={!plsResults && !availableAnalyses.length && !Object.keys(analysisResultsMap).length}
          title={plsResults || availableAnalyses.length || Object.keys(analysisResultsMap).length ? 'View Results' : 'Please calculate the model first'}
        >
          Results
        </button>
      </div>

      {/* Inline Calculate Dropdown */}
      <div className="subheader__dropdown-container" ref={calcDropdownRef}>
        <button
          className="subheader__btn subheader__btn--primary results-aligned-action"
          id="calculate-btn"
          type="button"
          onClick={() => setIsCalcMenuOpen(prev => !prev)}
          disabled={isValidating || isCalculating}
          title="Calculate Options"
          aria-expanded={isCalcMenuOpen}
          aria-haspopup="true"
          style={{ gap: 4 }}
        >
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} style={{ width: 13, height: 13 }}><polygon points="5 3 19 12 5 21 5 3" /></svg>
          <span>{isCalculating ? 'Calculating...' : (isValidating ? 'Validating...' : 'Calculate')}</span>
          <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" style={{ width: 14, height: 14, marginLeft: -1, transform: isCalcMenuOpen ? 'rotate(180deg)' : 'none', transition: 'transform 0.15s ease' }}><polyline points="6 9 12 15 18 9" /></svg>
        </button>
        {isCalcMenuOpen && (
          <CalculationMenu
            cbsem={isCbsem}
            family={family}
            onSelect={(id) => {
              setIsCalcMenuOpen(false);
              if (id === 'pls' || id === 'consistent_pls') {
                setModelSettingsConsistent(id === 'consistent_pls');
                setModelSettingsOpen(true);
              } else if (id === 'bootstrap' || id === 'consistent_bootstrap') {
                setBootstrapConsistent(id === 'consistent_bootstrap');
                setIsBootstrapModalOpen(true);
              } else if (id === 'permutation' || id === 'permutation_consistent') {
                setPermutationConsistent(id === 'permutation_consistent');
                setIsPermutationModalOpen(true);
              } else if (id === 'mga_bootstrap' || id === 'mga_bootstrap_consistent') {
                setMgaConsistent(id === 'mga_bootstrap_consistent');
                setIsMgaModalOpen(true);
              } else {
                setAnalysisModalType(id);
                setIsAnalysisModalOpen(true);
              }
            }}
          />
        )}
      </div>
    </div>
  </div>
  {/* ═══ APP BODY ═══ */}
  <div id="view-model" className="view-panel" style={{ display: currentView === 'model' ? 'flex' : 'none' }}>
    <div className="app-body">
      {/* ─── Variable Sidebar (Left) ─── */}
      <aside className="var-sidebar" id="var-sidebar" onKeyDown={event => {
        if (isDatasetMenuOpen && event.key === 'Escape') {
          event.stopPropagation();
          setIsDatasetMenuOpen(false);
          datasetButtonRef.current?.focus();
        }
      }}>
        {activeDataset ? (
          <div className="var-sidebar__header">
            {isVarSearchOpen ? (
              <div className="inline-search-wrap">
                <input
                  autoFocus
                  type="text"
                  className="sidebar-inline-search"
                  value={variableFilter}
                  onChange={(e) => setVariableFilter(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === 'Escape') {
                      setIsVarSearchOpen(false);
                      setVariableFilter('');
                    }
                  }}
                  onBlur={event => {
                    if (!variableFilter && !event.relatedTarget?.matches('[data-search-action]')) setIsVarSearchOpen(false);
                  }}
                  placeholder="Filter variables…"
                />
              </div>
            ) : (
              <button
                ref={datasetButtonRef}
                className="workbench-picker__trigger"
                title={activeDataset.filename}
                type="button"
                aria-expanded={isDatasetMenuOpen}
                aria-haspopup="menu"
                aria-label={`Select dataset, current dataset ${activeDataset.filename}`}
                onClick={() => setIsDatasetMenuOpen(prev => !prev)}
              >
                <span>{activeDataset.filename}</span>
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><polyline points="6 9 12 15 18 9" /></svg>
              </button>
            )}
            <div className="var-sidebar__header-actions">
              <SearchAction
                className={`icon-btn icon-btn--sm ${isVarSearchOpen ? 'active' : ''}`}
                active={isVarSearchOpen}
                label="Filter variables"
                onClick={() => {
                  setIsDatasetMenuOpen(false);
                  setIsVarSearchOpen((open) => !open);
                  if (isVarSearchOpen) setVariableFilter('');
                }}
              />
              <button
                className="icon-btn icon-btn--sm"
                title={areCategoriesCollapsed ? 'Expand all' : 'Collapse all'}
                type="button"
                onClick={() => setAreCategoriesCollapsed((current) => !current)}
              >
                <span className="material-symbols-outlined">
                  {areCategoriesCollapsed ? 'unfold_more' : 'unfold_less'}
                </span>
              </button>
            </div>
          </div>
        ) : null}

        {/* Floating Dataset Switch Dropdown attached to sidebar */}
        {isDatasetMenuOpen && activeDataset && (
          <div
            ref={datasetDropdownRef}
            className="canvas-dataset-dropdown workbench-picker"
            role="menu"
            aria-label="Switch dataset"
          >
            <div className="canvas-dataset-dropdown__header">Switch dataset</div>
            <div className="canvas-dataset-dropdown__list">
              {studyDatasets.map((ds) => {
                const isCurrent = ds.id && activeDataset.id ? ds.id === activeDataset.id : ds.filename === activeDataset.filename;
                return (
                  <button
                    key={ds.id || ds.filename}
                    type="button"
                    role="menuitemradio"
                    aria-checked={isCurrent}
                    className={`canvas-dataset-dropdown__item workbench-picker__item ${isCurrent ? 'selected' : ''}`}
                    onClick={() => {
                      handleSelectDataset(ds);
                      setIsDatasetMenuOpen(false);
                    }}
                  >
                    <span className="canvas-dataset-dropdown__item-name">{ds.filename}</span>
                    {isCurrent && <span className="material-symbols-outlined workbench-picker__check" aria-hidden="true">check</span>}
                  </button>
                );
              })}
            </div>
            <div className="canvas-dataset-dropdown__footer">
              <button
                type="button"
                role="menuitem"
                className="canvas-dataset-dropdown__add-btn"
                onClick={() => {
                  setIsDatasetMenuOpen(false);
                  fileInputRef.current?.click();
                }}
              >
                <span className="material-symbols-outlined" style={{ fontSize: '16px' }}>add</span>
                <span>Import new dataset…</span>
              </button>
            </div>
          </div>
        )}

        {activeDataset ? (
          <div className="var-sidebar__list" id="var-list">
            {isVarSearchOpen && variableFilter && visibleVariables.length === 0 && (
              <span className="inline-search-empty">No variables found</span>
            )}
            {categories.map(cat => {
              const varsInCat = visibleVariables.filter(v => String(v.category ?? 'General') === cat);
              if (varsInCat.length === 0) return null;
              return (
                <div className="var-cat" key={cat}>
                  <div
                    className="var-cat__header"
                    draggable
                    onDragStart={(event) => handleCategoryDragStart(event, cat, varsInCat.map(v => String(v.name)))}
                    onClick={() => toggleCategory(cat)}
                  >
                    <div className="var-cat__header-left">
                      <svg className={`cat-chevron ${areCategoriesCollapsed || collapsedCategories.has(cat) ? 'rotated' : ''}`} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><polyline points="6 9 12 15 18 9" /></svg>
                      <span className="var-cat__name">{cat}</span>
                    </div>
                    <span className="var-cat__count">{varsInCat.length}</span>
                  </div>
                  <div className={`var-items ${areCategoriesCollapsed || collapsedCategories.has(cat) ? 'hidden' : ''}`}>
                    {varsInCat.map(v => {
                      const vName = String(v.name ?? '');
                      const isSelected = selectedVarNames.has(vName);
                      return (
                        <div
                          className={`var-item ${isSelected ? 'selected' : ''}`}
                          key={v.name}
                          data-variable-name={vName}
                          draggable
                          onClick={(event) => handleVariableClick(event, vName)}
                          onDragStart={event => handleVariableDragStart(event, vName)}
                        >
                          <span className="var-item__name">{v.name}</span>
                          <span className="var-item__type">{String(v.scaleType ?? 'Unknown').slice(0, 3).toUpperCase()}</span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        ) : (
          <div className="dataset-picker-sidebar animate-fade-in">
            <div className="var-sidebar__header">
              <span className="var-sidebar__header-label" style={{ fontWeight: 600 }}>Available Datasets</span>
              <div className="var-sidebar__header-actions">
                <span className="sidebar-item__badge">{studyDatasets.length}</span>
              </div>
            </div>

            <div className="dataset-picker-content">
              <div className="dataset-picker-intro" tabIndex={-1}>
                Select a dataset for this model to populate indicators:
              </div>

              {studyDatasets.length > 0 ? (
                <div className="dataset-picker-list">
                  {studyDatasets.map((ds) => (
                    <div
                      key={ds.id || ds.filename}
                      className="dataset-picker-card"
                      onClick={() => handleSelectDataset(ds)}
                      title={`Click to use ${ds.filename}`}
                    >
                      <div className="dataset-picker-card__icon">
                        <span className="material-symbols-outlined">dataset</span>
                      </div>
                      <div className="dataset-picker-card__details">
                        <div className="dataset-picker-card__title">{ds.filename}</div>
                        <div className="dataset-picker-card__meta">
                          <span className="file-badge file-badge--default">{ds.rows?.length || 0} rows</span>
                          <span className="file-badge file-badge--default">{ds.variables?.length || 0} vars</span>
                        </div>
                      </div>
                      <div className="dataset-picker-card__arrow">
                        <span className="material-symbols-outlined">chevron_right</span>
                      </div>
                    </div>
                  ))}
                </div>
              ) : (
                <div style={{ textAlign: 'center', padding: '16px 8px', color: 'var(--color-text-muted)', fontSize: 'var(--text-xs)' }}>
                  No datasets imported yet.
                </div>
              )}

              <div className="dataset-picker-divider" />

              <button
                type="button"
                onClick={() => fileInputRef.current?.click()}
                disabled={isImporting}
                className="var-sidebar__insert-btn"
                style={{ marginTop: '4px' }}
              >
                <span className="material-symbols-outlined" style={{ fontSize: '18px' }}>upload_file</span>
                <span>{isImporting ? 'Parsing...' : 'Import New Dataset'}</span>
              </button>
            </div>
          </div>
        )}
        <input
          type="file"
          accept=".csv,.txt,.xlsx,.xls,.sav"
          ref={fileInputRef}
          onChange={handleFileUpload}
          style={{ display: 'none' }}
        />
      </aside>
      {/* ─── Center Canvas Area ─── */}
      <main
        className="canvas-area"
        style={{ backgroundColor: settings.canvasBgColor || undefined }}
        onDragEnter={event => { event.preventDefault(); event.dataTransfer.dropEffect = 'copy'; }}
        onDragOver={event => { event.preventDefault(); event.dataTransfer.dropEffect = 'copy'; }}
        onDrop={handleCanvasDrop}
      >
        {/* Toolbar Pill */}
        <div className="canvas-toolbar" role="toolbar" aria-label="Model canvas tools">
          {/* Group 1: Select, Connect, Erase, Auto-Align */}
          <div className="tb-btn active" id="btn-select" title="Select (V)"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><path d="M3 3l7.07 16.97 2.51-7.39 7.39-2.51L3 3z" /><path d="M13 13l6 6" /></svg></div>
          <div className="tb-btn" id="btn-connect" title={isRegression ? "Connect a predictor to the outcome (P)" : isCbsem || family === "GSCA" ? "Connect a predictor to an outcome (P)" : "Connect (P) - Connect constructs or drag to the middle of a path for moderation"}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><line x1={5} y1={12} x2={19} y2={12} /><polyline points="12 5 19 12 12 19" /></svg></div>
          <div className="tb-btn" title="Erase Element (E)" id="btn-erase">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} style={{ width: 16, height: 16 }}>
              <line x1={18} y1={6} x2={6} y2={18} strokeLinecap="round" strokeLinejoin="round" />
              <line x1={6} y1={6} x2={18} y2={18} strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </div>
          <div className="tb-btn" title="Auto-Align Model">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} style={{ width: 16, height: 16 }}>
              <rect x={4} y={4} width={6} height={6} rx={1} />
              <rect x={14} y={14} width={6} height={6} rx={1} />
              <line x1={10} y1={7} x2={17} y2={7} />
              <line x1={17} y1={7} x2={17} y2={14} />
            </svg>
          </div>

          <div className="tb-divider" />

          {/* Group 2: Latent, Moderation, Quadratic, Gaussian, Text */}
          <div
            className="tb-btn"
            id="btn-add-latent"
            title={isCbsem ? "Add a common factor (O)" : isRegression ? "Add a variable (O), then drop a dataset column on it" : isStructured ? "Add a component (O)" : "Latent variable (O)"}
          >
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}>
              <circle cx={12} cy={12} r={8} />
              <line x1={12} y1={8} x2={12} y2={16} strokeLinecap="round" />
              <line x1={8} y1={12} x2={16} y2={12} strokeLinecap="round" />
            </svg>
          </div>
          <div className="tb-btn" title="Moderation Effect (M)" style={{ display: 'none' }}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><circle cx={12} cy={12} r={10} /><line x1={12} y1={8} x2={12} y2={16} /><line x1={8} y1={12} x2={16} y2={12} /></svg></div>
          {(family === "PLS-SEM" || family === "Path Analysis" || family === "GSCA") && <div className="tb-btn" title="Quadratic Effect (Q)"><span className="tb-btn--text">x²</span></div>}
          {!isCbsem && <div className="tb-btn" title="Gaussian Copula — select a predictor path">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" aria-hidden="true">
              <path d="M3 18h18M4 15c4 0 4-8 8-8s4 8 8 8" />
            </svg>
          </div>}
          {isRegression && <button type="button" className="tb-btn" id="btn-regression-intercept" aria-label="Include intercept" aria-pressed="true" title="Toggle the regression intercept">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" aria-hidden="true"><path d="M5 12h14M12 5v14" /><circle cx="12" cy="12" r="8.5" /></svg>
          </button>}
          {family === 'Path Analysis' && <button type="button" className="tb-btn" aria-label="Path model templates" title="Build a moderation or mediation model on an empty canvas"
            onClick={() => {
              if (getModelCanvasState()?.nodes?.length) { setSaveToast('Path templates require an empty model canvas.'); return; }
              if (!activeDataset?.variables?.length) { setSaveToast('Select a dataset before using a path template.'); return; }
              setShowPathTemplate(true);
            }}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><rect x="3" y="9" width="5" height="5" rx="1" /><rect x="16" y="3" width="5" height="5" rx="1" /><rect x="16" y="16" width="5" height="5" rx="1" /><path d="M8 11.5h4.5V5.5H16m-3.5 6v7H16" /></svg></button>}
          {family === 'Path Analysis' && <button type="button" className="tb-btn" id="btn-path-control" aria-label="Toggle control variable" title="Select a component, then toggle its control role">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" aria-hidden="true"><path d="M4 7h7m4 0h5M4 16h3m4 0h9" /><circle cx="13" cy="7" r="2" /><circle cx="9" cy="16" r="2" /></svg>
          </button>}
          {isCbsem && <button type="button" className="tb-btn" id="btn-cbsem-covariance" aria-label="Add or remove covariance" title="Covariance — drag between two exogenous factors">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.7} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true"><path d="M4 12h16M8 8l-4 4 4 4m8-8 4 4-4 4" /></svg>
          </button>}
          <div className="tb-btn" id="btn-add-text-note" title="Text Note (T)" data-action="add-text-note"><span className="tb-btn--text">T</span></div>

          <div className="tb-divider" />
          <button className="tb-btn" type="button" title="Undo (Cmd+Z / Ctrl+Z)" id="btn-undo">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} style={{width: 16, height: 16}}><path strokeLinecap="round" strokeLinejoin="round" d="M3 7v6h6" /><path strokeLinecap="round" strokeLinejoin="round" d="M21 17a9 9 0 0 0-9-9 9 9 0 0 0-6 2.3L3 13" /></svg>
          </button>
          <button className="tb-btn" type="button" title="Redo (Cmd+Shift+Z / Ctrl+Y)" id="btn-redo">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2} style={{width: 16, height: 16}}><path strokeLinecap="round" strokeLinejoin="round" d="M21 7v6h-6" /><path strokeLinecap="round" strokeLinejoin="round" d="M3 17a9 9 0 0 1 9-9 9 9 0 0 1 6 2.3L21 13" /></svg>
          </button>

          {nodeStyle ? <NodeAppearance key={nodeStyle.id} style={nodeStyle} open={openDropdown} setOpen={setOpenDropdown}
              onApply={patch => document.dispatchEvent(new CustomEvent('node-appearance-change', { detail: patch }))} />
            : connectionStyle && <ConnectionAppearance style={connectionStyle} open={openDropdown} setOpen={setOpenDropdown}
              onApply={patch => document.dispatchEvent(new CustomEvent('connection-appearance-change', { detail: patch }))} />}
        </div>

        {/* Zoom HUD */}
        <div className="canvas-hud">
          <EditableCanvasZoom />
          <div className="hud-btn" id="hud-fit" title="Fit to Screen"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={2}><polyline points="4 14 4 20 10 20" /><polyline points="20 10 20 4 14 4" /><line x1={14} y1={10} x2={21} y2={3} /><line x1={3} y1={21} x2={10} y2={14} /></svg> Fit</div>
          <div className="hud-divider" />
          <div className="hud-icon-btn active" id="hud-snap" title="Snap to Grid"><svg viewBox="0 0 24 24" fill="currentColor"><circle cx="4" cy="4" r="2" /><circle cx="12" cy="4" r="2" /><circle cx="20" cy="4" r="2" /><circle cx="4" cy="12" r="2" /><circle cx="12" cy="12" r="2" /><circle cx="20" cy="12" r="2" /><circle cx="4" cy="20" r="2" /><circle cx="12" cy="20" r="2" /><circle cx="20" cy="20" r="2" /></svg></div>
          <div className="hud-divider" />
          <div
            className="hud-btn"
            id="hud-reset"
            title="Reset Default Styles"
            onClick={(e) => {
              if ((e.currentTarget as HTMLElement).classList.contains('disabled')) return;
              setHudConfirm(c => c === 'reset' ? null : 'reset');
            }}
            style={{ color: 'var(--color-text-secondary)', padding: '0 6px', position: 'relative' }}
          >
            <RotateCcw size={15} />
          </div>
          <div
            className="hud-btn"
            id="hud-clear"
            title="Clear Canvas and Results"
            onClick={(e) => {
              if ((e.currentTarget as HTMLElement).classList.contains('disabled')) return;
              setHudConfirm(c => c === 'clear' ? null : 'clear');
            }}
            style={{ color: '#ef4444', padding: '0 6px', position: 'relative' }}
          >
            <Trash2 size={16} color="#ef4444" />
          </div>

          <div className="hud-divider" />
          <div
            className="hud-btn"
            id="hud-export-diagram"
            title="Export Publication Diagram (Vector SVG, 300/600 DPI, Journal B&W)"
            onClick={() => setIsExportModalOpen(true)}
            style={{ color: 'var(--color-accent)', padding: '0 8px', display: 'flex', alignItems: 'center', gap: 4 }}
          >
            <Download size={14} />
            <span style={{ fontSize: 11, fontWeight: 600 }}>Export</span>
          </div>

          {/* Popover confirmation matching canvas-hud pill dimensions & aesthetic */}
          {hudConfirm === 'reset' && (
            <div
              className="canvas-hud-confirm-popover"
              style={{
                position: 'absolute',
                bottom: 'calc(100% + 8px)',
                left: 0,
                right: 0,
                height: '38px',
                backgroundColor: 'var(--color-bg-elevated)',
                backdropFilter: 'blur(12px)',
                border: '1px solid var(--color-border-default)',
                boxShadow: 'var(--shadow-float)',
                borderRadius: 'var(--radius-xl)',
                padding: '4px 10px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                boxSizing: 'border-box',
                whiteSpace: 'nowrap',
                zIndex: 100,
              }}
            >
              <span style={{ color: 'var(--color-text-primary)', fontWeight: 500, fontSize: '12px' }}>
                Reset styles to default?
              </span>
              <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                <button
                  type="button"
                  onClick={() => setHudConfirm(null)}
                  style={{
                    height: '24px',
                    padding: '0 8px',
                    borderRadius: 'var(--radius-md, 6px)',
                    backgroundColor: 'transparent',
                    color: 'var(--color-text-secondary)',
                    border: 'none',
                    fontSize: '11px',
                    fontWeight: 500,
                    cursor: 'pointer',
                    transition: 'all var(--transition-fast)',
                  }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => {
                    resetModelStyles();
                    setHudConfirm(null);
                    setSaveToast('Model styles reset to default');
                    setTimeout(() => setSaveToast(null), 2500);
                  }}
                  style={{
                    height: '24px',
                    padding: '0 10px',
                    borderRadius: 'var(--radius-md, 6px)',
                    backgroundColor: 'var(--color-accent)',
                    color: '#ffffff',
                    border: 'none',
                    fontSize: '11px',
                    fontWeight: 600,
                    cursor: 'pointer',
                    boxShadow: '0 1px 3px rgba(107, 78, 230, 0.3)',
                    transition: 'all var(--transition-fast)',
                  }}
                >
                  Reset
                </button>
              </div>
            </div>
          )}

          {hudConfirm === 'clear' && (
            <div
              className="canvas-hud-confirm-popover"
              style={{
                position: 'absolute',
                bottom: 'calc(100% + 8px)',
                left: 0,
                right: 0,
                height: '38px',
                backgroundColor: 'var(--color-bg-elevated)',
                backdropFilter: 'blur(12px)',
                border: '1px solid var(--color-border-default)',
                boxShadow: 'var(--shadow-float)',
                borderRadius: 'var(--radius-xl)',
                padding: '4px 10px',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                boxSizing: 'border-box',
                whiteSpace: 'nowrap',
                zIndex: 100,
              }}
            >
              <span style={{ color: '#ef4444', fontWeight: 500, fontSize: '12px' }}>
                Clear canvas & results?
              </span>
              <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
                <button
                  type="button"
                  onClick={() => setHudConfirm(null)}
                  style={{
                    height: '24px',
                    padding: '0 8px',
                    borderRadius: 'var(--radius-md, 6px)',
                    backgroundColor: 'transparent',
                    color: 'var(--color-text-secondary)',
                    border: 'none',
                    fontSize: '11px',
                    fontWeight: 500,
                    cursor: 'pointer',
                    transition: 'all var(--transition-fast)',
                  }}
                >
                  Cancel
                </button>
                <button
                  type="button"
                  onClick={() => {
                    handleConfirmClearCanvas();
                    setHudConfirm(null);
                  }}
                  style={{
                    height: '24px',
                    padding: '0 10px',
                    borderRadius: 'var(--radius-md, 6px)',
                    backgroundColor: '#ef4444',
                    color: '#ffffff',
                    border: 'none',
                    fontSize: '11px',
                    fontWeight: 600,
                    cursor: 'pointer',
                    boxShadow: '0 1px 3px rgba(239, 68, 68, 0.3)',
                    transition: 'all var(--transition-fast)',
                  }}
                >
                  Clear
                </button>
              </div>
            </div>
          )}
        </div>
        {/* SVG Engine Engine */}
        <svg id="model-svg" width="100%" height="100%" style={{display: 'block'}} onDragOver={event => { event.preventDefault(); event.dataTransfer.dropEffect = 'copy'; }} onDrop={handleCanvasDrop}>
          <defs>
            <pattern id="dot-grid" width={20} height={20} patternUnits="userSpaceOnUse">
              <circle cx={2} cy={2} r={1.2} fill={canvasGridColors.dot} />
            </pattern>
            <pattern id="line-grid" width={20} height={20} patternUnits="userSpaceOnUse">
              <path d="M 20 0 L 0 0 0 20" fill="none" stroke={canvasGridColors.line} strokeWidth="1" />
            </pattern>
            <marker id="arrowhead" markerWidth={10} markerHeight={7} refX={9} refY="3.5" orient="auto">
              <polygon points="0 0, 10 3.5, 0 7" fill="var(--color-text-secondary)" style={{pointerEvents: 'none'}} />
            </marker>
            <marker id="arrowhead-selected" markerWidth={10} markerHeight={7} refX={9} refY="3.5" orient="auto">
              <polygon points="0 0, 10 3.5, 0 7" fill="var(--color-accent)" style={{pointerEvents: 'none'}} />
            </marker>
            <marker id="arrow-solid" markerWidth={10} markerHeight={10} refX={9} refY={5} orient="auto">
              <polygon points="0 1.5, 9 5, 0 8.5" fill="currentColor" />
            </marker>
            <marker id="arrow-solid-selected" markerWidth={10} markerHeight={10} refX={9} refY={5} orient="auto">
              <polygon points="0 1.5, 9 5, 0 8.5" fill="var(--color-accent)" />
            </marker>
            <marker id="arrow-open" markerWidth={10} markerHeight={10} refX={8.5} refY={5} orient="auto">
              <path d="M 1 1.5 L 8.5 5 L 1 8.5" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
            </marker>
            <marker id="arrow-open-selected" markerWidth={10} markerHeight={10} refX={8.5} refY={5} orient="auto">
              <path d="M 1 1.5 L 8.5 5 L 1 8.5" fill="none" stroke="var(--color-accent)" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
            </marker>
            <marker id="arrow-diamond" markerWidth={10} markerHeight={10} refX={9} refY={5} orient="auto">
              <polygon points="1 5, 5 1.8, 9 5, 5 8.2" fill="currentColor" />
            </marker>
            <marker id="arrow-diamond-selected" markerWidth={10} markerHeight={10} refX={9} refY={5} orient="auto">
              <polygon points="1 5, 5 1.8, 9 5, 5 8.2" fill="var(--color-accent)" />
            </marker>
            <marker id="arrow-circle" markerWidth={10} markerHeight={10} refX={8.5} refY={5} orient="auto">
              <circle cx={5} cy={5} r={3.5} fill="currentColor" />
            </marker>
            <marker id="arrow-circle-selected" markerWidth={10} markerHeight={10} refX={8.5} refY={5} orient="auto">
              <circle cx={5} cy={5} r={3.5} fill="var(--color-accent)" />
            </marker>
          </defs>
          <rect id="bg-color-rect" width="100%" height="100%" fill={settings.canvasBgColor || 'transparent'} />
          <rect id="bg-rect" width="100%" height="100%" fill={settings.canvasGrid === 'blank' ? 'transparent' : settings.canvasGrid === 'grid' ? 'url(#line-grid)' : 'url(#dot-grid)'} />
          <g id="zoom-layer">
            <g id="edges-layer" />
            <g id="nodes-layer" />
            <g id="guides-layer" />
          </g>
        </svg>
        <div className="canvas-empty-hint" id="canvas-empty-hint">Drag variables from the left panel to create constructs</div>


      </main>
    </div>{/* /app-body */}
  </div>{/* /view-model */}
  <div id="view-results" className="view-panel" style={{ display: currentView === 'results' ? 'flex' : 'none' }}>
    {/* ═══ APP BODY ═══ */}
    <div className="app-body">
      {/* ─── Results Hierarchy Tree (Left) ─── */}
      <ResultsNavigation
        activeTab={activeResultTab}
        savedCalculations={savedCalculations}
        activeCalculation={activeCalculation}
        onSelectSavedCalculation={id => {
          if (!activeStudy?.path) return;
          const requestId = ++resultSelectionRequestRef.current;
          if (isStructuralAnalysis(id) || ['cta', 'ipma', 'predict', 'pca', 'cbsem', 'cbsem_bootstrap', 'cbsem_mga', 'cbsem_invariance', 'cbsem_mga_comparison', 'cbsem_comparison', 'cbsem_pca', 'ordinal_pls', 'ordinal_bootstrap', 'experimental_fimix', 'experimental_pos'].includes(id)) {
            setActiveCalculation(id);
            setActiveResultTab(`analysis_${id}`);
            setLatestAnalysis({ id, revision: Date.now() });
            if (!analysisResultsMap[id]) void loadAnalysis(id);
            return;
          }
          const requestedModel = analysisModelKey;
          void loadCalculation(activeStudy.path, effectiveModelId || undefined, id).then(async response => {
            // Projects saved by older versions may have put MGA or bootstrap in
            // the base slot. Prefer the preserved PLS estimate when available.
            if (id === 'pls' && response.results?.is_mga) {
              const base = await api.loadProjectResults(activeStudy.path, 'pls', effectiveModelId || undefined, '_saved_pls');
              if (base.results) response = base;
            }
            if (analysisModelKeyRef.current !== requestedModel || requestId !== resultSelectionRequestRef.current) return;
            if (!response.results) { setSaveToast(response.error || 'Could not load saved calculation'); return; }
            setActiveCalculation(id);
            setPlsResults(response.results);
            plsResultsRef.current = response.results;
            setCanvasResults(response.results.is_mga ? getMgaCanvasResultForMode(response.results, mgaCanvasMode) : response.results);
            const calculatedSnapshot = { spec: response.spec, layout: response.diagram_layout };
            setLastCalculatedModel(calculatedSnapshot);
            lastCalculatedModelRef.current = calculatedSnapshot;
            setIsModelOutdated(false);
            setActiveResultTab(response.results.is_mga ? `path_coefficients__${response.results.mga_type === 'permutation' ? 'permutation_test' : 'bootstrap_mga'}` : 'path_coefficients');
          }).catch(error => {
            if (analysisModelKeyRef.current === requestedModel && requestId === resultSelectionRequestRef.current) {
              setSaveToast(`Could not load saved calculation: ${error?.message || 'Unknown error'}`);
            }
          });
        }}
        onSelect={(id) => {
          setActiveResultTab(id);
          if (id === 'specific_indirect_effects' && availableAnalyses.includes('mediation') && !analysisResultsMap.mediation && !analysisLoading.mediation) {
            void loadAnalysis('mediation');
          }
        }}
        hasRedundancy={!!plsResults?.convergent_validity_redundancy}
        hasRunDetails={activeResultTab.startsWith('analysis_') ? !!analysisResultsMap[activeCalculation] : hasRunDetails(plsResults)}
        hasHypotheses={!!plsResults && !isStandaloneFamily}
        hasSpecificIndirect={plsResults?.is_mga ? !!(plsResults?.mga_report?.specificIndirectEffects?.length) : !!(plsResults?.effects_decomposition?.specific_indirect?.length || plsResults?.structural?.specific_indirect?.length || availableAnalyses.includes('mediation') || analysisResultsMap.mediation)}
        isMga={!!plsResults?.is_mga && !activeResultTab.startsWith('analysis_')}
        hasMicom={plsResults?.is_mga && plsResults?.mga_type === 'permutation'}
        mgaAvailable={plsResults?.mga_report ? [
          ['path_coefficients', 'pathCoefficients'], ['total_effects', 'totalEffects'],
          ['total_indirect_effects', 'totalIndirectEffects'], ['specific_indirect_effects', 'specificIndirectEffects'],
          ['outer_loadings', 'outerLoadings'], ['outer_weights', 'outerWeights'],
        ].filter(([, key]) => Array.isArray(plsResults.mga_report[key]) && plsResults.mga_report[key].length > 0).map(([id]) => id) : undefined}
        analysisOnly={activeResultTab.startsWith('analysis_')}
        analysisTitle={standaloneAnalysisTitles[activeCalculation]}
        analysisSections={standaloneAnalysisSections(activeCalculation, analysisResultsMap[activeCalculation])}
        bootstrapPages={bootstrapPages}
        modelDataPages={modelDataPages}
        hasModeration={!plsResults?.is_mga && moderationSections(plsResults?.moderation, plsResults).length > 0}
        moderationSections={moderationSections(plsResults?.moderation, plsResults)}
      />
      {/* ─── Center Results Area ─── */}
      <main className="results-main">
        {/* Header Area with Inline Title and Table Actions */}
        <div className="report-header">
          <div className="report-header__top">
            <div>
              <h1 className="report-header__title" title={reportTabDetails.title}>
                <span className="report-header__name">{reportTabDetails.title}</span>
                {reportTabDetails.badge && <span className="report-header__title-sub" title={reportTabDetails.badge}>{reportTabDetails.badge}</span>}
                {!activeResultTab.startsWith('analysis_') && plsResults?.is_consistent && <span className="report-header__title-sub">Consistent PLS</span>}
              </h1>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexShrink: 0 }}>
              <button
                className="results-tool-btn results-aligned-action results-table-action"
                type="button"
                onClick={handleCopyCurrentTable}
                title="Copy all tables on this page to clipboard"
                style={{
                  backgroundColor: copiedPageTable ? 'rgba(34, 197, 94, 0.12)' : undefined,
                  color: copiedPageTable ? '#16a34a' : undefined,
                  borderColor: copiedPageTable ? '#16a34a' : undefined,
                }}
              >
                {copiedPageTable ? <Check size={13} strokeWidth={2.5} /> : <Copy size={13} />}
                <span>{copiedPageTable ? 'Copied!' : 'Copy Table'}</span>
              </button>
              <ResultsExportMenu onExport={exportResults} />
            </div>
          </div>
        </div>

        {/* Outdated Calculation Notice Banner */}
        {(activeResultTab.startsWith('analysis_') ? !!analysisStale[activeCalculation] : isModelOutdated) && (
          <div
            style={{
              margin: '12px 24px 0',
              padding: '12px 16px',
              borderRadius: '8px',
              backgroundColor: 'rgba(234, 179, 8, 0.1)',
              border: '1px solid rgba(234, 179, 8, 0.35)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: '16px',
              fontSize: '13px',
              color: 'var(--color-text-primary)',
              flexShrink: 0
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
              <AlertTriangle size={20} color="#eab308" style={{ flexShrink: 0 }} />
              <div>
                <div style={{ fontWeight: 600, color: 'var(--color-text-primary)' }}>Previous Calculation Results</div>
                <div style={{ fontSize: '12px', color: 'var(--color-text-secondary)', marginTop: '2px' }}>
                  The model was modified after these results were calculated. These figures correspond to a previous version of the model.
                </div>
              </div>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: '8px', flexShrink: 0 }}>
              <button
                type="button"
                onClick={openCurrentCalculationSettings}
                disabled={isCalculating}
                style={{
                  padding: '6px 14px',
                  fontSize: '12px',
                  fontWeight: 500,
                  borderRadius: '6px',
                  border: 'none',
                  background: 'var(--color-accent)',
                  color: '#fff',
                  cursor: 'pointer',
                }}
              >
                {isCalculating ? 'Recalculating...' : 'Recalculate Current Model'}
              </button>
            </div>
          </div>
        )}

        <div ref={exportTableArea}>{renderResultTables(activeResultTab)}</div>
      </main>
    </div>{/* /app-body */}
  </div>{/* /view-results */}

  {modelSettingsOpen && <ModelCalculationModal
    isOpen={modelSettingsOpen}
    consistent={modelSettingsConsistent}
    disconnectedConstructs={getDisconnectedConstructIds()}
    initialSettings={plsResults?.settings}
    spec={exportModelSpec()}
    dataGroups={activeDataset?.dataGroups || []}
    datasetHeaders={activeDataset?.variables?.map(v => v.name)}
    datasetRows={activeDataset?.rows}
    onConstruct={id => { setModelSettingsOpen(false); showConstructForPreflight(id); }}
    onDataset={() => { setModelSettingsOpen(false); showDatasetForPreflight(); }}
    onGroups={() => { setModelSettingsOpen(false); showGroupsForPreflight(); }}
    onClose={() => setModelSettingsOpen(false)}
    onRun={(settings) => { setModelSettingsOpen(false); void handleCalculate(modelSettingsConsistent, settings); }}
  />}

  <BootstrapModal
    isOpen={isBootstrapModalOpen}
    consistent={bootstrapConsistent}
    projectPath={activeStudy?.path || ''}
    spec={exportModelSpec()}
    modelId={effectiveModelId || undefined}
    diagramLayout={getModelCanvasState()}
    initialSettings={plsResults?.settings}
    dataGroups={activeDataset?.dataGroups || []}
    datasetHeaders={activeDataset?.variables?.map(v => v.name)}
    datasetRows={activeDataset?.rows}
    datasetName={activeDataset?.filename}
    onConstruct={id => { setIsBootstrapModalOpen(false); showConstructForPreflight(id); }}
    onDataset={() => { setIsBootstrapModalOpen(false); showDatasetForPreflight(); }}
    onGroups={() => { setIsBootstrapModalOpen(false); showGroupsForPreflight(); }}
    onComplete={(results) => {
      setIsBootstrapModalOpen(false);
      setPlsResults(results);
      plsResultsRef.current = results;
      setCanvasResults(results);
      const calculatedSnapshot = { spec: exportModelSpec(), layout: getModelCanvasState() };
      setLastCalculatedModel(calculatedSnapshot);
      lastCalculatedModelRef.current = calculatedSnapshot;
      setIsModelOutdated(false);
      setHasCalculatedOnce(true);
      hasCalculatedOnceRef.current = true;
      if (effectiveModelId) setModelResultCache(effectiveModelId, results);
      setActiveCalculation(bootstrapConsistent ? '_saved_consistent_pls' : 'pls');
      void refreshSavedCalculations();
      setActiveResultTab('bootstrap_paths');
      const viewSlider = document.getElementById('main-view-slider');
      if (viewSlider) {
        (viewSlider as HTMLElement).style.display = 'flex';
      }
      switchView('results');
      setValidationSuccessToast('Bootstrapping complete! Results updated.');
      setTimeout(() => setValidationSuccessToast(null), 3500);
    }}
    onClose={() => setIsBootstrapModalOpen(false)}
  />

  {showPathTemplate && family === 'Path Analysis' && <PathTemplateModal
    columns={activeDataset?.variables?.map(v => v.name) || []}
    onClose={() => setShowPathTemplate(false)}
    onBuild={layout => {
      if (getModelCanvasState()?.nodes?.length) throw new Error('Path templates require an empty model canvas.');
      loadModelCanvasState(layout);
      fitToScreen();
      setShowPathTemplate(false);
      window.dispatchEvent(new CustomEvent('canvas-changed'));
    }}
  />}

  {isAnalysisModalOpen && <AnalysisModal
    isOpen={isAnalysisModalOpen}
    analysisType={analysisModalType}
    initialSettings={plsResults?.settings}
    comparisonModels={isCbsem ? models.filter(model => model.studyId === effectiveStudyId && model.id !== effectiveModelId && model.type?.toLowerCase().replace(/[^a-z]/g, '') === 'cbsem') : []}
    diagramLayout={isStandaloneFamily ? getModelCanvasState() : undefined}
    consistent={false}
    projectPath={activeStudy?.path || ''}
    modelId={effectiveModelId || undefined}
    datasetId={activeDataset?.id || undefined}
    spec={exportModelSpec()}
    dataGroups={activeDataset?.dataGroups || []}
    datasetHeaders={activeDataset?.variables?.map(v => v.name)}
    datasetRows={activeDataset?.rows}
    onConstruct={id => { setIsAnalysisModalOpen(false); showConstructForPreflight(id); }}
    onDataset={() => { setIsAnalysisModalOpen(false); showDatasetForPreflight(); }}
    onGroups={() => { setIsAnalysisModalOpen(false); showGroupsForPreflight(); }}
    onComplete={(type, results) => {
      setIsAnalysisModalOpen(false);
      setAnalysisResultsMap(previous => ({ ...previous, [type]: results }));
      setAvailableAnalyses(previous => Array.from(new Set([...previous, type])));
      setAnalysisStale(previous => ({ ...previous, [type]: false }));
      setLatestAnalysis({ id: type, revision: Date.now() });
      setActiveCalculation(type);
      setActiveResultTab(`analysis_${type}`);
      void refreshSavedCalculations();
      switchView('results');
      setValidationSuccessToast('Calculation completed successfully!');
      setTimeout(() => setValidationSuccessToast(null), 3500);
    }}
    onClose={() => setIsAnalysisModalOpen(false)}
  />}

  <PermutationDialog
    isOpen={isPermutationModalOpen}
    consistent={permutationConsistent}
    onClose={() => setIsPermutationModalOpen(false)}
    projectPath={activeStudy?.path || undefined}
    modelId={effectiveModelId || undefined}
    datasetId={activeDataset?.id || undefined}
    spec={exportModelSpec()}
    columns={activeDataset?.variables?.map(v => v.name) || []}
    rows={activeDataset?.rows || []}
    dataGroups={activeDataset?.dataGroups || []}
    initialSettings={plsResults?.settings}
    onComplete={(report) => {
      setIsPermutationModalOpen(false);
      const mgaResults = createMgaPlsResults(report);
      setActiveCalculation(permutationConsistent ? '_saved_consistent_permutation' : '_saved_permutation');
      setPlsResults(mgaResults);
      plsResultsRef.current = mgaResults;
      if (effectiveModelId) {
        setModelResultCache(effectiveModelId, mgaResults);
      }
      setCanvasResults(getMgaCanvasResultForMode(mgaResults, mgaCanvasMode));
      if (activeStudy?.path) {
        void api.saveProjectResults({
          projectPath: activeStudy.path,
          modelId: effectiveModelId || undefined,
          datasetId: activeDataset?.id,
          algorithm: 'pls',
          analysisType: permutationConsistent ? '_saved_consistent_permutation' : '_saved_permutation',
          results: mgaResults,
          spec: exportModelSpec(),
          diagramLayout: getModelCanvasState(),
        }).then(response => {
          if (response.error) setSaveToast(`Could not save results: ${response.error}`);
          else void refreshSavedCalculations();
        });
      }
      const calculatedSnapshot = { spec: exportModelSpec(), layout: getModelCanvasState() };
      setLastCalculatedModel(calculatedSnapshot);
      lastCalculatedModelRef.current = calculatedSnapshot;
      setIsModelOutdated(false);
      setHasCalculatedOnce(true);
      hasCalculatedOnceRef.current = true;
      setActiveResultTab('path_coefficients__permutation_test');
      const viewSlider = document.getElementById('main-view-slider');
      if (viewSlider) {
        (viewSlider as HTMLElement).style.display = 'flex';
      }
      switchView('results');
    }}
  />

  <MgaDialog
    isOpen={isMgaModalOpen}
    consistent={mgaConsistent}
    onClose={() => setIsMgaModalOpen(false)}
    projectPath={activeStudy?.path || undefined}
    modelId={effectiveModelId || undefined}
    datasetId={activeDataset?.id || undefined}
    spec={exportModelSpec()}
    columns={activeDataset?.variables?.map(v => v.name) || []}
    rows={activeDataset?.rows || []}
    dataGroups={activeDataset?.dataGroups || []}
    initialSettings={plsResults?.settings}
    onComplete={(report) => {
      setIsMgaModalOpen(false);
      const mgaResults = createMgaPlsResults(report);
      setActiveCalculation(mgaConsistent ? '_saved_consistent_mga' : '_saved_mga');
      setPlsResults(mgaResults);
      plsResultsRef.current = mgaResults;
      if (effectiveModelId) {
        setModelResultCache(effectiveModelId, mgaResults);
      }
      setCanvasResults(getMgaCanvasResultForMode(mgaResults, mgaCanvasMode));
      if (activeStudy?.path) {
        void api.saveProjectResults({
          projectPath: activeStudy.path,
          modelId: effectiveModelId || undefined,
          datasetId: activeDataset?.id,
          algorithm: 'pls',
          analysisType: mgaConsistent ? '_saved_consistent_mga' : '_saved_mga',
          results: mgaResults,
          spec: exportModelSpec(),
          diagramLayout: getModelCanvasState(),
        }).then(response => {
          if (response.error) setSaveToast(`Could not save results: ${response.error}`);
          else void refreshSavedCalculations();
        });
      }
      const calculatedSnapshot = { spec: exportModelSpec(), layout: getModelCanvasState() };
      setLastCalculatedModel(calculatedSnapshot);
      lastCalculatedModelRef.current = calculatedSnapshot;
      setIsModelOutdated(false);
      setHasCalculatedOnce(true);
      hasCalculatedOnceRef.current = true;
      setActiveResultTab('path_coefficients__bootstrap_mga');
      const viewSlider = document.getElementById('main-view-slider');
      if (viewSlider) {
        (viewSlider as HTMLElement).style.display = 'flex';
      }
      switchView('results');
    }}
  />

  <RedundancyWizardModal
    isOpen={isRedundancyWizardOpen}
    onClose={() => setIsRedundancyWizardOpen(false)}
    targetConstructId={wizardTargetConstructId}
    nodes={getModelCanvasState()?.nodes || []}
    dataset={activeDataset}
    projectPath={activeStudy?.path || ''}
    onModelsCreated={handleRedundancyModelsCreated}
  />

  <DiagramExportModal
    isOpen={isExportModalOpen}
    onClose={() => setIsExportModalOpen(false)}
    svgElement={typeof document !== 'undefined' ? (document.getElementById('model-svg') as unknown as SVGSVGElement) : null}
    modelName={activeModel?.name || 'model_diagram'}
  />

  {reportExportConfig && <ReportExportModal
          isOpen
          onClose={() => setReportExportConfig(null)}
          config={reportExportConfig}
          onSuccessToast={(msg) => {
      setValidationSuccessToast(msg);
      setTimeout(() => setValidationSuccessToast(null), 3000);
    }}
  />}

  {/* ─── Validation Error Modal ─── */}
  {validationModal && (
    <div style={{
      position: 'fixed',
      inset: 0,
      backgroundColor: 'rgba(15, 23, 42, 0.65)',
      backdropFilter: 'blur(4px)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      zIndex: 9999,
    }}>
      <div style={{
        backgroundColor: '#ffffff',
        borderRadius: '12px',
        width: '480px',
        maxWidth: '90vw',
        boxShadow: '0 20px 25px -5px rgba(0, 0, 0, 0.1), 0 10px 10px -5px rgba(0, 0, 0, 0.04)',
        overflow: 'hidden',
        border: '1px solid #e2e8f0',
      }}>
        <div style={{
          padding: '18px 20px',
          borderBottom: '1px solid #f1f5f9',
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
          backgroundColor: '#fff1f2',
        }}>
          <div style={{
            width: '36px',
            height: '36px',
            borderRadius: '8px',
            backgroundColor: '#ffe4e6',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: '#e11d48',
            flexShrink: 0,
          }}>
            <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="2">
              <circle cx="12" cy="12" r="10" />
              <line x1="12" y1="8" x2="12" y2="12" />
              <line x1="12" y1="16" x2="12.01" y2="16" />
            </svg>
          </div>
          <div>
            <h3 style={{ margin: 0, fontSize: '16px', fontWeight: 600, color: '#9f1239' }}>Model Validation Issues</h3>
            <p style={{ margin: '2px 0 0', fontSize: '12px', color: '#be123c' }}>Please fix the following issues before running analysis:</p>
          </div>
        </div>
        
        <div style={{ padding: '16px 20px', maxHeight: '340px', overflowY: 'auto' }}>
          {validationModal.errors && validationModal.errors.length > 0 && (
            <div style={{ marginBottom: '14px' }}>
              <div style={{ fontSize: '11px', fontWeight: 700, textTransform: 'uppercase', color: '#e11d48', marginBottom: '8px', letterSpacing: '0.05em' }}>
                Errors ({validationModal.errors.length})
              </div>
              <ul style={{ margin: 0, paddingLeft: '18px', display: 'flex', flexDirection: 'column', gap: '6px' }}>
                {validationModal.errors.map((err, idx) => (
                  <li key={idx} style={{ fontSize: '13px', color: '#334155', lineHeight: '1.4' }}>
                    {err}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {validationModal.warnings && validationModal.warnings.length > 0 && (
            <div>
              <div style={{ fontSize: '11px', fontWeight: 700, textTransform: 'uppercase', color: '#d97706', marginBottom: '8px', letterSpacing: '0.05em' }}>
                Warnings ({validationModal.warnings.length})
              </div>
              <ul style={{ margin: 0, paddingLeft: '18px', display: 'flex', flexDirection: 'column', gap: '6px' }}>
                {validationModal.warnings.map((warn, idx) => (
                  <li key={idx} style={{ fontSize: '13px', color: '#64748b', lineHeight: '1.4' }}>
                    {warn}
                  </li>
                ))}
              </ul>
            </div>
          )}
        </div>

        <div style={{
          padding: '12px 20px',
          backgroundColor: '#f8fafc',
          borderTop: '1px solid #f1f5f9',
          display: 'flex',
          justifyContent: 'flex-end',
        }}>
          <button
            type="button"
            onClick={() => setValidationModal(null)}
            style={{
              padding: '8px 16px',
              backgroundColor: '#0f172a',
              color: '#ffffff',
              border: 'none',
              borderRadius: '6px',
              fontSize: '13px',
              fontWeight: 500,
              cursor: 'pointer',
            }}
          >
            Back to Canvas
          </button>
        </div>
      </div>
    </div>
  )}

  {/* ─── Save Results Snapshot Modal ─── */}
  {isSnapshotModalOpen && (
    <div style={{
      position: 'fixed',
      inset: 0,
      backgroundColor: 'rgba(15, 23, 42, 0.65)',
      backdropFilter: 'blur(4px)',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      zIndex: 9999,
    }}>
      <div style={{
        backgroundColor: 'var(--color-bg-base)',
        color: 'var(--color-text-primary)',
        borderRadius: '12px',
        width: '420px',
        maxWidth: '92vw',
        boxShadow: '0 20px 25px -5px rgba(0, 0, 0, 0.2), 0 10px 10px -5px rgba(0, 0, 0, 0.08)',
        overflow: 'hidden',
        border: '1px solid var(--color-border-subtle)',
      }}>
        <div style={{
          padding: '16px 20px',
          borderBottom: '1px solid var(--color-border-subtle)',
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
        }}>
          <div style={{
            width: '32px',
            height: '32px',
            borderRadius: '8px',
            backgroundColor: 'var(--color-accent-subtle)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            color: 'var(--color-accent)',
            flexShrink: 0,
          }}>
            <History size={18} />
          </div>
          <div>
            <h3 style={{ margin: 0, fontSize: '15px', fontWeight: 600, color: 'var(--color-text-primary)' }}>Save Snapshot</h3>
          </div>
        </div>

        <div style={{ padding: '16px 20px', display: 'flex', flexDirection: 'column', gap: '14px' }}>
          <div>
            <label htmlFor="snapshot-study" style={{ display: 'block', fontSize: '12px', fontWeight: 600, color: 'var(--color-text-secondary)', marginBottom: '6px' }}>
              Study
            </label>
            <select
              id="snapshot-study"
              disabled={snapshotStudies.length === 0}
              value={snapshotTargetStudy?.id ?? ''}
              onChange={(e) => setSnapshotTargetStudyId(e.target.value)}
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '13px',
                borderRadius: '6px',
                border: '1px solid var(--color-border-default)',
                background: 'var(--color-bg-raised)',
                color: 'var(--color-text-primary)',
                outline: 'none',
                boxSizing: 'border-box'
              }}
            >
              {!snapshotTargetStudy && <option value="">{snapshotStudies.length ? 'Select a study' : 'No studies available'}</option>}
              {snapshotStudies.map(s => (
                <option key={s.id} value={s.id}>{s.name}</option>
              ))}
            </select>
          </div>

          <div>
            <label style={{ display: 'block', fontSize: '12px', fontWeight: 600, color: 'var(--color-text-secondary)', marginBottom: '6px' }}>
              Snapshot Name
            </label>
            <input
              type="text"
              value={snapshotName}
              onChange={(e) => setSnapshotName(e.target.value)}
              placeholder="e.g. Model Run 1 - Final Baseline"
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '13px',
                borderRadius: '6px',
                border: '1px solid var(--color-border-default)',
                background: 'var(--color-bg-raised)',
                color: 'var(--color-text-primary)',
                outline: 'none',
                boxSizing: 'border-box'
              }}
              autoFocus
            />
          </div>
        </div>

        <div style={{
          padding: '12px 20px',
          backgroundColor: 'var(--color-bg-raised)',
          borderTop: '1px solid var(--color-border-subtle)',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          gap: '10px',
        }}>
          <span style={{ fontSize: '11px', color: 'var(--color-text-muted)' }}>
            Workspace: {activeWorkspace?.name || 'Default Workspace'}
          </span>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <button
              type="button"
              onClick={() => setIsSnapshotModalOpen(false)}
              disabled={isSavingSnapshot}
              style={{
                padding: '6px 12px',
                backgroundColor: 'transparent',
                color: 'var(--color-text-primary)',
                border: '1px solid var(--color-border-default)',
                borderRadius: '6px',
                fontSize: '12px',
                fontWeight: 500,
                cursor: 'pointer',
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleSaveSnapshot}
              disabled={isSavingSnapshot || !snapshotName.trim() || !snapshotTargetStudy}
              style={{
                padding: '6px 14px',
                backgroundColor: 'var(--color-accent)',
                color: '#ffffff',
                border: 'none',
                borderRadius: '6px',
                fontSize: '12px',
                fontWeight: 500,
                cursor: isSavingSnapshot || !snapshotName.trim() || !snapshotTargetStudy ? 'not-allowed' : 'pointer',
                opacity: isSavingSnapshot || !snapshotName.trim() || !snapshotTargetStudy ? 0.6 : 1,
              }}
            >
              {isSavingSnapshot ? 'Saving...' : 'Save'}
            </button>
          </div>
        </div>
      </div>
    </div>
  )}

  {/* ─── Toast Notifications ─── */}
  {saveToast && (
    <div style={{
      position: 'fixed',
      bottom: '24px',
      right: '24px',
      backgroundColor: '#0f172a',
      color: '#ffffff',
      padding: '10px 18px',
      borderRadius: '8px',
      fontSize: '13px',
      fontWeight: 500,
      boxShadow: '0 10px 15px -3px rgba(0,0,0,0.1)',
      display: 'flex',
      alignItems: 'center',
      gap: '8px',
      zIndex: 9999,
    }}>
      <span style={{ color: '#10b981' }}>✓</span> {saveToast}
    </div>
  )}
  {validationSuccessToast && (
    <div style={{
      position: 'fixed',
      bottom: '24px',
      right: '24px',
      backgroundColor: '#065f46',
      color: '#ffffff',
      padding: '10px 18px',
      borderRadius: '8px',
      fontSize: '13px',
      fontWeight: 500,
      boxShadow: '0 10px 15px -3px rgba(0,0,0,0.1)',
      display: 'flex',
      alignItems: 'center',
      gap: '8px',
      zIndex: 9999,
    }}>
      <span style={{ color: '#34d399' }}>✓</span> {validationSuccessToast}
    </div>
  )}

    </div>
    </div>
  );
};

export default ModelEditor;
