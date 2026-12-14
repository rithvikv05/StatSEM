# Results table inventory

## Extended model report crosswalk

The attached SmartPLS 4 bootstrapping report includes 27 populated tables and four groups of histograms. StatSEM presents the populated outputs under the sections below. Bootstrap intervals appear as grouped columns beside the corresponding summary. The four runs of settings are combined into two StatSEM views.

| Reference table or section | StatSEM Results location | Coverage |
| --- | --- | --- |
| t1–t3 Path coefficients | Bootstrap inference → Structural paths | Estimate, resample mean, standard error, italic t and p, percentile and bias-corrected bounds |
| t4–t6 Total indirect effects | Bootstrap inference → Combined indirect effects | Inference for the combined indirect effect between each pair |
| t7–t9 Specific indirect effects | Bootstrap inference → Indirect effects by route | One row per estimated mediation route, including core bootstrap runs |
| t10–t12 Total effects | Bootstrap inference → Overall effects | Inference for direct and indirect effects combined |
| t13–t15 Outer loadings | Bootstrap inference → Indicator loadings | Inference for the loading of each assigned indicator |
| t16–t18 Outer weights | Bootstrap inference → Indicator weights | Inference for the weight of each assigned indicator |
| t19 Data file | Run details | Dataset name when recorded, case count, missing-data handling, weight variable |
| t20 PLS-SEM settings | Run details | Weighting scheme, input metric, initial weights, iteration limit and tolerance |
| t21 Bootstrap settings | Run details | Saved resampling settings, completion and failure counts, retained draws, timings |
| t22 Construct weighting mode | Model and inputs → Indicator assignments | Construct, indicator, measurement direction and weighting mode |
| t23 Inner model | Model and inputs → Structural specification | Predictor and outcome list, including estimated generated terms |
| t24 Outer model | Model and inputs → Indicator assignments | List of construct–indicator associations |
| t25 Indicator data | Model and inputs → Model input values | Case-level data used in estimation after missing-data handling |
| t26 Indicator descriptives | Model and inputs → Model input summary | N, location, dispersion, adjusted skewness and kurtosis, Cramér–von Mises statistic and approximate p value |
| t27 Standardized indicator data | Model and inputs → Standardized input values | Population scaling from the estimator, with case IDs |
| Path diagram | Model and Results canvases | Existing model overlay remains the diagram view |
| Path coefficients, indirect effects, total effects and weight histograms | Bootstrap inference → Resample distributions | Select a parameter to view its histogram and frequencies. Export all includes every distribution's bins. |
| Execution log | Run details | Saved settings, convergence, diagnostics, case and resample counts, elapsed resampling time |
| Conditional direct and indirect effects | Moderation and mediation | Available when the fitted model has the matching terms |
| R², adjusted R² and f² | Structural relationships and Bootstrap inference → Explained variance | Point results and the estimates produced by a Complete bootstrap |
| AVE, composite reliability, ρA, Cronbach’s α and HTMT | Measurement quality and Bootstrap inference → Reliability and validity | Point results and the applicable estimates produced by a Complete bootstrap |
| Latent variable correlations | Model and inputs → Construct associations and Bootstrap inference → Construct correlations | Point estimates and Complete bootstrap intervals |
| Inner and outer VIF | Model diagnostics and Bootstrap inference → Collinearity estimates | Point estimates and Complete bootstrap intervals |
| Individual samples | Bootstrap inference → Resample estimates | Available when individual resample estimates are retained in the bootstrap setup |
| SRMR, d_ULS and d_G | Model diagnostics → Model fit | Observed saturated and estimated discrepancies. Exact-fit resampling was omitted in the reference export and is outside this output comparison. |
| Intercepts and congruence coefficient | Omitted in supplied report | No reference values to verify. This audit adds no PLS intercept or congruence table. |
| Citation | StatSEM report branding | The reference software’s own APA and BibTeX citation is specific to that product. |

The Cramér–von Mises result uses a normal fit with sample SD and the Stephens calibration, as documented by [nortest](https://search.r-project.org/CRAN/refmans/nortest/help/cvm.test.html). The supplied report's statistic is consistent with population scaling, so the values can differ. The population SD in the descriptive column and the adjusted skewness and kurtosis matched the report's first indicator at the printed precision. StatSEM exposes the approximation's upper bound when the tail exceeds its calibrated range.

## Verification

- Rebuilt the 344-case extended model from the source data and mapped its copula and quadratic terms. The six estimate families matched the reference row counts: 26 paths, 32 combined indirect effects, 65 specific indirect effects, 56 overall effects, 42 indicator loadings and 42 indicator weights.
- Checked 60 rendered tables across 50 result sections at 640 and 1,240 pixels. The checks covered row counts, numeric alignment, typography, horizontal overflow, pagination and table extraction.
- Verified that HTML preserves interval groups and that both case-level input tables export all 344 rows. PDF tests verify the fitted column bounds and Unicode mappings for the path arrow and β.

## Render sites

Each row identifies a table render site. Conditional branches and repeated analyses can produce several runtime tables from one site.

| Source | Line | Context |
| --- | ---: | --- |
| frontend/src/mga/MgaResultView.tsx | 537 | <table className="scientific-table"> |
| frontend/src/mga/MgaResultView.tsx | 556 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/MicomPanel.tsx | 190 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/MicomPanel.tsx | 248 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/MicomPanel.tsx | 286 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/MicomPanel.tsx | 339 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/MicomPanel.tsx | 381 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/PermutationResultView.tsx | 119 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/mga/PermutationResultView.tsx | 320 | {activeTab === 'group_info' && ( |
| frontend/src/components/ModerationDetails.tsx | 31 | {slopes.length > 0 && <><p className="moderation-note">Conditional direct effects (simple slopes). The plot uses construct-score units, with othe |
| frontend/src/components/ModerationDetails.tsx | 51 | <table className="scientific-table"><thead><tr><th>Path</th><th>Moderator</th><th>Level</th><th>Indirect effect</th><th>Standard error</th><th>p  |
| frontend/src/components/RunDetails.tsx | 80 | return <table className="scientific-table"><thead><tr><th>Run detail</th><th>Value</th></tr></thead><tbody>{rows.map(([label, value], index) => < |
| frontend/src/components/SpecificIndirectResults.tsx | 34 | <table className="scientific-table"> |
| frontend/src/components/StandaloneAnalysisResults.tsx | 51 | {rows.length ? <div className="scientific-table-wrap" tabIndex={0} role="region" aria-label={title}><table className="scientific-table"> |
| frontend/src/components/StandaloneAnalysisResults.tsx | 283 | return <table className="scientific-table"><thead><tr><th>Run detail</th><th>Value</th></tr></thead><tbody>{rows.filter(([, value]) => value != n |
| frontend/src/components/CollinearityResults.tsx | 14 | return <table className="scientific-table"> |
| frontend/src/components/AdvancedResultPanels.tsx | 126 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 202 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 257 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 369 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 587 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 860 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse', fontSize: 12 }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 946 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1040 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1083 | <table className="results-table"><thead><tr><th>Scope</th><th>Benchmark</th><th>PLS loss</th><th>Benchmark loss</th><th>Difference</th><th>p-valu |
| frontend/src/components/AdvancedResultPanels.tsx | 1181 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1301 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1503 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1651 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1784 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1827 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1905 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1948 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 1996 | if (activeTab === 'pca') { |
| frontend/src/components/AdvancedResultPanels.tsx | 1997 | if (activeTab === 'pca') { |
| frontend/src/components/AdvancedResultPanels.tsx | 2016 | <table className="results-table"><thead><tr><th>Path</th><th>{group1} β</th><th>{group2} β</th><th>Difference</th><th>Bootstrap p</th><th>Permuta |
| frontend/src/components/AdvancedResultPanels.tsx | 2085 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 2124 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 2223 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 2383 | <table className="scientific-table"> |
| frontend/src/components/AdvancedResultPanels.tsx | 2467 | <table className="scientific-table" style={{ marginBottom: 16 }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 2561 | <table className="scientific-table"> |
| frontend/src/components/AdvancedResultPanels.tsx | 2630 | <table className="scientific-table"> |
| frontend/src/components/AdvancedResultPanels.tsx | 2706 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/AdvancedResultPanels.tsx | 2757 | <table className="results-table" style={{ width: '100%', borderCollapse: 'collapse' }}> |
| frontend/src/components/ModelFitResults.tsx | 20 | <table className="scientific-table"> |
| frontend/src/components/HypothesisTestingPanel.tsx | 88 | <table className="scientific-table" data-report-title="Hypotheses"> |
| frontend/src/components/BootstrapInference.tsx | 115 | <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/components/BootstrapInference.tsx | 156 | <table className="scientific-table"> |
| frontend/src/components/BootstrapInference.tsx | 223 | <table className="scientific-table"> |
| frontend/src/components/ModelDataResults.tsx | 50 | return <table className="scientific-table scientific-table--sticky-first"> |
| frontend/src/pages/SnapshotView.tsx | 1669 | ) : currentTabId === 'path_coefficients' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1705 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 1750 | ) : currentTabId === 'total_indirect_effects' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1787 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 1822 | ) : currentTabId === 'total_effects' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1860 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 1899 | ) : currentTabId === 'outer_loadings' ? ( |
| frontend/src/pages/SnapshotView.tsx | 1932 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 1984 | ) : currentTabId === 'outer_weights' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2015 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 2051 | ) : currentTabId === 'r_squared' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2070 | ) : currentTabId === 'construct_reliability' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2097 | ) : currentTabId === 'htmt' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2131 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 2187 | ) : currentTabId === 'fornell_larcker' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2207 | </table> : <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 2216 | ) : currentTabId === 'f_squared' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2254 | <table className="scientific-table"> |
| frontend/src/pages/SnapshotView.tsx | 2310 | ) : currentTabId === 'convergent_validity_redundancy' ? ( |
| frontend/src/pages/SnapshotView.tsx | 2386 | ) : currentTabId === 'construct_scores' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2174 | ) : currentTabId === 'path_coefficients' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2207 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2246 | ) : currentTabId === 'total_indirect_effects' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2280 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2309 | ) : currentTabId === 'total_effects' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2343 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2376 | ) : currentTabId === 'outer_loadings' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2409 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2461 | ) : currentTabId === 'outer_weights' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2492 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2528 | ) : currentTabId === 'r_squared' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2575 | ) : currentTabId === 'f_squared' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2610 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2656 | )) : currentTabId === 'reliability' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2710 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2747 | <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2806 | {currentTabId === 'discriminant_fornell' && <div style={{ overflowX: 'auto' }}> |
| frontend/src/pages/ModelEditor.tsx | 2837 | </table> : <table className="scientific-table"> |
| frontend/src/pages/ModelEditor.tsx | 2855 | ) : currentTabId === 'convergent_validity_redundancy' ? ( |
| frontend/src/pages/ModelEditor.tsx | 2941 | ) : currentTabId === 'construct_scores' ? ( |
