import React from 'react';
import { familyAnalyses, structuralAnalysisTitles, type ModelFamily } from '../utils/model-families';

type CalculationItem = readonly [id: string, title: string];
type CalculationGroup = { label: string; items: CalculationItem[] };

const plsGroups: CalculationGroup[] = [
  {
    label: 'Fit the model',
    items: [
      ['pls', 'Run PLS-SEM'],
      ['consistent_pls', 'Run consistent PLS-SEM'],
    ],
  },
  {
    label: 'Test effects',
    items: [
      ['bootstrap', 'Run bootstrapping'],
      ['consistent_bootstrap', 'Run consistent bootstrapping'],
    ],
  },
  {
    label: 'Compare groups',
    items: [
      ['mga_bootstrap', 'Run bootstrap MGA'],
      ['mga_bootstrap_consistent', 'Run consistent bootstrap MGA'],
      ['permutation', 'Run permutation MGA'],
      ['permutation_consistent', 'Run consistent permutation MGA'],
    ],
  },
  { label: 'Evaluate prediction', items: [['predict', 'Run PLSpredict / CVPAT']] },
  { label: 'Check measurement', items: [['cta', 'Run confirmatory tetrad analysis (CTA)']] },
  { label: 'Explore components', items: [['pca', 'Run principal component analysis (PCA)']] },
  { label: 'Prioritize drivers', items: [['ipma', 'Run importance-performance map analysis (IPMA)']] },
  {
    label: 'Explore experimental methods',
    items: [
      ['ordinal_pls', 'Ordinal PLS (experimental)'],
      ['ordinal_bootstrap', 'Ordinal bootstrap (experimental)'],
      ['experimental_fimix', 'FIMIX prototype (experimental)'],
      ['experimental_pos', 'POS prototype (experimental)'],
    ],
  },
];

const cbsemGroups: CalculationGroup[] = [
  { label: 'Fit the model', items: [['cbsem', 'Run CB-SEM']] },
  { label: 'Test effects', items: [['cbsem_bootstrap', 'Run CB-SEM bootstrapping']] },
  {
    label: 'Compare models and groups',
    items: [
      ['cbsem_comparison', 'Compare CB-SEM models'],
      ['cbsem_mga', 'Run CB-SEM multigroup analysis'],
      ['cbsem_invariance', 'Assess measurement invariance'],
      ['cbsem_mga_comparison', 'Compare multigroup models'],
    ],
  },
  { label: 'Explore components', items: [['cbsem_pca', 'Run principal component analysis (PCA)']] },
];

function structuralGroups(family: ModelFamily): CalculationGroup[] {
  const analyses = familyAnalyses[family] ?? [];
  return [
    { label: 'Fit the model', items: analyses.filter(id => id === 'linear_regression' || id === 'logistic_regression' || id === 'path_analysis' || id === 'gsca') },
    { label: 'Test effects', items: analyses.filter(id => id.endsWith('_bootstrap')) },
    { label: 'Check necessary conditions', items: analyses.filter(id => id === 'regression_nca' || id === 'regression_nca_permutation') },
  ].map(({ label, items }) => ({ label, items: items.map(id => [id, structuralAnalysisTitles[id]]) }));
}

interface CalculationMenuProps {
  cbsem?: boolean;
  family?: ModelFamily;
  onSelect: (id: string) => void;
}

export const CalculationMenu: React.FC<CalculationMenuProps> = ({ onSelect, cbsem, family }) => {
  const groups = family && familyAnalyses[family]
    ? structuralGroups(family)
    : cbsem || family === 'CB-SEM' ? cbsemGroups : plsGroups;

  return (
    <div className="subheader__dropdown-menu calculation-menu">
      {groups.filter(group => group.items.length > 0).map(group => (
        <div key={group.label} className="calculation-menu__group">
          <div className="calculation-menu__heading">{group.label}</div>
          {group.items.map(([id, label]) => (
            <button key={id} type="button" className="subheader__dropdown-item" onClick={() => onSelect(id)}>
              {label}
            </button>
          ))}
        </div>
      ))}
    </div>
  );
};
