export const modelFamilies = ['PLS-SEM', 'CB-SEM', 'GSCA', 'Regression', 'Path Analysis'] as const;
export type ModelFamily = typeof modelFamilies[number];

export function modelFamily(type?: string): ModelFamily {
  switch (type?.toLowerCase().replace(/[^a-z]/g, '')) {
    case 'cb': case 'cbsem': return 'CB-SEM';
    case 'gsca': return 'GSCA';
    case 'regression': return 'Regression';
    case 'pathanalysis': case 'process': return 'Path Analysis';
    default: return 'PLS-SEM';
  }
}

export const structuralAnalysisTitles = {
  linear_regression: 'Linear regression',
  regression_bootstrap: 'Regression bootstrapping',
  logistic_regression: 'Logistic regression',
  regression_nca: 'Necessary condition analysis',
  regression_nca_permutation: 'NCA permutation',
  path_analysis: 'Path analysis',
  path_bootstrap: 'Path analysis bootstrapping',
  gsca: 'GSCA',
  gsca_bootstrap: 'GSCA bootstrapping',
};

export type StructuralAnalysis = keyof typeof structuralAnalysisTitles;

export const isStructuralAnalysis = (id: string): id is StructuralAnalysis =>
  Object.hasOwn(structuralAnalysisTitles, id);

export const familyAnalyses: Partial<Record<ModelFamily, StructuralAnalysis[]>> = {
  Regression: ['linear_regression', 'regression_bootstrap', 'logistic_regression', 'regression_nca', 'regression_nca_permutation'],
  'Path Analysis': ['path_analysis', 'path_bootstrap'],
  GSCA: ['gsca', 'gsca_bootstrap'],
};
