import React, { useState } from 'react';
import type { ModelSpec } from '../utils/api';
import type { DataGroup } from '../mga/types';
import { PlsSetupTab, DataSetupTab, CalculationTabSlider, type PlsSetupSettings, type DataSetupSettings } from './CalculationCommonTabs';
import { CalculationPreflight } from './CalculationPreflight';
import { inspectCalculation } from '../utils/calculation-preflight';

export type ModelCalculationSettings = {
  inner_weighting: 'path' | 'factor' | 'centroid';
  missing_treatment: 'mean' | 'listwise' | 'none' | 'pairwise';
  max_iter: number;
  tolerance: number;
  initial_weights?: 'equal' | 'individual';
  individual_initial_weights?: Record<string, number> | null;
  result_type?: 'standardized' | 'unstandardized' | 'mean_centered';
  selected_data_group_id?: string | null;
  data_filter?: { column: string; value: string | number | boolean } | null;
  weight_column?: string | null;
};

const defaultModelSettings: ModelCalculationSettings = {
  inner_weighting: 'path',
  missing_treatment: 'mean',
  max_iter: 300,
  tolerance: 1e-7,
  initial_weights: 'equal',
  result_type: 'standardized',
};

export function ModelCalculationModal({
  isOpen,
  consistent,
  initialSettings,
  spec,
  dataGroups = [],
  datasetHeaders = [],
  datasetRows = [],
  disconnectedConstructs = [],
  onClose,
  onConstruct,
  onDataset,
  onGroups,
  onRun,
  submitLabel = 'Run model',
}: {
  isOpen: boolean;
  consistent: boolean;
  initialSettings?: Partial<ModelCalculationSettings>;
  spec?: ModelSpec;
  dataGroups?: DataGroup[];
  datasetHeaders?: string[];
  datasetRows?: unknown[][];
  disconnectedConstructs?: string[];
  onClose: () => void;
  onConstruct?: (id: string) => void;
  onDataset?: () => void;
  onGroups?: () => void;
  onRun: (settings: ModelCalculationSettings) => void;
  submitLabel?: string;
}) {
  const [activeTab, setActiveTab] = useState<'pls' | 'data'>('pls');
  const [settings, setSettings] = useState<ModelCalculationSettings>(() => ({
    ...defaultModelSettings,
    ...initialSettings,
  }));

  const indicators = React.useMemo(() => {
    return Array.from(new Set((spec?.constructs || []).flatMap(c => c.indicators))).map(id => {
      const match = spec?.indicators?.find(i => i.id === id);
      return { id, label: match?.column || id };
    });
  }, [spec]);
  const preflight = React.useMemo(() => isOpen ? inspectCalculation(spec, datasetHeaders, datasetRows, dataGroups, {
    missing: settings.missing_treatment,
    selectedGroupId: settings.selected_data_group_id,
    filter: settings.data_filter,
    weightColumn: settings.weight_column,
  }) : null, [isOpen, spec, datasetHeaders, datasetRows, dataGroups, settings.missing_treatment, settings.selected_data_group_id, settings.data_filter, settings.weight_column]);

  if (!isOpen) return null;

  const validWeights =
    settings.initial_weights !== 'individual' ||
    (spec?.constructs || []).every(c =>
      c.indicators.every(id => Number.isFinite(settings.individual_initial_weights?.[id])) &&
      c.indicators.some(id => settings.individual_initial_weights?.[id] !== 0)
    );

  const valid =
    validWeights &&
    Number.isInteger(settings.max_iter) &&
    settings.max_iter >= 1 &&
    settings.max_iter <= 5000 &&
    settings.tolerance > 0 &&
    settings.tolerance <= 0.01;
  const issues = [...(preflight?.issues ?? [])];
  for (const construct of spec?.constructs ?? []) {
    if (disconnectedConstructs.includes(construct.id)) {
      issues.push({ message: `Connect construct “${construct.name}” to the model.`, constructId: construct.id });
    }
  }
  if (!valid) issues.push({ message: validWeights ? 'Review the iteration limit and tolerance.' : 'Provide finite initial weights with at least one nonzero weight per construct.', action: 'settings' });

  const plsValues: PlsSetupSettings = {
    inner_weighting: settings.inner_weighting,
    result_type: settings.result_type || 'standardized',
    initial_weights: settings.initial_weights === 'individual' ? 'individual' : 'equal',
    individual_initial_weights: settings.individual_initial_weights,
    max_iter: settings.max_iter,
    tolerance: settings.tolerance,
  };

  const dataValues: DataSetupSettings = {
    missing_treatment: settings.missing_treatment === 'listwise' ? 'casewise' : settings.missing_treatment,
    selected_data_group_id: settings.selected_data_group_id,
    data_filter: settings.data_filter,
    weight_column: settings.weight_column,
  };

  const handlePlsChange = (next: PlsSetupSettings) => {
    setSettings(prev => ({
      ...prev,
      inner_weighting: next.inner_weighting,
      result_type: next.result_type,
      initial_weights: next.initial_weights,
      individual_initial_weights: next.individual_initial_weights,
      max_iter: next.max_iter,
      tolerance: next.tolerance,
    }));
  };

  const handleDataChange = (next: DataSetupSettings) => {
    // Map 'casewise' to 'listwise' for backend compatibility
    const missingTreatment = next.missing_treatment === 'casewise'
      ? 'listwise'
      : (next.missing_treatment as ModelCalculationSettings['missing_treatment']);

    // If a DataGroup was chosen, derive data_filter if it has a simple single term
    let dataFilter = next.data_filter;
    if (next.selected_data_group_id) {
      const group = dataGroups.find(g => g.id === next.selected_data_group_id);
      if (group && group.terms && group.terms.length === 1 && group.terms[0].operator === 'is equal to') {
        dataFilter = { column: group.terms[0].column, value: group.terms[0].value1 };
      }
    } else {
      dataFilter = null;
    }

    setSettings(prev => ({
      ...prev,
      missing_treatment: missingTreatment,
      selected_data_group_id: next.selected_data_group_id,
      data_filter: dataFilter,
      weight_column: next.weight_column,
    }));
  };

  return (
    <div className="modal-overlay active calculation-overlay" role="presentation">
      <div className="modal calculation-dialog" role="dialog" aria-modal="true" aria-labelledby="model-calculation-title" style={{ maxWidth: 540, width: '92vw' }}>
        <div className="modal__header">
          <h2 className="modal__title" id="model-calculation-title" style={{ margin: 0, fontSize: '18px', fontWeight: 600 }}>
            {consistent ? 'Consistent PLS-SEM (PLSc)' : 'PLS-SEM model fit'}
          </h2>
          <button className="calculation-close" aria-label="Close" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="modal__body">
          <CalculationTabSlider
            tabs={[
              { id: 'pls', label: 'PLS setup' },
              { id: 'data', label: 'Data setup' },
            ]}
            activeTab={activeTab}
            onChange={t => setActiveTab(t as any)}
          />

          {activeTab === 'pls' && (
            <PlsSetupTab
              settings={plsValues}
              onChange={handlePlsChange}
              indicators={indicators}
            />
          )}

          {activeTab === 'data' && (
            <DataSetupTab
              settings={dataValues}
              onChange={handleDataChange}
              dataGroups={dataGroups}
              datasetHeaders={datasetHeaders}
            />
          )}
        </div>

        <CalculationPreflight estimator={consistent ? 'Consistent PLS-SEM' : 'PLS-SEM'}
          summary={preflight?.summary ?? ''} issues={issues} onSettings={() => setActiveTab('pls')}
          onData={datasetHeaders.length ? () => setActiveTab('data') : onDataset} onConstruct={onConstruct} onGroups={onGroups} />
        <div className="modal__footer">
          <button className="modal__btn-cancel" onClick={onClose}>
            Cancel
          </button>
          <button className="modal__btn-create" disabled={issues.some(issue => issue.severity !== 'warning')} onClick={() => onRun(settings)}>
            {submitLabel}
          </button>
        </div>
      </div>
    </div>
  );
}
