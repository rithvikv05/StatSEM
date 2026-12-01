# Results table source inventory

Each row identifies a table render site. Conditional branches and repeated analyses can produce several runtime tables from one site.

| Source | Line | Context |
| --- | ---: | --- |
| frontend/src/mga/MgaResultView.tsx | 537 | <TableExportBar payload={activeTable.exportPayload} /> |
| frontend/src/mga/MgaResultView.tsx | 556 | <TableExportBar payload={activeTable.exportPayload} /> |
| frontend/src/mga/MicomPanel.tsx | 190 |  |
| frontend/src/mga/MicomPanel.tsx | 248 |  |
| frontend/src/mga/MicomPanel.tsx | 286 |  |
| frontend/src/mga/MicomPanel.tsx | 339 |  |
| frontend/src/mga/MicomPanel.tsx | 381 |  |
| frontend/src/mga/PermutationResultView.tsx | 119 |  |
| frontend/src/mga/PermutationResultView.tsx | 320 | {activeTab === 'group_info' && ( |
| frontend/src/components/ModerationDetails.tsx | 31 | export const ModerationDetails: React.FC<{ data: ModerationData; results: ResultsData / null / undefined; section?: stri |
| frontend/src/components/ModerationDetails.tsx | 51 |  |
| frontend/src/components/RunDetails.tsx | 45 |  |
| frontend/src/components/SpecificIndirectResults.tsx | 34 | function summaryFor(path: IndirectPath) { return summary['specific_indirect:${path.path}']; } |
| frontend/src/components/StandaloneAnalysisResults.tsx | 51 | const AnalysisTable: React.FC<TableProps> = ({ title, headers, rows }) => ( |
| frontend/src/components/StandaloneAnalysisResults.tsx | 283 | export const AnalysisRunDetails: React.FC<{ id: string; data: any }> = ({ id, data }) => { |
| frontend/src/components/CollinearityResults.tsx | 14 | export const CollinearityResults: React.FC<{ results: any; section: 'inner' / 'outer'; constructName: (id: string) => st |
| frontend/src/components/AdvancedResultPanels.tsx | 126 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 202 | if (activeTab === 'blindfolding') { |
| frontend/src/components/AdvancedResultPanels.tsx | 257 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 369 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 587 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 860 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 946 | if (activeTab === 'ipma') { |
| frontend/src/components/AdvancedResultPanels.tsx | 1040 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1083 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1181 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1301 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1503 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1651 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1784 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1827 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1905 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1948 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 1996 | if (activeTab === 'pca') { |
| frontend/src/components/AdvancedResultPanels.tsx | 1997 | if (activeTab === 'pca') { |
| frontend/src/components/AdvancedResultPanels.tsx | 2016 | if (activeTab === 'mga') { |
| frontend/src/components/AdvancedResultPanels.tsx | 2085 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2124 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2223 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2383 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2467 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2561 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2630 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2706 |  |
| frontend/src/components/AdvancedResultPanels.tsx | 2757 | {activeTab.replace(/_/g, ' ').toUpperCase()} |
| frontend/src/components/ModelFitResults.tsx | 20 | export const ModelFitResults: React.FC<{ results: ResultsData / null / undefined }> = ({ results }) => { |
| frontend/src/components/HypothesisTestingPanel.tsx | 88 | <table className="scientific-table" data-report-title="Hypotheses"> |
| frontend/src/components/BootstrapInference.tsx | 35 | export const BootstrapInference: React.FC<{ |
| frontend/src/pages/SnapshotView.tsx | 1677 | ) : currentTabId === 'path_coefficients' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1713 |  |
| frontend/src/pages/SnapshotView.tsx | 1758 | ) : currentTabId === 'total_indirect_effects' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1795 |  |
| frontend/src/pages/SnapshotView.tsx | 1830 | ) : currentTabId === 'total_effects' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1868 |  |
| frontend/src/pages/SnapshotView.tsx | 1907 | ) : currentTabId === 'outer_loadings' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1940 |  |
| frontend/src/pages/SnapshotView.tsx | 1992 | ) : currentTabId === 'outer_weights' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2023 |  |
| frontend/src/pages/SnapshotView.tsx | 2059 | ) : currentTabId === 'r_squared' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2078 | ) : currentTabId === 'construct_reliability' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2105 | ) : currentTabId === 'htmt' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2139 |  |
| frontend/src/pages/SnapshotView.tsx | 2195 | ) : currentTabId === 'fornell_larcker' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2215 | ) : currentTabId === 'fornell_larcker' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2224 | ) : currentTabId === 'f_squared' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2262 |  |
| frontend/src/pages/SnapshotView.tsx | 2318 | ) : currentTabId === 'convergent_validity_redundancy' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2394 | ) : currentTabId === 'construct_scores' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2183 | ) : currentTabId === 'path_coefficients' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2216 |  |
| frontend/src/pages/ModelEditor.tsx | 2255 | ) : currentTabId === 'total_indirect_effects' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2289 |  |
| frontend/src/pages/ModelEditor.tsx | 2318 | ) : currentTabId === 'total_effects' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2352 |  |
| frontend/src/pages/ModelEditor.tsx | 2385 | ) : currentTabId === 'outer_loadings' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2418 |  |
| frontend/src/pages/ModelEditor.tsx | 2470 | ) : currentTabId === 'outer_weights' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2501 |  |
| frontend/src/pages/ModelEditor.tsx | 2537 | ) : currentTabId === 'r_squared' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2584 | ) : currentTabId === 'f_squared' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2619 |  |
| frontend/src/pages/ModelEditor.tsx | 2665 | )) : currentTabId === 'reliability' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2720 | {currentTabId !== 'discriminant_fornell' && <div style={{ border: '1px solid var(--color-border-subtle)', borderRadius:  |
| frontend/src/pages/ModelEditor.tsx | 2757 |  |
| frontend/src/pages/ModelEditor.tsx | 2817 | {currentTabId === 'discriminant_fornell' && <div style={{ border: '1px solid var(--color-border-subtle)', borderRadius:  |
| frontend/src/pages/ModelEditor.tsx | 2848 |  |
| frontend/src/pages/ModelEditor.tsx | 2866 | ) : currentTabId === 'convergent_validity_redundancy' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2952 | ) : currentTabId === 'construct_scores' ? ( |
