import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import React from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { createServer } from 'vite';

let server;
let components;
before(async () => {
  globalThis.localStorage = { getItem: () => null, setItem: () => {}, removeItem: () => {} };
  globalThis.window = { fetch: globalThis.fetch, localStorage: globalThis.localStorage, atob: globalThis.atob, btoa: globalThis.btoa };
  // The sidebar imports desktop file readers that cannot run in SSR.
  server = await createServer({
    server: {middlewareMode:true}, appType:'custom', logLevel:'error',
    plugins:[{name:'planner-test-sidebar',enforce:'pre',
      resolveId(id, importer) {
        if (id === '../components/AppSidebar' && importer?.endsWith('/PowerPlanner.tsx')) return '\0test-sidebar';
      },
      load(id) { if (id === '\0test-sidebar') return 'export default function Sidebar() {return null}'; },
    }],
  });
  components = Object.assign({}, ...await Promise.all([
    'ConnectionAppearance', 'NodeAppearance', 'ResultsNavigation', 'CalculationMenu', 'AnalysisModal', 'PowerAnalysisSelect', 'ModelFitResults', 'SpecificIndirectResults', 'RunDetails', 'ModerationDetails', 'AdvancedResultPanels', 'InlineAnalysisResults', 'StandaloneAnalysisResults', 'PathTemplateModal', 'BootstrapInference', 'ModelDataResults', 'HypothesisTestingPanel', 'CollinearityResults', 'DatasetStatistics',
  ].map(name => server.ssrLoadModule(`/src/components/${name}.tsx`))));
  Object.assign(components, await server.ssrLoadModule('/src/utils/result-search.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/window-drag.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/diagram-export.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/indicator-visibility.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/canvas-note-layout.js'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/connection-geometry.js'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/reportGenerator.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/reportHtml.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/calculation-preflight.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/utils/hypotheses.ts'));
  Object.assign(components, await server.ssrLoadModule('/src/components/ModelCalculationModal.tsx'));
});
after(async () => { await server?.close(); });

const render = (component, props) => renderToStaticMarkup(React.createElement(component, props));
const bootstrapPages = [['bootstrap_paths', 'Structural paths'], ['bootstrap_loadings', 'Indicator loadings']];

test('calculation preflight counts listwise exclusions and blocks incomplete models', () => {
  const spec = { constructs: [{ id: 'a', name: 'Trust', indicators: ['a1'] }],
    indicators: [{ id: 'a1', column: 'trust_1' }], paths: [] };
  const columns = ['trust_1', 'unused', 'weight'];
  const rows = [[1, null, 1], [2, null, 2], ['-99', 9, 0], [null, 5, 1]];
  const summary = components.inspectCalculation(spec, columns, rows, [], { missing: 'listwise' });
  assert.equal(summary.summary, '2 usable cases · 2 excluded by listwise deletion');
  assert.deepEqual(summary.issues, []);
  assert.equal(components.inspectCalculation(spec, columns, rows, [], {
    missing: 'listwise', weightColumn: 'weight', weightAfterListwise: true
  }).issues.length, 0);
  assert.match(components.inspectCalculation(spec, columns, rows, [], {
    missing: 'listwise', weightColumn: 'weight'
  }).issues[0].message, /weights must be finite and positive/);
  assert.equal(components.inspectCalculation(spec, columns, rows, [], { missing: 'none' }).issues.length, 1);
  const modal = render(components.ModelCalculationModal, {
    isOpen: true, consistent: false, datasetHeaders: columns, datasetRows: rows,
    spec: { ...spec, constructs: [{ ...spec.constructs[0], indicators: [] }] },
    onClose() {}, onRun() {}, onConstruct() {},
  });
  assert.match(modal, /calculation-preflight" open=""/);
  assert.match(modal, /Trust.*has no indicators/);
  assert.match(modal, /Show on canvas/);
  assert.match(modal, /disabled=""[^>]*>Run model/);
});

test('preflight keeps small-group cautions nonblocking and counts complete cases by construct', () => {
  const spec = { constructs: [{ id: 'a', name: 'A', indicators: ['x'] }, { id: 'b', name: 'B', indicators: ['y'] }],
    indicators: [], paths: [] };
  const rows = [[1, null, 'A'], [2, 2, 'A'], [3, 3, 'A'], [null, 4, 'B'], [5, 5, 'B'], [6, 6, 'B']];
  const group = { id: 'selected', name: 'Group A', terms: [], rowIds: [0, 1, 2] };
  const cols = ['x', 'y', 'group'];
  const selected = components.inspectCalculation(spec, cols, rows, [group], { missing: 'listwise', selectedGroupId: group.id });
  assert.equal(selected.summary, '2 usable cases · 1 excluded by listwise deletion · 3 outside selection');
  assert.equal(selected.issues[0].severity, 'warning');
  assert.equal(selected.issues[0].action, 'groups');
  assert.equal(components.inspectCalculation(spec, cols, rows, [], {
    missing: 'listwise', policy: 'by-construct', minimum: 3
  }).summary, '5 complete cases per construct');
  const grouped = components.inspectCalculation(spec, cols, rows, [], {
    missing: 'listwise', policy: 'strict', groupColumn: 'group', moreCasesThanIndicators: true
  });
  assert.deepEqual(grouped.issues.map(issue => issue.message), [
    'Group “A” has 2 usable cases. At least 3 are required.',
    'Group “B” has 2 usable cases. At least 3 are required.',
  ]);
});

test('study planner offers all supported power analysis modes', () => {
  const html = render(components.PowerAnalysisSelect, { value: 'a_priori', onChange() {} });
  for (const label of ['A priori', 'Post hoc', 'Sensitivity', 'Criterion', 'Compromise']) assert.ok(html.includes(label), label);
});

test('higher-order and invariance panels do not fabricate missing results', () => {
  const hcm = render(components.AdvancedResultPanels, { activeTab: 'hcm', results: {}, analysisResults: { hcm: { evaluation: {}, loc_ids: [] } } });
  assert.doesNotMatch(hcm, /0\.815|0\.898|0\.774/);
  const micom = render(components.AdvancedResultPanels, { activeTab: 'micom', results: {}, analysisResults: { micom: { step2_compositional: [{ construct: 'X' }], step3_equality: [{ construct: 'X' }] } } });
  assert.match(micom, /Not available/);
  assert.doesNotMatch(micom, /Partial Measurement Invariance|\[-0\.2|\[-0\.3|confirmed/);
});

test('missing fit and mediation inference do not imply significance', () => {
  const fit = render(components.AdvancedResultPanels, { activeTab: 'model_fit', results: { fit: { saturated_model: { srmr: null }, estimated_model: { srmr: null }, rms_theta: null } } });
  assert.match(fit, /Not available/);
  assert.doesNotMatch(fit, /Good Fit|Below reference/);
  const mediation = render(components.AdvancedResultPanels, { activeTab: 'mediation', results: {}, analysisResults: { mediation: { source: 'X', target: 'Y', direct_effect: {}, indirect_effect: {}, total_effect: {} } } });
  assert.match(mediation, /Not available/);
  assert.doesNotMatch(mediation, /Complementary Mediation|\*\*\*|0\.0000%/);
});

test('experimental ordinal and segmentation output shows limits and estimates', () => {
  const ordinal = render(components.StandaloneAnalysisResults, { id: 'ordinal_pls', data: { limitations: ['Bootstrap requires a separate run'], diagnostics: [], converged: true, structural: { path_coefficients: { B: { A: 0.35 } } }, measurement: { outer_weights: { A: { x: 1 } }, outer_loadings: { A: { x: 0.9 } } } } });
  assert.match(ordinal, /Bootstrap requires a separate run/);
  assert.match(ordinal, /0\.3500/);
  const mixture = render(components.StandaloneAnalysisResults, { id: 'experimental_fimix', data: { warnings: ['Experimental fixed-score mixture'], proportions: [0.5, 0.5], equation_names: ['Y'], predictor_names: [['X']], coefficients: [[[0, 0.4]], [[0, -0.3]]], assignments: [1], posterior: [[0.8, 0.2]] } });
  assert.match(mixture, /Experimental fixed-score mixture/);
  assert.match(mixture, /0\.4000/);
  assert.match(mixture, /0\.8000/);
});

test('experimental calculation setup discloses its scope', () => {
  const common = { isOpen: true, projectPath: '/test.pls', modelId: 'default', onComplete() {}, onClose() {}, spec: { constructs: [{ id: 'A', name: 'A', indicators: ['x'] }], indicators: [{ id: 'x', column: 'x' }], paths: [] }, datasetHeaders: ['x'], datasetRows: [[1]] };
  const ordinal = render(components.AnalysisModal, { ...common, analysisType: 'ordinal_pls' });
  assert.match(ordinal, /Select ordinal indicators/);
  assert.match(ordinal, /under validation/);
  const pos = render(components.AnalysisModal, { ...common, analysisType: 'experimental_pos' });
  assert.match(pos, /not the complete published PLS-POS procedure/);
});

test('indicator visibility toggles without deleting items or leaving hidden indicators selected', () => {
  const nodes = [{ id: 'latent', isLatent: true }, { id: 'i1', parentId: 'latent', isLatent: false }, { id: 'i2', parentId: 'latent', isLatent: false }, { id: 'other', isLatent: true }];
  const selected = new Set(['latent', 'i1', 'edge_ind_i1', 'other']);
  assert.equal(components.toggleIndicatorVisibility(nodes, 'latent', selected), true);
  assert.equal(nodes[0].indicatorsHidden, true);
  assert.deepEqual([...selected], ['latent', 'other']);
  assert.equal(nodes.length, 4);
  assert.equal(components.toggleIndicatorVisibility(nodes, 'latent', selected), true);
  assert.equal(nodes[0].indicatorsHidden, false);
  assert.equal(components.toggleIndicatorVisibility(nodes, 'other', selected), false);
});

test('diagram export resolves theme styles, removes canvas backgrounds and hides indicators', () => {
  class FakeElement {
    constructor(tagName, attrs = {}, computed = {}, children = []) {
      this.tagName = tagName; this.attrs = { ...attrs }; this.computed = computed; this.children = children;
      this.style = { values: {}, setProperty: (key, value) => { this.style.values[key] = value; } };
      for (const child of children) child.parent = this;
    }
    cloneNode() { return new FakeElement(this.tagName, this.attrs, this.computed, this.children.map(child => child.cloneNode(true))); }
    setAttribute(key, value) { this.attrs[key] = value; }
    get firstChild() { return this.children[0] || null; }
    appendChild(child) { child.parent = this; this.children.push(child); }
    insertBefore(child, before) { child.parent = this; const i = this.children.indexOf(before); this.children.splice(i < 0 ? this.children.length : i, 0, child); }
    remove() { if (this.parent) this.parent.children = this.parent.children.filter(child => child !== this); }
    matches(selector) {
      return selector.split(',').some(part => { const p = part.trim(); return p === '*' || (p.startsWith('#') && this.attrs.id === p.slice(1)) || (p === '[data-export-ui]' && 'data-export-ui' in this.attrs) || (p === '[data-export-indicator="true"]' && this.attrs['data-export-indicator'] === 'true'); });
    }
    closest(selector) { for (let node = this; node; node = node.parent) if (node.matches(selector) || (selector === 'marker' && node.tagName === 'marker')) return node; return null; }
    querySelectorAll(selector) { return this.children.flatMap(child => [...(child.matches(selector) ? [child] : []), ...child.querySelectorAll(selector)]); }
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
  }
  const source = new FakeElement('svg', {}, {}, [
    new FakeElement('rect', { id: 'bg-color-rect' }, { fill: 'rgb(0, 0, 0)' }),
    new FakeElement('rect', { id: 'bg-rect' }, { fill: 'rgb(0, 0, 0)' }),
    new FakeElement('g', { id: 'zoom-layer' }, {}, [
      new FakeElement('g', { id: 'edges-layer' }, {}, [new FakeElement('path', { id: 'edge' }, { stroke: 'rgb(255, 255, 255)', fill: 'none' })]),
      new FakeElement('g', { id: 'node' }, { fill: 'rgb(20, 30, 40)' }, [new FakeElement('circle', { id: 'shape' }, { fill: 'rgb(20, 30, 40)', stroke: 'rgb(90, 20, 30)' })]),
      new FakeElement('g', { id: 'indicator', 'data-export-indicator': 'true' }),
      new FakeElement('g', { id: 'visibility-control', 'data-export-ui': 'true' }),
    ]),
  ]);
  const originalDocument = globalThis.document;
  const originalComputedStyle = globalThis.window.getComputedStyle;
  globalThis.document = { createElementNS: (_ns, tag) => new FakeElement(tag) };
  globalThis.window.getComputedStyle = element => ({ getPropertyValue: property => element.computed[property] || '' });
  try {
    const result = components.prepareDiagramSvg(source, { width: 800, height: 600, appearance: 'color', background: 'white', includeIndicators: false });
    assert.equal(result.querySelector('#bg-color-rect'), null);
    assert.equal(result.querySelector('#bg-rect'), null);
    assert.equal(result.querySelector('#indicator'), null);
    assert.equal(result.querySelector('#visibility-control'), null);
    assert.equal(result.querySelector('#node').style.values.fill, 'rgb(20, 30, 40)');
    assert.equal(result.querySelector('#edge').style.values.stroke, '#1f2937');
    assert.ok(result.children.some(child => child.tagName === 'rect' && child.attrs.fill === '#ffffff'));
    assert.ok(source.querySelector('#indicator'));
    const transparent = components.prepareDiagramSvg(source, { width: 800, height: 600, appearance: 'monochrome', background: 'transparent', includeIndicators: true });
    assert.ok(transparent.querySelector('#indicator'));
    assert.equal(transparent.querySelector('#edge').style.values.stroke, '#000000');
    assert.equal(transparent.querySelector('#shape').style.values.fill, '#ffffff');
    assert.equal(transparent.querySelector('#shape').style.values.stroke, '#000000');
    assert.ok(!transparent.children.some(child => child.tagName === 'rect' && child.attrs.fill === '#ffffff'));
  } finally { globalThis.document = originalDocument; globalThis.window.getComputedStyle = originalComputedStyle; }
});

test('window dragging is limited to explicitly marked background elements', () => {
  const originalElement = globalThis.Element;
  globalThis.Element = class { constructor(marked) { this.marked = marked; } hasAttribute(name) { return name === 'data-window-drag-surface' && this.marked; } };
  try {
    assert.equal(components.isWindowDragBackground(new globalThis.Element(true)), true);
    assert.equal(components.isWindowDragBackground(new globalThis.Element(false)), false);
    assert.equal(components.isWindowDragBackground(null), false);
  } finally { globalThis.Element = originalElement; }
});

test('results navigation keeps core output and leaves advanced analyses out of the sidebar', () => {
  const html = render(components.ResultsNavigation, { activeTab: 'path_coefficients', onSelect() {}, hasRunDetails: true, hasSpecificIndirect: true });
  assert.match(html, /Path coefficients/);
  assert.match(html, /Specific indirect effects/);
  for (const heading of ['Structural relationships', 'Measurement quality', 'Mediation', 'Model diagnostics']) assert.ok(html.includes(heading), heading);
  assert.match(html, /Run details/);
  assert.doesNotMatch(html, /Advanced Analyses|FIMIX|Gaussian Copula/);
  assert.match(html, /aria-current="page"/);
  const simple = render(components.ResultsNavigation, { activeTab: 'path_coefficients', onSelect() {} });
  assert.doesNotMatch(simple, /Specific indirect effects|Run details/);
});

test('calculation navigation only shows sections belonging to the selected result', () => {
  const saved = ['pls', '_saved_bootstrap', '_saved_mga', '_saved_permutation', 'cta', 'ipma', 'predict', 'pca'];
  for (const id of ['cta', 'ipma', 'predict', 'pca']) {
    const html = render(components.ResultsNavigation, { activeTab: `analysis_${id}`, activeCalculation: id, savedCalculations: saved, analysisOnly: true, onSelect() {} });
    assert.doesNotMatch(html, /Model checks|Outer loadings|Bootstrap inference|MICOM/);
    assert.match(html, /Select saved calculation/);
  }
  const normal = render(components.ResultsNavigation, { activeTab: 'path_coefficients', onSelect() {}, bootstrapPages: [] });
  assert.doesNotMatch(normal, /Bootstrap inference/);
  const bootstrap = render(components.ResultsNavigation, { activeTab: 'path_coefficients', onSelect() {}, bootstrapPages });
  assert.match(bootstrap, /Bootstrap inference/);
  const permutation = render(components.ResultsNavigation, { activeTab: 'path_coefficients__permutation_test', onSelect() {}, isMga: true, hasMicom: true, mgaAvailable: ['path_coefficients'] });
  assert.match(permutation, /Permutation test/);
  assert.doesNotMatch(permutation, /Total effects|Outer loadings|Bootstrap MGA|Confidence intervals/);
});

test('result headers show the active calculation before the saved list loads', () => {
  for (const [id, label] of [['pls', 'PLS-SEM'], ['_saved_consistent_pls', 'Consistent PLS-SEM'], ['cbsem', 'CB-SEM'], ['gsca', 'GSCA']]) {
    const props = { activeTab: 'path_coefficients', activeCalculation: id, onSelect() {} };
    const pending = render(components.ResultsNavigation, props);
    const ready = render(components.ResultsNavigation, { ...props, savedCalculations: [id] });
    assert.match(pending, new RegExp(`class="workbench-picker__trigger" disabled=""><span>${label}</span>`));
    assert.match(ready, new RegExp(`aria-label="Select saved calculation"><span>${label}</span>`));
  }
});

test('run details use the same separated navigation for standard and MGA results', () => {
  for (const props of [{}, { isMga: true, hasMicom: true, mgaAvailable: ['path_coefficients'] }]) {
    const html = render(components.ResultsNavigation, { activeTab: 'run_details', onSelect() {}, hasRunDetails: true, ...props });
    assert.match(html, /class="results-run-details-nav"/);
    assert.match(html, /aria-current="page"[^>]*>Run details/);
  }
});

test('bootstrap navigation and separate tables are available in live and snapshot results', () => {
  for (const snapshot of [false, true]) {
    const html = render(components.ResultsNavigation, { activeTab: 'bootstrap_paths', onSelect() {}, bootstrapPages, snapshot });
    assert.match(html, /Bootstrap inference/);
    assert.match(html, /Structural paths/);
    assert.match(html, /Indicator loadings/);
  }
  const results = { significance: {
    paths: [{ from: 'A', to: 'B', original: 0.5, p_value: 0.000002, ci_low: 0.2, ci_high: 0.7 }],
    loadings: [{ construct: 'A', indicator: 'a1', original: 0.8, p_value: 0.02, ci_low: 0.6, ci_high: 0.9 }],
  } };
  const props = { results, constructName: id => id, indicatorName: id => id };
  const paths = render(components.BootstrapInference, { ...props, section: 'bootstrap_paths' });
  const loadings = render(components.BootstrapInference, { ...props, section: 'bootstrap_loadings' });
  assert.match(paths, /A → B/);
  assert.doesNotMatch(paths, /a1|<th>Significance/);
  assert.match(loadings, /a1/);
  assert.doesNotMatch(loadings, /A → B|<th>Significance/);
  for (const html of [paths, loadings]) assert.match(html, /scope="colgroup"/);
  const sections = components.compileReportData({ modelName: 'Model', plsResults: results }).sections;
  assert.ok(sections.some(section => section.title === 'Bootstrapping: Path Coefficients'));
  assert.ok(sections.some(section => section.title === 'Bootstrapping: Outer Loadings'));
});

test('supplemental bootstrap tables expose saved methods and keep resample exports complete', () => {
  const parameter = { original: 0.5, n_samples: 52, mean: 0.49, se: 0.1,
    confidence_intervals: { percentile: [0.32, 0.67], bias_corrected: [0.34, 0.71] } };
  const key = 'path:GC (A -> B)->B';
  const results = { bootstrap: {
    parameter_summary: { 'weight:A->a1': parameter, 'specific_indirect:A -> C -> B': parameter, [key]: parameter },
    settings: { significance_level: 0.05, ci_method: 'percentile' },
    parameter_names: [key], samples_matrix: Array.from({ length: 52 }, () => [0.5]),
    histograms: { [key]: { min: 0.25, max: 0.75, counts: [14, 38] } },
  } };
  const pages = components.bootstrapResultPages(results);
  for (const id of ['bootstrap_weights', 'bootstrap_specific_indirect', 'bootstrap_samples', 'bootstrap_distributions']) {
    assert.ok(pages.some(([page]) => page === id));
  }
  const props = { results, constructName: id => id, indicatorName: id => id };
  const intervals = render(components.BootstrapInference, { ...props, section: 'bootstrap_weights' });
  assert.match(intervals, /Percentile · 95% CI/);
  assert.match(intervals, /Bias-corrected · 95% CI/);
  assert.match(intervals, /0\.3400/);
  assert.doesNotMatch(intervals, /BCa/);
  const distributions = render(components.BootstrapInference, { ...props, section: 'bootstrap_distributions' });
  assert.match(distributions, /GC \(A -&gt; B\) → B/);
  assert.match(distributions, /Frequency/);
  const section = 'bootstrap_samples';
  assert.doesNotMatch(render(components.BootstrapInference, { ...props, section }), />52<\/td>/);
  assert.match(render(components.BootstrapInference, { ...props, section, forExport: true }), />52<\/td>/);
});

test('model input tables preserve row identity, exact scaling metadata and full exports', () => {
  const results = {
    indicator_columns: ['score'], indicator_data_original: Array.from({ length: 52 }, (_, i) => [i + 2]),
    retained_rows: Array.from({ length: 52 }, (_, i) => i + 4),
    indicator_standardization: [[1, 2]], settings: { weight_column: 'weights' },
    indicator_normality: [{ statistic: 1.1, p_upper_bound: 7.37e-10 }],
  };
  const props = { results, constructName: id => id, indicatorName: id => id };
  assert.ok(components.modelDataResultPages(results).some(([id]) => id === 'indicator_standardized'));
  assert.ok(!components.modelDataResultPages({ ...results, indicator_standardization: undefined }).some(([id]) => id === 'indicator_standardized'));
  const section = 'indicator_standardized';
  const page = render(components.ModelDataResults, { ...props, section });
  assert.match(page, />5<\/td><td>0\.5000/);
  assert.doesNotMatch(page, />56<\/td>/);
  assert.match(render(components.ModelDataResults, { ...props, section, forExport: true }), />56<\/td>/);
  const summary = render(components.ModelDataResults, { ...props, section: 'indicator_descriptives' });
  assert.match(summary, /Cramér–von Mises/);
  assert.match(summary, /&lt; 7\.3700e-10/);
});

test('selected prediction sections use the page heading and retain report names', () => {
  const id = 'predict';
  const data = { indicator_metrics: [{ indicator: 'x', rmse_pls: 0.4, rmse_lm: 0.5 }], cvpat: {
    overall: { versus_linear_model: { mean_difference: -0.1, p_one_sided: 0.01 } },
  } };
  for (const [section, title] of components.standaloneAnalysisSections(id, data).entries()) {
    const html = render(components.StandaloneAnalysisResults, { id, data, section });
    assert.doesNotMatch(html, /<h2>/);
    assert.ok(html.includes(`data-report-title="${title}"`), title);
  }
  assert.match(render(components.StandaloneAnalysisResults, { id, data }), /<h2>Prediction errors<\/h2>/);
});

test('saved PLSpredict tables share the result table style without repeated section headings', () => {
  const data = { indicator_metrics: [{ indicator: 'quality_1', pls_rmse: 0.4, lm_rmse: 0.5, q2_predict: 0.2 }],
    overall_predictive_power: 'Medium', cvpat: { overall: { versus_linear_model: { mean_difference: -0.1, p_one_sided: 0.02 } } } };
  const html = render(components.AdvancedResultPanels, { activeTab: 'predict', results: null, analysisResults: { predict: data } });
  assert.equal((html.match(/class="scientific-table"/g) || []).length, 2);
  assert.match(html, /data-report-title="Prediction errors"/);
  assert.match(html, /data-report-title="Predictive ability comparison"/);
  assert.doesNotMatch(html, /<h3|PLSpredict: Out-of-Sample Predictive Power|Predictive ability test/);
});

test('standalone analysis output displays native results without nested disclosure tables', () => {
  const data = {
    predict: { indicator_metrics: [{ indicator: 'x1', rmse_pls: 0.5, rmse_lm: 0.7 }], cvpat: { overall: { versus_linear_model: { mean_difference: -0.2, p_one_sided: 0.02 } } } },
    cta: { constructs: [{ construct_name: 'Quality', tetrads: [{ tetrad_name: 'T1', original_value: 0.3, p_value: 0.02 }] }, { construct_name: 'Value', applicable: false, na_reason: 'Four indicators required' }] },
    ipma: { constructs: [{ construct_name: 'Quality', importance: 0.2, performance: 50 }], indicators: [{ indicator: 'x1', construct_id: 'Quality' }] },
    pca: { constructs: [{ name: 'Quality', components: [{ component: 1, eigenvalue: 2, variance_explained: 0.5, cumulative_variance: 0.5, loadings: [{ indicator: 'x1', loading: 0.8 }] }] }] },
  };
  for (const [id, input] of Object.entries(data)) {
    const html = render(components.StandaloneAnalysisResults, { id, data: input });
    assert.match(html, /scientific-table/);
    assert.doesNotMatch(html, /<details|inline-analysis/);
  }
  assert.match(render(components.StandaloneAnalysisResults, { id: 'cta', data: data.cta }), /Four indicators required/);
  assert.match(render(components.StandaloneAnalysisResults, { id: 'predict', data: data.predict }), /Predictive ability comparison/);
  for (const [id, input] of Object.entries(data)) {
    const labels = components.standaloneAnalysisSections(id, input);
    const nav = render(components.ResultsNavigation, { activeTab: `analysis_${id}::0`, activeCalculation: id, analysisOnly: true, analysisTitle: id, analysisSections: labels, onSelect() {} });
    for (const label of labels) assert.ok(nav.includes(label), label);
    for (let index = 0; index < labels.length; index++) {
      const html = render(components.StandaloneAnalysisResults, { id, data: input, section: index });
      assert.ok((html.match(/<table/g) || []).length <= 1);
    }
  }
});

test('model check and moderation tables have separate navigation and data', () => {
  const html = render(components.ResultsNavigation, { activeTab: 'collinearity_outer', onSelect() {}, hasModeration: true, moderationSections: [{ id: 'moderation::0', label: 'A to B' }, { id: 'moderation::indirect', label: 'Conditional indirect effects' }] });
  for (const label of ['HTMT', 'Fornell-Larcker', 'Inner model', 'Outer model', 'Conditional indirect effects']) assert.ok(html.includes(label), label);
  const results = { structural: { inner_vif: { B: { A: 1.2 } } }, measurement: { outer_vif: { A: { x1: 1.8 } } } };
  const props = { results, constructName: id => id, indicatorName: id => id };
  const inner = render(components.CollinearityResults, { ...props, section: 'inner' });
  const outer = render(components.CollinearityResults, { ...props, section: 'outer' });
  assert.match(inner, /1\.2000/);
  assert.doesNotMatch(inner, /x1/);
  assert.match(outer, /x1/);
  assert.doesNotMatch(outer, /1\.2000/);
  const micom = render(components.ResultsNavigation, { activeTab: 'micom__step2', onSelect() {}, isMga: true, hasMicom: true });
  for (const label of ['Configural invariance', 'Compositional invariance', 'Equal means', 'Equal variances']) assert.ok(micom.includes(label), label);
  const moderation = { moderating_effects: [{ source: 'A', target: 'B', moderator: 'C', simple_slopes: [{ moderator_level: 'Low', slope: 0.2 }] }], conditional_indirect_effects: [{ chain: 'A -> B', moderator: 'C', conditional_effects: [{ w_label: 'Low', indirect_effect: 0.1 }] }] };
  const direct = render(components.ModerationDetails, { data: moderation, results: {}, section: '0' });
  const indirect = render(components.ModerationDetails, { data: moderation, results: {}, section: 'indirect' });
  assert.doesNotMatch(direct, /Conditional indirect effects/);
  assert.match(indirect, /Conditional indirect effects/);
  assert.doesNotMatch(indirect, /Conditional direct effects/);
});

test('bootstrap hypothesis reporting uses the run settings and leaves undefined p-values unavailable', () => {
  const results = {
    sample_size: 120,
    significance: {
      actual_samples: 80,
      settings: { significance_level: 0.1, tails: 'one', direction: 'negative', ci_method: 'percentile' },
      paths: [
        { from: 'A', to: 'B', original: -0.3, p_value: 0.08, ci_low: -0.7, ci_high: -0.1 },
        { from: 'C', to: 'B', original: -0.5, p_value: null },
      ],
    },
  };
  const html = render(components.HypothesisTestingPanel, { results });
  assert.match(html, /80% percentile CI/);
  assert.match(html, /Bootstrap resamples used = 80/);
  assert.match(html, /one-sided negative test/);
  assert.match(html, /Unavailable/);
  assert.doesNotMatch(html, /5,000|95% BCa CI/);
  const inference = render(components.BootstrapInference, { results, section: 'bootstrap_paths', constructName: id => id, indicatorName: id => id });
  assert.match(inference, /80% CI/);
});

test('hypotheses use stable path keys and flag decisions when the evidence changes', () => {
  const results = {
    construct_names: { A: 'Trust', B: 'Loyalty', M: 'Satisfaction' },
    structural: { path_coefficients: { B: { A: 0.2 } } },
    effects_decomposition: { specific_indirect: [{ path_nodes: ['A', 'M', 'B'], path: 'A -> M -> B', effect: 0.12 }] },
    significance: { settings: { significance_level: 0.05, tails: 'two', ci_method: 'percentile' },
      parameter_summary: { 'specific_indirect:A -> M -> B': { p_value: 0.00000024, ci_lower: 0.01, ci_upper: 0.21 } } },
  };
  const { rows } = components.getHypothesisEvidence(results);
  const indirect = rows.find(row => row.kind === 'indirect');
  const hypotheses = { [indirect.key]: { label: 'H2', statement: 'Satisfaction mediates the effect.', direction: '+', decision: 'supported', evidence: indirect.evidence } };
  assert.equal(indirect.key, components.hypothesisKey('indirect', ['A', 'M', 'B']));
  const original = render(components.HypothesisTestingPanel, { results, hypotheses, onSave() {} });
  assert.match(original, /Satisfaction mediates the effect/);
  assert.match(original, /2\.4\d*e-7/);
  assert.match(original, />Supported</);
  assert.match(original, /<tr data-no-export="true">/);
  const renamed = { ...results, construct_names: { ...results.construct_names, M: 'Updated mediator' } };
  assert.match(render(components.HypothesisTestingPanel, { results: renamed, hypotheses }), /H2/);
  renamed.significance = { ...renamed.significance, parameter_summary: {} };
  assert.match(render(components.HypothesisTestingPanel, { results: renamed, hypotheses }), /Review needed/);
});

test('dataset statistics provides normality and group tests without adding a separate page', () => {
  const dataset = { filename: 'Example', variables: [{ name: 'score', type: 'numeric' }, { name: 'group', type: 'numeric' }], rows: [[1, 1], [2, 2]] };
  const html = render(components.DatasetStatistics, { dataset });
  assert.match(html, /Distribution/);
  assert.match(html, /Group tests/);
  assert.match(html, /score/);
});

test('selected analysis does not append unrelated model analyses', () => {
  const html = render(components.InlineAnalysisResults, {
    results: { moderation: { moderating_effects: [] }, gaussian_copula: { present: true } },
    analyses: { pca: { constructs: [] } }, available: ['pca'], onlySelected: true,
    latest: { id: 'pca', revision: 1 }, loading: {}, errors: {}, stale: {}, onLoad() {},
  });
  assert.match(html, /Principal components/);
  assert.doesNotMatch(html, /Interaction and simple slopes|Endogeneity diagnostics/);
});

test('report exports only the sections selected, including an empty selection', () => {
  const config = { modelName: 'Model', plsResults: { structural: { path_coefficients: { B: { A: 0.5 } } } } };
  const all = components.compileReportData(config).sections;
  assert.ok(all.length > 0);
  assert.deepEqual(components.compileReportData({ ...config, sectionFilter: [] }).sections, []);
  const one = components.compileReportData({ ...config, sectionFilter: [all[0].title] }).sections;
  assert.deepEqual(one.map(section => section.title), [all[0].title]);
  const analysisTable = { title: 'Principal components', headers: ['Component', 'Eigenvalue'], rows: [['1', '2.3']] };
  const analysis = components.compileReportData({ ...config, providedSections: [analysisTable] }).sections;
  assert.deepEqual(analysis, [analysisTable]);
  assert.deepEqual(components.compileReportData({ ...config, providedSections: [analysisTable], sectionFilter: [] }).sections, []);
});

test('result and calculation search matches labels and identifiers without case sensitivity', () => {
  assert.equal(components.matchesResultSearch('  BOOTSTRAP ', 'Bootstrap inference', 'bootstrap significance'), true);
  assert.equal(components.matchesResultSearch('confidence', 'Model fit', 'SRMR'), false);
  assert.equal(components.matchesResultSearch('', 'Model fit'), true);
});

test('calculation menu contains only the requested supported analyses', () => {
  const html = render(components.CalculationMenu, { onSelect() {} });
  assert.doesNotMatch(html, /<details|Search calculations|disabled/);
  for (const heading of ['Fit the model', 'Test effects', 'Compare groups', 'Evaluate prediction', 'Check measurement', 'Explore components', 'Prioritize drivers', 'Explore experimental methods']) assert.ok(html.includes(heading), heading);
  for (const label of ['Run PLS-SEM', 'Run bootstrapping', 'Run consistent PLS-SEM', 'Run PLSpredict / CVPAT', 'Run importance-performance map analysis (IPMA)', 'Run confirmatory tetrad analysis (CTA)', 'Run principal component analysis (PCA)', 'Run bootstrap MGA']) assert.ok(html.includes(label), label);
  for (const label of ['Ordinal PLS (experimental)', 'Ordinal bootstrap (experimental)', 'FIMIX prototype (experimental)', 'POS prototype (experimental)']) assert.ok(html.includes(label), label);
  assert.doesNotMatch(html, /Blindfolding|Mediation|Measurement invariance|Omnibus|endogeneity|Sample size|redundancy|Model fit/i);
});

test('model fit reads the native backend’s nested saturated and estimated values', () => {
  const html = render(components.ModelFitResults, { results: { fit: {
    saturated_model: { srmr: 0.045, d_uls: 0.12 },
    estimated_model: { srmr: 0.067, d_uls: 0.34 }, gof: { gof: 0.41 },
  } } });
  for (const value of ['0.0450', '0.0670', '0.1200', '0.3400', '0.4100']) assert.ok(html.includes(value), value);
});

test('indirect-path inference is combined only with the matching estimate', () => {
  const base = { effects_decomposition: { specific_indirect: [{ path: 'A -> M -> B', path_nodes: ['A', 'M', 'B'], effect: 0.2 }] } };
  const mediation = { specific_indirect_effects: [{ path: 'A -> M -> B', original_effect: 0.2, p_value: 0.03 }] };
  const matching = render(components.SpecificIndirectResults, { results: base, mediation });
  assert.match(matching, /0\.0300/);
  assert.doesNotMatch(matching, /Mediation run/);
  const changed = render(components.SpecificIndirectResults, { results: base, mediation: {
    specific_indirect_effects: [{ path: 'A -> M -> B', original_effect: 0.3, p_value: 0.02 }],
  } });
  assert.match(changed, /Mediation run/);
  assert.match(changed, /0\.2000/);
  assert.match(changed, /0\.3000/);
  const stale = render(components.SpecificIndirectResults, { results: base, mediation, mediationStale: true });
  assert.match(stale, /previous version/);
  assert.match(stale, /Mediation run/);
  const legacy = render(components.SpecificIndirectResults, { results: {
    effects_decomposition: { specific_indirect: [] },
    structural: { specific_indirect: [{ path: 'A -> M -> B', effect: 0.4 }] },
  } });
  assert.match(legacy, /0\.4000/);
});

test('IPMA displays the engine’s quadrant instead of applying unrelated fixed cutoffs', () => {
  const html = render(components.AdvancedResultPanels, { activeTab: 'ipma', results: {}, analysisResults: { ipma: {
    target_construct: 'B', constructs: [{ construct_id: 'A', construct_name: 'Alpha', importance: 0.1, performance: 50, quadrant: 'keep_up_good_work' }],
  } } });
  assert.match(html, /Alpha/);
  assert.match(html, /Keep up the good work/);
  assert.doesNotMatch(html, /Low priority/);
});

test('prediction output uses the native metrics and never defaults to high power', () => {
  const html = render(components.AdvancedResultPanels, { activeTab: 'predict', results: {}, analysisResults: { predict: {
    overall_predictive_power: 'low',
    indicator_metrics: [{ indicator: 'Q1', rmse_pls: 0.9, rmse_lm: 0.7, q2_predict: -0.1, pls_beats_lm: false }],
  } } });
  assert.match(html, /Q1/);
  assert.match(html, /0\.9000/);
  assert.match(html, /Lower error than benchmark/);
  assert.match(html, /<td>No<\/td>/);
  assert.doesNotMatch(html, /High Predictive Power|majority of indicators/);
});

test('prediction results show paired CVPAT losses and significance', () => {
  const html = render(components.AdvancedResultPanels, { activeTab: 'predict', results: {}, analysisResults: { predict: {
    indicator_metrics: [], cvpat: { overall: { versus_indicator_mean: { mean_pls_loss: 1.1, mean_benchmark_loss: 1.4, mean_difference: -0.3, p_one_sided: 0.04 }, versus_linear_model: { mean_pls_loss: 1.1, mean_benchmark_loss: 1.2, mean_difference: -0.1, p_one_sided: 0.2 } }, constructs: [] },
  } } });
  for (const value of ['Predictive ability comparison', 'Indicator mean', 'Linear model', '-0.3000', '0.0400']) assert.ok(html.includes(value), value);
});

test('group comparisons show the backend estimates and test p-values', () => {
  const html = render(components.AdvancedResultPanels, { activeTab: 'mga', results: {}, analysisResults: { mga: {
    is_consistent: true, group_1: 'A', group_2: 'B', n_group_1: 20, n_group_2: 25,
    path_comparisons: [{ path: 'X → Y', beta_group_1: 0.42, beta_group_2: 0.21, difference: 0.21,
      henseler_pls_mga: { p_value_two_tailed: 0.03 }, permutation_test: { p_value: 0.04 }, welch_test: { p_value: 0.07 } }],
  } } });
  for (const value of ['Consistent group comparison', '20 observations', '25 observations', '0.4200', '0.2100', '0.0300', '0.0400', '0.0700']) assert.ok(html.includes(value), value);
});

test('principal component results show variance and indicator loadings', () => {
  const html = render(components.AdvancedResultPanels, { activeTab: 'pca', results: {}, analysisResults: { pca: {
    constructs: [{ id: 'A', name: 'Alpha', n_samples: 24, components: [{ component: 1, eigenvalue: 1.8, variance_explained: 0.9, cumulative_variance: 0.9, loadings: [{ indicator: 'x', loading: 0.95 }] }] }],
  } } });
  for (const value of ['Alpha', '24 observations', '1.8000', '90.0000%', '0.9500']) assert.ok(html.includes(value), value);
});

test('run details and moderation do not invent missing significance values', () => {
  const run = render(components.RunDetails, { results: { converged: true, iterations: 12, stop_criterion_history: [0.0000001] } });
  assert.match(run, /Converged/);
  assert.match(run, /1\.000e-7/);
  const moderation = render(components.ModerationDetails, { results: {}, data: { moderating_effects: [{
    source: 'A', target: 'B', moderator: 'M', simple_slopes: [{ moderator_level: 'Low', slope: 0.25, p_value: null }],
  }] } });
  assert.match(moderation, /0\.2500/);
  assert.match(moderation, /—/);
  assert.doesNotMatch(moderation, /&lt; 0\.0001/);
  const inferred = render(components.ModerationDetails, {
    results: { significance: { parameter_summary: { 'simple_slope:A x M->B:-1': { p_value: 0.02 } } } },
    data: { moderating_effects: [{ source: 'A', target: 'B', moderator: 'M', interaction_term: 'A x M',
      simple_slopes: [{ moderator_level: '-1 SD (Low)', slope: 0.25 }] }] },
  });
  assert.match(inferred, /0\.0200/);
});

test('moderation shows the matching bootstrap inference and exports its tables', () => {
  const data = { moderating_effects: [{ source: 'A', target: 'B', moderator: 'M', method: 'two_stage', interaction_term: 'A x M', estimates: { beta_source: 0.2, beta_interaction: 0.1 }, simple_slopes: [{ moderator_level: '-1 SD (Low)', slope: 0.1, line_points: [{ x: -1, y: -0.1 }, { x: 1, y: 0.1 }] }] }], conditional_indirect_effects: [{ chain: 'A -> B -> C', moderator: 'M', conditional_effects: [{ w_label: '-1 SD (Low)', indirect_effect: 0.03 }] }] };
  const results = { moderation: data, construct_names: { A: 'Quality', B: 'Value', C: 'Loyalty', M: 'Experience' }, significance: { parameter_summary: {
    'simple_slope:A x M->B:-1': { p_value: 0.0000002, ci_low: 0.02, ci_high: 0.18 },
    'cond_indirect:A -> B -> C(M):-1': { p_value: 0.012, ci_low: 0.01, ci_high: 0.05 },
  } } };
  const html = render(components.ModerationDetails, { data, results });
  assert.match(html, /Quality → Value/);
  assert.match(html, /2\.0000e-7/);
  assert.match(html, /0\.0120/);
  assert.match(html, /Simple slopes of Quality predicting Value/);
  const sections = components.compileReportData({ modelName: 'Model', plsResults: results }).sections;
  assert.ok(sections.some(section => section.title === 'Moderation: Conditional Direct Effects' && section.rows[0].includes('2.0000e-7')));
  assert.ok(sections.some(section => section.title === 'Moderation: Conditional Indirect Effects' && section.rows[0].includes('0.0120')));
});


test('structural model menus expose their own analysis workflows', () => {
  const labels = {
    Regression: ['Linear regression', 'Regression bootstrapping', 'Logistic regression', 'Necessary condition analysis', 'NCA permutation'],
    'Path Analysis': ['Path analysis', 'Path analysis bootstrapping'],
    GSCA: ['GSCA bootstrapping'],
  };
  for (const [family, expected] of Object.entries(labels)) {
    const html = render(components.CalculationMenu, { family, onSelect() {} });
    for (const text of expected) assert.ok(html.includes(text), `${family}: ${text}`);
    assert.doesNotMatch(html, /consistent PLS-SEM|PLSpredict|CB-SEM multigroup/i);
  }
  assert.match(render(components.CalculationMenu, { family: 'PLS-SEM', onSelect() {} }), /Run consistent PLS-SEM/);
});

test('structural setup and saved reports render method-specific controls and results', () => {
  const spec = { constructs: [], indicators: [], paths: [] };
  const setup = (analysisType) => render(components.AnalysisModal, {
    isOpen: true, analysisType, projectPath: 'study.stsm', spec, onComplete() {}, onClose() {},
  });
  assert.match(setup('path_analysis'), /Include control variables/);
  assert.match(setup('gsca'), /Individual/);
  assert.match(setup('regression_nca_permutation'), /Bottleneck table steps/);
  assert.doesNotMatch(setup('logistic_regression'), /Data metric/);
  const html = render(components.StandaloneAnalysisResults, {
    id: 'logistic_regression', section: 1,
    data: { n_samples: 16, dropped_rows: 0, parameters: [{ target: 'Y', term: 'X', estimate: 2.2, odds_ratio: 9 }] },
  });
  assert.match(html, /Odds ratio/);
  assert.match(html, />X</);
});

test('moderated-mediation templates populate distinct roles and the chosen moderated path', () => {
  const { pathTemplateLayout } = components;
  const layout = pathTemplateLayout('secondStage', { X: 'Exposure', Y: 'Outcome', M: 'Process', W: 'Context' });
  assert.equal(layout.edges.length, 3);
  assert.equal(layout.nodes.length, 8);
  assert.equal(layout.moderatingEffects[0].source, 'path-template-M');
  assert.equal(layout.moderatingEffects[0].target, 'path-template-Y');
  assert.throws(() => pathTemplateLayout('mediation', { X: 'Same', M: 'Same', Y: 'Outcome' }));
});

test('appearance controls expose text spacing and show a colour ring only for an enabled border', () => {
  const style = { isText: true, x: 200, y: 200, fill: '#2563eb', stroke: '#dc2626', color: '#0f172a',
    strokeWidth: 2, opacity: 35, fontSize: 14, fontFamily: 'Inter', letterSpacing: 2,
    lineSpacing: 1.4, verticalAlign: 'bottom', borderPattern: 'short-dash' };
  const props = { style, open: 'node-paragraph', setOpen() {}, onApply() {} };
  const html = render(components.NodeAppearance, props);
  for (const label of ['Text box appearance', 'Letter spacing', 'Line spacing', 'Cycle vertical anchor', 'Border colour',
    'Cycle text alignment', 'List style', 'Position']) assert.ok(html.includes(label), label);
  assert.doesNotMatch(html, /Text effects/);
  assert.match(html, /appearance-color-ring[^>]*color:#dc2626/);
  const typography = render(components.NodeAppearance, { ...props, open: 'node-font' });
  for (const label of ['Font family', 'Edit font size', 'Decrease font size', 'Increase font size',
    'Strikethrough', 'Text case']) assert.ok(typography.includes(label), label);
  assert.doesNotMatch(typography, /type="range"/);
  const indicator = render(components.NodeAppearance, { ...props, open: null,
    style: { ...style, isText: false, single: true, canAlignIndicators: true, indicatorAlignment: 'left' } });
  assert.match(indicator, /aria-label="Cycle indicator alignment" title="Align indicators top"/);
  const labelProps = { ...props, open: 'node-font', style: { ...style, isText: false, canMoveInside: true } };
  const outside = render(components.NodeAppearance, labelProps);
  assert.match(outside, /Move inside<\/button>/);
  assert.doesNotMatch(outside, /Label placement|>left<|>right</i);
  const inside = render(components.NodeAppearance, { ...labelProps, style: { ...labelProps.style, textInside: true } });
  assert.match(inside, /Move outside<\/button>/);
  const position = render(components.NodeAppearance, { ...props, open: 'node-position',
    style: { ...style, single: true, x: -1234.56, y: 23.45 } });
  assert.match(position, /aria-label="Edit x position"[^>]*>-1234.56 px<\/button>/);
  assert.match(position, /appearance-position__actions[^>]*>.*Bring to front.*Send to back/);
  const borderless = render(components.NodeAppearance, { ...props, open: 'node-border', style: { ...style, borderPattern: 'none' } });
  assert.doesNotMatch(borderless, /Border colour|appearance-color-ring/);
  assert.match(borderless, /aria-label="No border" aria-pressed="true"/);
});

test('connection formatting exposes independently selected arrowheads and the current opacity', () => {
  const props = {
    style: { startHead: 'ring', endHead: 'diamond', color: '#6b4ee6', strokeWidth: 2,
      linePattern: 'dotted', shape: 'curved', opacity: 35 },
    setOpen() {}, onApply() {},
  };
  const start = render(components.ConnectionAppearance, { ...props, open: 'connection-start' });
  const end = render(components.ConnectionAppearance, { ...props, open: 'connection-end' });
  const opacity = render(components.ConnectionAppearance, { ...props, open: 'connection-opacity' });
  assert.match(start, /aria-label="Open circle" aria-pressed="true"/);
  assert.match(end, /aria-label="Filled diamond" aria-pressed="true"/);
  assert.match(opacity, /appearance-popover__panel--compact/);
  assert.match(opacity, /aria-label="Edit opacity"[^>]*>35%<\/button>/);
  assert.equal((opacity.match(/>Opacity<\/span>/g) || []).length, 1);
  assert.doesNotMatch(opacity, /type="range"/);
  const stroke = render(components.ConnectionAppearance, { ...props, open: 'connection-stroke' });
  assert.match(stroke, /stroke-dasharray="0 4" stroke-linecap="round"/);
  assert.doesNotMatch(stroke, /Rounded ends|Elbow/);
  assert.match(stroke, /aria-label="Toggle curved connection" aria-pressed="true" title="Make straight"/);
  const withoutHeads = render(components.ConnectionAppearance, { ...props, open: null,
    style: { ...props.style, startHead: 'none', endHead: 'none' } });
  assert.equal((withoutHeads.match(/m14 14 8-8/g) || []).length, 2);
});

test('connection tips reach the actual shape boundary and shafts end at the base of hollow heads', () => {
  const { nodeBoundaryOffset, connectionStrokeGeometry } = components;
  assert.deepEqual(nodeBoundaryOffset(150, 0, 72, 72, 'circle'), { x: 36, y: 0 });
  const elliptical = nodeBoundaryOffset(90, 45, 100, 60, 'circle');
  assert.ok(Math.abs((elliptical.x / 50) ** 2 + (elliptical.y / 30) ** 2 - 1) < 1e-12);
  const corner = nodeBoundaryOffset(1, 1, 72, 72, 'rounded', 1, 12);
  assert.ok(corner.x < 36 && corner.x === corner.y);
  const straight = connectionStrokeGeometry('M 36 40 L 164 40', 'ring', 'square-open', 2);
  assert.equal(straight.shaft, 'M 48 40 L 152 40');
  assert.ok(straight.heads.every(head => head.outlined));
  assert.match(straight.heads[1].transform, /translate\(152 40\).*scale\(2\)/);
  const bent = connectionStrokeGeometry('M 0 0 L 40 0 L 40 40', 'none', 'solid', 2);
  assert.equal(bent.shaft, 'M 0 0 L 40 0 L 40 26');
  const curved = connectionStrokeGeometry('M 0 0 Q 40 40 80 0', 'none', 'ring', 2, true);
  assert.match(curved.shaft, /Q 40 40/);
  assert.equal(curved.heads.length, 1);
  assert.deepEqual(connectionStrokeGeometry('M 0 0 L 80 0', 'none', 'none', 2),
    { shaft: 'M 0 0 L 80 0', heads: [] });
});

test('custom colour history shares the main palette and retains five unique custom swatches', () => {
  const original = globalThis.localStorage.getItem;
  globalThis.localStorage.getItem = key => key === 'statsem.canvas.recent-colours'
    ? JSON.stringify(['#101010', '#101010', '#ffffff', '#202020', '#303030', '#404040', '#505050', '#606060'])
    : null;
  try {
    const html = render(components.AppearanceColors, { label: 'Fill colour', value: '#101010', onApply() {} });
    const swatches = Array.from(html.matchAll(/aria-label="Fill colour (#[0-9a-f]{6})"/g), match => match[1]);
    assert.deepEqual(swatches.slice(-5), ['#505050', '#404040', '#303030', '#202020', '#101010']);
    assert.equal(swatches.filter(colour => colour === '#ffffff').length, 1);
    assert.ok(!swatches.includes('#606060'));
    assert.equal((html.match(/class="appearance-colors"/g) || []).length, 1);
    assert.doesNotMatch(html, /Recent colours/);
  } finally {
    globalThis.localStorage.getItem = original;
  }
});

test('numbered note text wraps with a hanging indent and cases the display without changing source text', () => {
  const label = 'alpha beta gamma\nsecond line';
  const { lines, lineHeight } = components.layoutCanvasNote(label,
    { width: 12, fontSize: 10, lineSpacing: 1.4, listStyle: 'number', textCase: 'upper' },
    word => word.length);
  assert.deepEqual(lines.map(({ marker, text, indent }) => [marker, text, indent]),
    [['1. ', 'ALPHA', 3], ['', 'BETA', 3], ['', 'GAMMA', 3], ['2. ', 'SECOND', 3], ['', 'LINE', 3]]);
  assert.equal(lineHeight, 14);
  assert.equal(label, 'alpha beta gamma\nsecond line');
});

test('exporting the fitted values section includes cases beyond its first displayed page', () => {
  const data = { n_samples: 101, dropped_rows: 0, case_results: Array.from({ length: 101 }, (_, index) => ({
    case: index + 1, observed: index, fitted: index, residual: 0,
  })) };
  const props = { id: 'linear_regression', data, section: 2 };
  assert.doesNotMatch(render(components.StandaloneAnalysisResults, props), />101<\/td>/);
  const exported = render(components.StandaloneAnalysisResults, { ...props, forExport: true });
  assert.match(exported, />101<\/td>/);
  assert.doesNotMatch(exported, /Parameter estimates|Overall fit/);
});

test('the full report catalog matches the current calculation, including MGA subviews', () => {
  const pages = components.getResultExportPages({ bootstrapPages, hasSpecificIndirect: true, hasRunDetails: true });
  assert.ok(pages.some(page => page.id === 'bootstrap_loadings'));
  assert.ok(pages.some(page => page.id === 'construct_scores'));
  for (const snapshot of [false, true]) {
    const pages = components.getResultExportPages({ snapshot, hasSpecificIndirect: true });
    assert.ok(pages.some(page => page.id === (snapshot ? 'htmt' : 'discriminant_htmt') && page.group === 'Measurement quality'));
    assert.ok(pages.some(page => page.id === 'specific_indirect_effects' && page.group === 'Mediation'));
    assert.ok(pages.some(page => page.id === 'collinearity_inner' && page.group === 'Model diagnostics'));
  }
  assert.ok(pages.some(page => page.id === 'specific_indirect_effects'));
  assert.equal(pages.at(-1).id, 'run_details');
  const mga = components.getResultExportPages({ isMga: true, hasMicom: true, mgaAvailable: ['path_coefficients'] });
  assert.ok(mga.some(page => page.id === 'path_coefficients__permutation_test'));
  assert.ok(mga.some(page => page.id === 'micom__step3b'));
  assert.ok(!mga.some(page => page.id.includes('bootstrap_mga') || page.id.startsWith('outer_weights')));
});

test('HTML and CSV serialize only the supplied result tables and keep data literal', () => {
  const first = { title: 'Paths <script>', group: 'Estimates', headers: ['Path', 'Estimate'], rows: [['A, B', '0.123']] };
  const second = { title: 'Model fit', group: 'Checks', headers: ['Metric', 'Value'], rows: [['CFI', '0.998']] };
  const { metadata } = components.compileReportData({ modelName: 'Corporate reputation', plsResults: {},
    calculationName: 'CB-SEM', reportTitle: 'Paths' });
  const html = components.createHtmlReport({ metadata, sections: [first], logo: 'data:image/png;base64,AA==' });
  assert.match(html, /href="#table-1"/);
  assert.match(html, /Paths &lt;script&gt;/);
  assert.match(html, /Search report/);
  assert.doesNotMatch(html, /Model fit|table-2/);
  assert.equal(components.resultTablesCsv([first]), 'Path,Estimate\r\n"A, B",0.123');
  const all = components.resultTablesCsv([first, second]);
  assert.ok(all.startsWith('Table,Row,Column,Value'));
  assert.match(all, /Model fit,1,Value,0\.998/);
});

test('full Excel and PDF output retain every table, including long and wide sections', async () => {
  const config = {
    modelName: 'Corporate reputation', calculationName: 'CB-SEM', plsResults: {}, includeDiagram: false,
    providedSections: [
      { title: 'Paths / estimates', headers: ['Path', 'β'], rows: [['A → B', '0.123']] },
      { title: 'Model fit', headers: ['Metric', 'Value'], rows: [['CFI', '0.998']] },
      { title: 'Wide output', headers: ['Item', ...Array.from({ length: 19 }, (_, i) => `Statistic ${i + 1}`)],
        rows: Array.from({ length: 75 }, (_, i) => [`Case ${i + 1}`, ...Array(19).fill('0.123')]) },
    ],
  };
  assert.deepEqual(components.standaloneAnalysisSections(undefined, undefined), []);
  const workbook = await components.buildResultsWorkbook(config);
  assert.equal(workbook.worksheets.length, 4);
  assert.match(workbook.getWorksheet('Index').getCell('A2').hyperlink, /Paths/);
  assert.equal(workbook.getWorksheet('Model fit').getCell('B2').value, '0.998');
  const pdf = await components.buildPdfReport(config);
  assert.ok(pdf.getNumberOfPages() > 4);
  assert.ok(Array.from({ length: pdf.getNumberOfPages() }, (_, i) => {
    pdf.setPage(i + 1);
    return pdf.internal.pageSize.getWidth() > pdf.internal.pageSize.getHeight();
  }).some(Boolean));
  const text = pdf.output();
  assert.match(text, /\/Subtype \/Link/);
  assert.match(text, /\/Type \/Outlines/);
  assert.match(text, /\/Subtype \/Image/);
  assert.match(text, /Contents/);
  assert.match(text, /CB-SEM/);
  assert.match(text, /<2192>/i);
  assert.match(text, /<03b2>/i);
  assert.match(text, new RegExp(`Page ${pdf.getNumberOfPages()} of ${pdf.getNumberOfPages()}`));
});

test('report numbers are centered and wide PDF tables wrap within the page', async () => {
  const long = '1234567890'.repeat(16);
  const section = {
    title: 'Wide estimates',
    headers: ['Case', 'Target', ...Array.from({ length: 14 }, (_, i) => `Estimate ${i + 1}`)],
    rows: [['1', 'Outcome', ...Array(13).fill('1,25e-07'), long]],
  };
  const config = { modelName: 'Model', plsResults: {}, includeDiagram: false, providedSections: [section] };
  const { metadata } = components.compileReportData(config);
  const html = components.createHtmlReport({ metadata, sections: [section], logo: 'data:image/png;base64,AA==' });
  assert.match(html, /td\.numeric\{text-align:center\}/);
  assert.match(html, /<td class="numeric">1,25e-07<\/td>/);

  const pdf = await components.buildPdfReport(config);
  assert.ok(pdf.getNumberOfPages() > 3);
  const table = pdf.lastAutoTable;
  const cells = table.body[0].cells;
  const pageRight = pdf.internal.pageSize.getWidth() - table.settings.margin.right;
  for (const cell of Object.values(cells)) {
    assert.equal(cell.styles.halign, 'center');
    assert.ok(cell.x + cell.width <= pageRight + 0.01);
    assert.ok(Math.abs(cell.getTextPos().x - (cell.x + cell.width / 2)) < 0.01);
  }
  const wrapped = cells[section.headers.length - 1].text;
  assert.ok(wrapped.length > 1);
  assert.equal(wrapped.join(''), long);
});

test('GSCA point estimates and bootstrap intervals have matching applicable columns', () => {
  const data = { parameters: [{ target: 'Y', term: 'X', kind: 'path', estimate: 0.5 }] };
  const point = render(components.StandaloneAnalysisResults, { id: 'gsca', section: 1, data });
  assert.doesNotMatch(point, /Std\. error|p-value|95% lower/);
  assert.equal((point.match(/<th\b/g) || []).length, (point.match(/<td>/g) || []).length);
  const boot = render(components.StandaloneAnalysisResults, { id: 'gsca_bootstrap', section: 0, data });
  assert.match(boot, /Bootstrap mean/);
  assert.match(boot, /95% lower/);
  assert.equal((boot.match(/<th\b/g) || []).length, (boot.match(/<td>/g) || []).length);
});

test('partial CB-SEM diagnostic reports preserve available tables', () => {
  const html = render(components.StandaloneAnalysisResults, {
    id: 'cbsem', section: 4, data: { measurement_diagnostics: { reliability: [{factor:'Trust', ave:0.62}] } },
  });
  assert.match(html, /Trust/);
  assert.match(html, /0\.6200/);
});

test('Study Planner exposes inputs specific to each proportion design', async () => {
  const saved = globalThis.sessionStorage;
  try {
    const Planner = (await server.ssrLoadModule('/src/pages/PowerPlanner.tsx')).default;
    for (const [design, mode, required, excluded] of [
      ['proportions_z','sensitivity',['Variance for critical difference','Group 1 event probability','Detectable direction'],['Group 2 event probability','Exact table ordering']],
      ['proportions_unconditional','a_priori',['Null risk difference','Group 2 event probability','Pooled z / Mantel–Haenszel'],['Sensitivity · detectable effect']],
      ['wilcoxon_paired','post_hoc',['Rank power method','Specify rank moments','Asymptotic relative efficiency'],[]],
      ['logistic_power','post_hoc',['Expected information · Wald χ²','Expected responses · likelihood-ratio χ²'],[]],
      ['manova','post_hoc',['Multivariate statistic','Pillai’s trace','Hotelling–Lawley T₂','Distribution calculator'],[]],
      ['manova_within','sensitivity',['Repeated occasions','Sensitivity · detectable effect'],['Population Wilks’ lambda for the selected effect']],
      ['fisher_exact','post_hoc',['Exact table ordering','Group 1 event probability','Group 2 event probability'],['Variance for critical difference']],
      ['generic_f','post_hoc',['Numerator df','Denominator df'],['A priori · required sample size']],
    ]) {
      globalThis.sessionStorage = {getItem: key => key === 'statsem-study-planner'
        ? JSON.stringify({test:design,analysis_type:mode,tails:'two'}) : null};
      const html=renderToStaticMarkup(React.createElement(Planner));
      for (const label of required) assert.ok(html.includes(label),design+' missing '+label);
      for (const label of excluded) assert.ok(!html.includes(label),design+' exposed '+label);
    }
  } finally {
    if (saved === undefined) delete globalThis.sessionStorage;
    else globalThis.sessionStorage=saved;
  }
});
