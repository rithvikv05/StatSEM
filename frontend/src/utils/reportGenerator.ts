import { createHtmlReport } from './reportHtml';
import type { ReactNode } from 'react';
import reportLogo from '../../public/favicon.png?inline';
import { jsPDF } from 'jspdf';
import { autoTable } from 'jspdf-autotable';
import {
  Document,
  Packer,
  Paragraph,
  TextRun,
  Table,
  TableRow,
  TableCell,
  HeadingLevel,
  AlignmentType,
  WidthType,
  ImageRun,
} from 'docx';
import { isTauri } from '@tauri-apps/api/core';
import { prepareDiagramSvg, rasterizeDiagram } from './diagram-export';
import { formatPValue, isDisplayedNumber } from './number-format';

export interface ReportConfig {
  modelName: string;
  subjectLabel?: string;
  calculationName?: string;
  reportTitle?: string;
  renderDiagram?: () => ReactNode;
  studyName?: string;
  datasetName?: string;
  plsResults: any;
  modelSpec?: any;
  analysisResultsMap?: Record<string, any>;
  svgElement?: SVGSVGElement | null;
  getConstructName?: (id: string) => string;
  getIndicatorName?: (id: string) => string;
  includeDiagram?: boolean;
  includeMeasurement?: boolean;
  includeStructural?: boolean;
  includeCollinearity?: boolean;
  includeFit?: boolean;
  includeAdvanced?: boolean;
  includeSettings?: boolean;
  /** Optional report-table title prefixes. When supplied, only matching result sections are exported. */
  sectionFilter?: string[];
  providedSections?: ReportSectionData[];
  formatNumber?: (val: any, decimals?: number) => string;
  formatPValue?: (val: any) => string;
}

export interface ReportSectionData {
  title: string;
  group?: string;
  subtitle?: string;
  headers: string[];
  headerRows?: Array<Array<{ text: string; columns: number; rows: number }>>;
  rows: string[][];
}

/**
 * Sanitizes text for jsPDF's built-in standard Helvetica font (WinAnsiEncoding / 8-bit).
 * Replaces non-ASCII symbols and multi-byte UTF-8 characters (which cause jsPDF font
 * spacing glitches and letter-spreading) with clean, standard ASCII equivalents.
 */
export function sanitizePdfText(str: any): string {
  if (str == null) return '';
  return String(str)
    .replace(/[✓✔]/g, 'Yes')
    .replace(/[✗✘]/g, 'No')
    .replace(/→/g, ' -> ')
    .replace(/←/g, ' <- ')
    .replace(/↔/g, ' <-> ')
    .replace(/≥/g, '>=')
    .replace(/≤/g, '<=')
    .replace(/•/g, '|')
    .replace(/β/g, 'Beta')
    .replace(/α/g, 'Alpha')
    .replace(/ρ_?A/gi, 'rho_A')
    .replace(/ρ_?c/gi, 'rho_c')
    .replace(/ρ/g, 'rho')
    .replace(/λ²/g, 'Loading^2')
    .replace(/λ/g, 'Loading')
    .replace(/χ²/g, 'Chi-Square')
    .replace(/η²/g, 'eta^2')
    .replace(/R²/g, 'R^2')
    .replace(/f²/g, 'f^2')
    .replace(/²/g, '^2')
    .replace(/×/g, 'x')
    .replace(/[—–−]/g, '-')
    .replace(/[“”]/g, '"')
    .replace(/[‘’]/g, "'")
    .replace(/\s{2,}/g, ' ')
    .trim();
}

/**
 * Extracts all report tables and sections from model calculation results.
 */
export function compileReportData(config: ReportConfig): {
  metadata: {
    modelName: string;
    calculationName: string;
    reportTitle: string;
    studyName: string;
    datasetName: string;
    timestamp: string;
    nSamples: number;
    iterations: number;
    converged: boolean;
    isConsistent: boolean;
    weighting: string;
  };
  sections: ReportSectionData[];
} {
  const {
    plsResults,
    modelName,
    studyName = 'Study',
    datasetName = 'Dataset',
    formatNumber = (v: any) => (v != null && Number.isFinite(Number(v)) ? Number(v).toFixed(3) : String(v ?? '-')),
  } = config;
  const fmt = formatNumber;
  const fmtP = config.formatPValue || formatPValue;

  // Resolve Construct Name (Never show raw internal node IDs)
  const getCName = (id: string): string => {
    if (!id) return '';
    if (config.getConstructName) {
      const name = config.getConstructName(id);
      if (name && !name.startsWith('node_') && !name.startsWith('id_')) return name;
    }
    if (config.modelSpec?.constructs && Array.isArray(config.modelSpec.constructs)) {
      const found = config.modelSpec.constructs.find((c: any) => c.id === id || c.name === id);
      if (found?.name && !found.name.startsWith('node_') && !found.name.startsWith('id_')) return found.name;
    }
    if (plsResults?.construct_names?.[id]) {
      const name = plsResults.construct_names[id];
      if (name && !name.startsWith('node_') && !name.startsWith('id_')) return name;
    }
    if (Array.isArray(plsResults?.latent_variables)) {
      const lv = plsResults.latent_variables.find((v: any) => v.id === id || v.name === id);
      if (lv?.name && !lv.name.startsWith('node_') && !lv.name.startsWith('id_')) return lv.name;
    }
    if (id.includes(' x ')) {
      return id.split(' x ').map(part => getCName(part.trim())).join(' x ');
    }
    return id;
  };

  // Resolve Indicator Name (Never show raw internal indicator IDs)
  const getIName = (id: string): string => {
    if (!id) return '';
    if (config.getIndicatorName) {
      const name = config.getIndicatorName(id);
      if (name && !name.startsWith('id_') && !name.startsWith('ind_')) return name;
    }
    if (config.modelSpec?.indicators && Array.isArray(config.modelSpec.indicators)) {
      const found = config.modelSpec.indicators.find((i: any) => i.id === id || i.column === id || i.name === id);
      if (found?.column || found?.name) return found.column || found.name;
    }
    if (plsResults?.indicator_names?.[id]) {
      const name = plsResults.indicator_names[id];
      if (name && !name.startsWith('id_') && !name.startsWith('ind_')) return name;
    }
    return id;
  };

  const metadata = {
    modelName: modelName || 'Model',
    calculationName: config.calculationName || (plsResults?.is_consistent ? 'Consistent PLS-SEM' : 'PLS-SEM'),
    reportTitle: config.reportTitle || 'Results report',
    studyName: studyName || 'Study',
    datasetName: datasetName || 'Dataset',
    timestamp: new Date().toLocaleString(),
    nSamples: plsResults?.n_samples ?? plsResults?.n_observations ?? plsResults?.sample_size ?? 0,
    iterations: plsResults?.iterations ?? 0,
    converged: plsResults?.converged !== false,
    isConsistent: !!plsResults?.is_consistent,
    weighting: plsResults?.settings?.inner_weighting || 'Path',
  };

  const sections: ReportSectionData[] = [];

  if (config.providedSections) {
    const selected = config.sectionFilter ? config.providedSections.filter(section => config.sectionFilter!.includes(section.title)) : config.providedSections;
    return { metadata, sections: selected };
  }

  const moderation = plsResults?.moderation;
  if (!plsResults?.is_mga && Array.isArray(moderation?.moderating_effects) && moderation.moderating_effects.length) {
    const summaries = plsResults?.significance?.parameter_summary || plsResults?.bootstrap?.parameter_summary || {};
    const slopeRows: string[][] = [];
    moderation.moderating_effects.forEach((effect: any) => (effect.simple_slopes || []).forEach((slope: any) => {
      const level = String(slope.moderator_level || '').split(' ')[0];
      const inference = summaries[`simple_slope:${effect.interaction_term}->${effect.target}:${level}`] || {};
      const low = slope.ci_lower ?? inference.ci_lower ?? inference.ci_low;
      const high = slope.ci_upper ?? inference.ci_upper ?? inference.ci_high;
      slopeRows.push([`${getCName(effect.source)} -> ${getCName(effect.target)}`, getCName(effect.moderator), slope.moderator_level || '-', fmt(slope.slope), fmt(slope.standard_error ?? inference.standard_error ?? inference.se), fmtP(slope.p_value ?? inference.p_value), low != null && high != null ? `[${fmt(low)}, ${fmt(high)}]` : '-']);
    }));
    if (slopeRows.length) sections.push({ title: 'Moderation: Conditional Direct Effects', headers: ['Path', 'Moderator', 'Level', 'Slope', 'Std. Error', 'p-Value', 'Confidence Interval'], rows: slopeRows });
    const indirectRows: string[][] = [];
    (moderation.conditional_indirect_effects || []).forEach((effect: any) => (effect.conditional_effects || []).forEach((row: any) => {
      const level = String(row.w_label || '').split(' ')[0];
      const inference = summaries[`cond_indirect:${effect.chain}(${effect.moderator}):${level}`] || {};
      const low = inference.ci_lower ?? inference.ci_low, high = inference.ci_upper ?? inference.ci_high;
      indirectRows.push([String(effect.chain || '').split(/\s*->\s*/).map(getCName).join(' -> '), getCName(effect.moderator), row.w_label || '-', fmt(row.indirect_effect), fmt(inference.standard_error ?? inference.se), fmtP(inference.p_value), low != null && high != null ? `[${fmt(low)}, ${fmt(high)}]` : '-']);
    }));
    if (indirectRows.length) sections.push({ title: 'Moderation: Conditional Indirect Effects', headers: ['Path', 'Moderator', 'Level', 'Indirect Effect', 'Std. Error', 'p-Value', 'Confidence Interval'], rows: indirectRows });
  }

  // 1. Structural Model: Path Coefficients (Direct Effects)
  if (config.includeStructural !== false && plsResults?.structural?.path_coefficients) {
    const rows: string[][] = [];
    const paths = plsResults.structural.path_coefficients || {};
    const f2Map = plsResults.structural.f_squared || {};
    const innerVif = plsResults.structural.inner_vif || {};
    const bootstrapPaths = config.analysisResultsMap?.bootstrap?.structural?.path_coefficients || {};

    Object.entries(paths).forEach(([target, preds]: [string, any]) => {
      Object.entries(preds || {}).forEach(([pred, betaVal]: [string, any]) => {
        const beta = Number(betaVal);
        const f2 = f2Map[target]?.[pred];
        const vif = innerVif[target]?.[pred];
        const boot = bootstrapPaths[target]?.[pred] || {};

        rows.push([
          `${getCName(pred)} -> ${getCName(target)}`,
          fmt(beta),
          boot.mean != null ? fmt(boot.mean) : '-',
          boot.std_error != null ? fmt(boot.std_error) : '-',
          boot.t_statistic != null ? fmt(boot.t_statistic) : '-',
          boot.p_value != null ? fmtP(boot.p_value) : '-',
          f2 != null ? fmt(f2) : '-',
          vif != null ? fmt(vif) : '-',
        ]);
      });
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Path Coefficients (Structural Model - Direct Effects)',
        subtitle: 'Standardized beta coefficients, hypothesis tests, effect sizes (f^2), and inner collinearity (VIF).',
        headers: ['Path', 'Beta', 'Sample Mean', 'Std. Error', 't-Statistic', 'p-Value', 'f^2', 'Inner VIF'],
        rows,
      });
    }
  }

  // 2. Specific Indirect Effects (if mediation analysis was calculated or present in results)
  if (config.includeStructural !== false) {
    const mediationData = config.analysisResultsMap?.mediation || plsResults?.structural?.specific_indirect;
    if (Array.isArray(mediationData) && mediationData.length > 0) {
      const rows: string[][] = [];
      mediationData.forEach((item: any) => {
        const pathStr = Array.isArray(item.path)
          ? item.path.map(getCName).join(' -> ')
          : String(item.path || item.name || '').split('->').map((p: string) => getCName(p.trim())).join(' -> ');
        rows.push([
          pathStr,
          item.beta != null ? fmt(item.beta) : (item.estimate != null ? fmt(item.estimate) : '-'),
          item.mean != null ? fmt(item.mean) : '-',
          item.std_error != null ? fmt(item.std_error) : '-',
          item.t_statistic != null ? fmt(item.t_statistic) : '-',
          item.p_value != null ? fmtP(item.p_value) : '-',
        ]);
      });
      if (rows.length > 0) {
        sections.push({
          title: 'Specific Indirect Effects (Mediation)',
          subtitle: 'Specific indirect path estimates and significance through intermediary mediating constructs.',
          headers: ['Specific Indirect Path', 'Indirect Beta', 'Sample Mean', 'Std. Error', 't-Statistic', 'p-Value'],
          rows,
        });
      }
    }
  }

  // 3. Endogenous Constructs: R-squared and R-squared Adjusted
  if (config.includeStructural !== false && plsResults?.structural?.r_squared) {
    const rows: string[][] = [];
    Object.entries(plsResults.structural.r_squared).forEach(([cid, val]: [string, any]) => {
      const r2 = Number(val);
      const r2Adj = plsResults.structural?.r_squared_adj?.[cid] ?? r2;
      const interp = r2 >= 0.75 ? 'Substantial (>= 0.75)' : r2 >= 0.50 ? 'Moderate (>= 0.50)' : r2 >= 0.25 ? 'Weak (>= 0.25)' : 'Low (< 0.25)';
      rows.push([getCName(cid), fmt(r2), fmt(r2Adj), interp]);
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Explained Variance (R^2 and Adjusted R^2)',
        subtitle: 'Proportion of variance explained for each endogenous latent construct (Hair et al., 2022).',
        headers: ['Endogenous Construct', 'R^2', 'Adjusted R^2', 'Interpretation'],
        rows,
      });
    }
  }

  // 4. Indirect & Total Effects
  if (config.includeStructural !== false && Array.isArray(plsResults?.structural?.effects)) {
    const indirectRows: string[][] = [];
    const totalRows: string[][] = [];

    plsResults.structural.effects.forEach((eff: any) => {
      const pathLabel = `${getCName(eff.from)} -> ${getCName(eff.to)}`;
      if (eff.indirect != null && Number(eff.indirect) !== 0) {
        indirectRows.push([pathLabel, fmt(eff.indirect)]);
      }
      totalRows.push([pathLabel, fmt(eff.direct ?? 0), fmt(eff.indirect ?? 0), fmt(eff.total ?? 0)]);
    });

    if (indirectRows.length > 0) {
      sections.push({
        title: 'Total Indirect Effects',
        subtitle: 'Mediated structural relationships across all intermediary constructs.',
        headers: ['Relationship', 'Total Indirect Effect (Beta)'],
        rows: indirectRows,
      });
    }

    if (totalRows.length > 0) {
      sections.push({
        title: 'Total Effects (Direct + Indirect)',
        subtitle: 'Overall impact of exogenous constructs on target outcomes.',
        headers: ['Relationship', 'Direct Effect', 'Indirect Effect', 'Total Effect'],
        rows: totalRows,
      });
    }
  }

  // 5. Structural Effect Sizes (f-squared)
  if (config.includeStructural !== false && plsResults?.structural?.f_squared) {
    const f2Rows: string[][] = [];
    Object.entries(plsResults.structural.f_squared).forEach(([target, preds]: [string, any]) => {
      Object.entries(preds || {}).forEach(([pred, val]: [string, any]) => {
        const f2 = Number(val);
        const interp = f2 >= 0.35 ? 'Large (>= 0.35)' : f2 >= 0.15 ? 'Medium (>= 0.15)' : f2 >= 0.02 ? 'Small (>= 0.02)' : 'No Effect (< 0.02)';
        f2Rows.push([getCName(pred), getCName(target), fmt(f2), interp]);
      });
    });

    if (f2Rows.length > 0) {
      sections.push({
        title: 'f^2 Effect Sizes',
        subtitle: 'Impact of omitting an exogenous construct on endogenous R^2 (Cohen, 1988: 0.02 small, 0.15 medium, 0.35 large).',
        headers: ['Predictor Construct', 'Target Construct', 'f^2 Effect Size', 'Evaluation'],
        rows: f2Rows,
      });
    }
  }

  // 6. Measurement Model: Construct Reliability and Convergent Validity
  if (config.includeMeasurement !== false && (plsResults?.reliability_and_validity || plsResults?.construct_reliability)) {
    const rv = plsResults.reliability_and_validity || plsResults.construct_reliability || {};
    const rows: string[][] = [];
    const constructs = Array.isArray(plsResults?.latent_variables) ? plsResults.latent_variables : Object.keys(rv.ave || {});

    constructs.forEach((c: any) => {
      const cid = typeof c === 'string' ? c : c.id || c.name;
      const isFormative = typeof c === 'object' && String(c.type || '').toLowerCase() === 'formative';
      const alpha = isFormative ? null : rv.cronbachs_alpha?.[cid];
      const cr = isFormative ? null : rv.composite_reliability?.[cid];
      const rhoA = isFormative ? null : rv.rho_a?.[cid];
      const ave = isFormative ? null : rv.ave?.[cid];

      let evalText = 'Meets criteria';
      if (isFormative) evalText = 'Formative construct (N/A)';
      else if (cr != null && ave != null) {
        if (cr < 0.70 || ave < 0.50) evalText = 'Caution: Below threshold';
      }

      rows.push([
        getCName(cid),
        alpha != null ? fmt(alpha) : '-',
        rhoA != null ? fmt(rhoA) : '-',
        cr != null ? fmt(cr) : '-',
        ave != null ? fmt(ave) : '-',
        evalText,
      ]);
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Construct Reliability and Convergent Validity',
        subtitle: 'Evaluation of internal consistency reliability (Alpha, rho_A, Composite Reliability >= 0.70) and convergent validity (AVE >= 0.50).',
        headers: ['Construct', "Cronbach's Alpha", 'rho_A', 'Composite Reliability (CR)', 'AVE', 'Assessment'],
        rows,
      });
    }
  }

  // 7. Discriminant Validity: HTMT (Heterotrait-Monotrait Ratio)
  if (config.includeMeasurement !== false) {
    const htmt = plsResults?.reliability_and_validity?.htmt || plsResults?.discriminant_validity?.htmt;
    if (htmt && typeof htmt === 'object') {
      const cids = Object.keys(htmt);
      if (cids.length > 0) {
        const rows: string[][] = [];
        for (let i = 0; i < cids.length; i++) {
          for (let j = i + 1; j < cids.length; j++) {
            const c1 = cids[i];
            const c2 = cids[j];
            const val = htmt[c1]?.[c2] ?? htmt[c2]?.[c1];
            if (val !== undefined && val !== null) {
              const num = Number(val);
              const status = num < 0.85 ? 'Established (< 0.85)' : num < 0.90 ? 'Acceptable (< 0.90)' : 'Potential Issue (>= 0.90)';
              rows.push([getCName(c1), getCName(c2), fmt(num), status]);
            }
          }
        }

        if (rows.length > 0) {
          sections.push({
            title: 'Discriminant Validity: Heterotrait-Monotrait Ratio (HTMT)',
            subtitle: 'HTMT values must be strictly below 0.85 (conservative) or 0.90 (liberal) to confirm discriminant validity (Henseler et al., 2015).',
            headers: ['Construct 1', 'Construct 2', 'HTMT Ratio', 'Evaluation (< 0.85 / 0.90)'],
            rows,
          });
        }
      }
    }
  }

  // 8. Discriminant Validity: Fornell-Larcker Criterion
  if (config.includeMeasurement !== false) {
    const fl = plsResults?.reliability_and_validity?.fornell_larcker || plsResults?.discriminant_validity?.fornell_larcker;
    if (fl && typeof fl === 'object') {
      const cids = Object.keys(fl);
      if (cids.length > 0) {
        const headers = ['Construct', ...cids.map(getCName)];
        const rows: string[][] = [];

        cids.forEach(rId => {
          const rowCells = [getCName(rId)];
          cids.forEach(cId => {
            const val = fl[rId]?.[cId] ?? fl[cId]?.[rId];
            rowCells.push(val != null ? fmt(val) : '-');
          });
          rows.push(rowCells);
        });

        sections.push({
          title: 'Discriminant Validity: Fornell-Larcker Criterion',
          subtitle: 'The square root of AVE (on diagonal) must be strictly greater than inter-construct correlations (Fornell & Larcker, 1981).',
          headers,
          rows,
        });
      }
    }
  }

  // 9. Discriminant Validity: Cross Loadings
  if (config.includeMeasurement !== false) {
    const cross = plsResults?.measurement?.cross_loadings || plsResults?.reliability_and_validity?.cross_loadings;
    if (cross && typeof cross === 'object') {
      const indKeys = Object.keys(cross);
      if (indKeys.length > 0) {
        const cids = Array.from(new Set(indKeys.flatMap(k => Object.keys(cross[k] || {}))));
        if (cids.length > 0) {
          const headers = ['Indicator', ...cids.map(getCName)];
          const rows: string[][] = [];

          indKeys.forEach(iid => {
            const rowCells = [getIName(iid)];
            cids.forEach(cid => {
              const val = cross[iid]?.[cid];
              rowCells.push(val != null ? fmt(val) : '-');
            });
            rows.push(rowCells);
          });

          sections.push({
            title: 'Discriminant Validity: Cross Loadings',
            subtitle: 'Indicator loadings on their assigned construct should be higher than all cross-loadings on other constructs.',
            headers,
            rows,
          });
        }
      }
    }
  }

  // 10. Measurement Model: Outer Loadings and Indicator Reliability
  if (config.includeMeasurement !== false && plsResults?.measurement?.outer_loadings) {
    const loadings = plsResults.measurement.outer_loadings;
    const rows: string[][] = [];

    Object.entries(loadings).forEach(([cid, inds]: [string, any]) => {
      Object.entries(inds || {}).forEach(([iid, val]: [string, any]) => {
        const load = Number(val);
        const rel = plsResults.measurement?.indicator_reliability?.[cid]?.[iid] ?? load * load;
        const interp = load >= 0.708 ? 'Acceptable (>= 0.708)' : load >= 0.50 ? 'Marginal (0.50-0.70)' : 'Review / Drop (< 0.50)';
        rows.push([getCName(cid), getIName(iid), fmt(load), fmt(rel), interp]);
      });
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Outer Loadings and Indicator Reliability',
        subtitle: 'Standardized indicator outer loadings and reliability (squared loading >= 0.50).',
        headers: ['Construct', 'Indicator', 'Outer Loading', 'Indicator Reliability (Loading^2)', 'Assessment'],
        rows,
      });
    }
  }

  // 11. Measurement Model: Outer Weights
  if (config.includeMeasurement !== false && plsResults?.measurement?.outer_weights) {
    const weights = plsResults.measurement.outer_weights;
    const rows: string[][] = [];

    Object.entries(weights).forEach(([cid, inds]: [string, any]) => {
      Object.entries(inds || {}).forEach(([iid, val]: [string, any]) => {
        const w = Number(val);
        rows.push([getCName(cid), getIName(iid), fmt(w)]);
      });
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Outer Weights',
        subtitle: 'Relative contribution of indicators to their respective construct scores.',
        headers: ['Construct', 'Indicator', 'Outer Weight'],
        rows,
      });
    }
  }

  // 12. Multicollinearity: Inner Model VIF
  if (config.includeCollinearity !== false && plsResults?.structural?.inner_vif) {
    const rows: string[][] = [];
    Object.entries(plsResults.structural.inner_vif).forEach(([target, preds]: [string, any]) => {
      Object.entries(preds || {}).forEach(([pred, val]: [string, any]) => {
        const vif = Number(val);
        const ok = vif < 3.3;
        rows.push([
          getCName(target),
          getCName(pred),
          fmt(vif),
          ok ? 'No Collinearity Issue (VIF < 3.3)' : 'Potential Multicollinearity (VIF >= 3.3)',
        ]);
      });
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Inner Model Collinearity (Inner VIF)',
        subtitle: 'Multicollinearity diagnostics among predictor constructs of endogenous variables (threshold < 3.3 / 5.0).',
        headers: ['Target Construct', 'Predictor Construct', 'Inner VIF', 'Evaluation'],
        rows,
      });
    }
  }

  // 13. Multicollinearity: Outer Model VIF
  if (config.includeCollinearity !== false && plsResults?.measurement?.outer_vif) {
    const rows: string[][] = [];
    Object.entries(plsResults.measurement.outer_vif).forEach(([cid, vifs]: [string, any]) => {
      Object.entries(vifs || {}).forEach(([iid, val]: [string, any]) => {
        const vif = Number(val);
        const ok = vif < 3.3;
        rows.push([
          getCName(cid),
          getIName(iid),
          fmt(vif),
          ok ? 'No Collinearity Issue (VIF < 3.3)' : 'Potential Multicollinearity (VIF >= 3.3)',
        ]);
      });
    });

    if (rows.length > 0) {
      sections.push({
        title: 'Outer Model Collinearity (Outer VIF)',
        subtitle: 'Multicollinearity diagnostics among indicator items for formative and reflective constructs (threshold < 3.3 / 5.0).',
        headers: ['Construct', 'Indicator', 'Outer VIF', 'Evaluation'],
        rows,
      });
    }
  }

  // 14. Model Fit & Quality Criteria
  if (config.includeFit !== false) {
    const fit = plsResults?.fit || plsResults?.model_fit;
    if (fit && typeof fit === 'object') {
      const sat = fit.saturated_model || fit.saturated || {};
      const est = fit.estimated_model || fit.estimated || {};
      const rows = [
        ['SRMR (Standardized Root Mean Square Residual)', sat.srmr != null ? fmt(sat.srmr) : (fit.srmr != null ? fmt(fit.srmr) : '-'), est.srmr != null ? fmt(est.srmr) : '-', '< 0.08 indicates good model fit'],
        ['d_ULS (Unweighted Least Squares discrepancy)', sat.d_uls != null ? fmt(sat.d_uls) : (fit.d_uls != null ? fmt(fit.d_uls) : '-'), est.d_uls != null ? fmt(est.d_uls) : '-', 'Lower is better (< HI95)'],
        ['d_G (Geodesic discrepancy)', sat.d_g != null ? fmt(sat.d_g) : (fit.d_g != null ? fmt(fit.d_g) : '-'), est.d_g != null ? fmt(est.d_g) : '-', 'Lower is better (< HI95)'],
        ['Chi-Square', sat.chi_square != null ? fmt(sat.chi_square) : (fit.chi_square != null ? fmt(fit.chi_square) : '-'), est.chi_square != null ? fmt(est.chi_square) : '-', 'Reference baseline metric'],
        ['NFI (Normed Fit Index)', sat.nfi != null ? fmt(sat.nfi) : (fit.nfi != null ? fmt(fit.nfi) : '-'), est.nfi != null ? fmt(est.nfi) : '-', '> 0.90 indicates acceptable fit'],
      ];

      sections.push({
        title: 'Model Fit Criteria',
        subtitle: 'Evaluation of exact and approximate model fit for saturated and estimated structural models (Henseler et al., 2016).',
        headers: ['Fit Metric', 'Saturated Model', 'Estimated Model', 'Guideline / Benchmark'],
        rows,
      });
    }
  }

  // 15. Execution Settings and Run Details
  if (config.includeSettings !== false) {
    const settings = plsResults?.settings || {};
    const rows = [
      ['Estimation Algorithm', plsResults?.is_consistent ? 'Consistent PLS (PLSc)' : 'Partial Least Squares (PLS)'],
      ['Structural Weighting Scheme', String(settings.inner_weighting || 'Path weighting').toUpperCase()],
      ['Maximum PLS Iterations', String(settings.max_iter || 300)],
      ['Convergence Tolerance', String(settings.tolerance || '1.0e-7')],
      ['Actual Iterations to Convergence', String(plsResults?.iterations || '-')],
      ['Convergence Status', plsResults?.converged !== false ? 'Converged successfully' : 'Did not converge'],
      ['Sample Size (Observations N)', String(plsResults?.n_samples || '-')],
      ['Missing Value Treatment', String(settings.missing_treatment || 'Indicator mean replacement')],
      ['Report Generation Date', metadata.timestamp],
    ];

    sections.push({
      title: 'Algorithm & Execution Settings',
      subtitle: 'Complete technical run parameters and convergence diagnostics.',
      headers: ['Configuration Parameter', 'Value'],
      rows,
    });
  }

  // Bootstrap output is only a selectable report section after a bootstrap run.
  const bootstrapPaths = plsResults?.significance?.paths || config.analysisResultsMap?.bootstrap?.paths;
  if (Array.isArray(bootstrapPaths) && bootstrapPaths.length) {
    sections.push({
      title: 'Bootstrapping: Path Coefficients',
      headers: ['Path', 'Original', 'Sample Mean', 'Std. Error', 't-Statistic', 'p-Value', 'Confidence Interval'],
      rows: bootstrapPaths.map((path: any) => [
        `${getCName(path.from)} -> ${getCName(path.to)}`,
        fmt(path.original), fmt(path.mean), fmt(path.se ?? path.std_error), fmt(path.t_stat ?? path.t_statistic), fmtP(path.p_value),
        path.ci_low != null || path.ci_high != null ? `[${fmt(path.ci_low)}, ${fmt(path.ci_high)}]` : '-',
      ]),
    });
  }
  const bootstrapOuterLoadings = plsResults?.significance?.loadings || plsResults?.significance?.outer_loadings
    || config.analysisResultsMap?.bootstrap?.outer_loadings;
  if (Array.isArray(bootstrapOuterLoadings) && bootstrapOuterLoadings.length) {
    sections.push({
      title: 'Bootstrapping: Outer Loadings',
      headers: ['Construct', 'Indicator', 'Original', 'Sample Mean', 'Std. Error', 't-Statistic', 'p-Value', 'Confidence Interval'],
      rows: bootstrapOuterLoadings.map((loading: any) => [
        getCName(loading.construct ?? loading.latent_variable ?? loading.block),
        getIName(loading.indicator ?? loading.item ?? loading.manifest_variable),
        fmt(loading.original ?? loading.estimate ?? loading.loading),
        fmt(loading.mean ?? loading.sample_mean),
        fmt(loading.se ?? loading.std_error),
        fmt(loading.t_stat ?? loading.t_statistic),
        fmtP(loading.p_value),
        loading.ci_low != null || loading.ci_high != null ? `[${fmt(loading.ci_low)}, ${fmt(loading.ci_high)}]` : '-',
      ]),
    });
  }

  // MGA sections are present only for an MGA result and retain the report's group-specific rows.
  const mga = plsResults?.mga_report;
  if (plsResults?.is_mga && mga) {
    const addMgaSection = (title: string, rows: any[] | undefined) => {
      if (!Array.isArray(rows) || !rows.length) return;
      sections.push({
        title: `MGA: ${title}`,
        headers: ['Parameter', mga.groupAName || 'Group A', mga.groupBName || 'Group B', 'Difference', 'p-Value'],
        rows: rows.map(row => [row.parameter || row.key || '-', fmt(row.originalA), fmt(row.originalB), fmt(row.difference ?? row.originalDifference), fmtP(row.parametricP ?? row.pValue)]),
      });
    };
    addMgaSection('Path coefficients', mga.pathCoefficients);
    addMgaSection('Total indirect effects', mga.totalIndirectEffects);
    addMgaSection('Specific indirect effects', mga.specificIndirectEffects);
    addMgaSection('Total effects', mga.totalEffects);
    addMgaSection('Outer loadings', mga.outerLoadings);
    addMgaSection('Outer weights', mga.outerWeights);
  }

  const filteredSections = config.sectionFilter
    ? sections.filter(section => config.sectionFilter!.includes(section.title))
    : sections;
  return { metadata, sections: filteredSections };
}

/**
 * Generates a clean PNG Data URL from the live SVG model canvas with true full bounding box.
 */
async function captureDiagramDataUrl(svgElement: SVGSVGElement | null): Promise<{ dataUrl: string; width: number; height: number } | null> {
  if (!svgElement) return null;
  try {
    const bounds = svgElement.getBoundingClientRect();
    const width = Math.max(Math.round(bounds.width), 800);
    const height = Math.max(Math.round(bounds.height), 500);

    const prepared = prepareDiagramSvg(svgElement, {
      width,
      height,
      appearance: 'color',
      background: 'white',
      includeIndicators: true,
    });

    const finalW = Number(prepared.getAttribute('width')) || width;
    const finalH = Number(prepared.getAttribute('height')) || height;

    const svgBlob = new Blob([new XMLSerializer().serializeToString(prepared)], { type: 'image/svg+xml;charset=utf-8' });
    const rasterBlob = await rasterizeDiagram(svgBlob, finalW * 2, finalH * 2, 'png');

    return new Promise(resolve => {
      const reader = new FileReader();
      reader.onloadend = () => {
        resolve({
          dataUrl: reader.result as string,
          width: finalW,
          height: finalH,
        });
      };
      reader.onerror = () => resolve(null);
      reader.readAsDataURL(rasterBlob);
    });
  } catch (err) {
    console.warn('Could not rasterize diagram for report:', err);
    return null;
  }
}

async function reportDiagram(config: ReportConfig) {
  if (config.includeDiagram === false) return null;
  if (config.svgElement) return captureDiagramDataUrl(config.svgElement);
  if (!config.renderDiagram) return null;
  const { renderToStaticMarkup } = await import('react-dom/server');
  const holder = document.createElement('div');
  holder.style.cssText = 'position:fixed;left:-10000px;top:0;width:880px;height:560px;pointer-events:none';
  holder.innerHTML = renderToStaticMarkup(config.renderDiagram());
  document.body.appendChild(holder);
  try {
    return await captureDiagramDataUrl(holder.querySelector('svg'));
  } finally {
    holder.remove();
  }
}

/**
 * Downloads or saves a file across Web and Desktop (Tauri).
 */
async function saveReportFile(blob: Blob, filename: string, filterName: string, ext: string): Promise<boolean> {
  if (isTauri()) {
    try {
      const { save } = await import('@tauri-apps/plugin-dialog');
      const destination = await save({
        defaultPath: filename,
        filters: [{ name: filterName, extensions: [ext] }],
      });
      if (!destination) return false;
      const { writeFile } = await import('@tauri-apps/plugin-fs');
      await writeFile(destination, new Uint8Array(await blob.arrayBuffer()));
      return true;
    } catch (err) {
      console.warn('Tauri save failed, falling back to browser download:', err);
    }
  }

  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  return true;
}

/**
 * ═══ EXPORT PDF REPORT ═══
 * Generates a publication-quality PDF report with cover, diagram, and all tables.
 */
export async function buildPdfReport(config: ReportConfig) {
  const { metadata, sections } = compileReportData(config);
  const diagram = await reportDiagram(config);
  const { registerPdfTableFonts, pdfTableFont } = await import('./pdfReportFonts');
  const doc = new jsPDF({ unit: 'pt', format: 'a4', putOnlyUsedFonts: true });
  registerPdfTableFonts(doc);
  const width = doc.internal.pageSize.getWidth();
  const height = doc.internal.pageSize.getHeight();
  const margin = 54;
  const textWidth = width - 2 * margin;
  const pageNumber = () => doc.getCurrentPageInfo().pageNumber;
  const color = (muted = false) => doc.setTextColor(muted ? '#615a71' : '#201c31');
  const wrap = (text: string, max = textWidth) => doc.splitTextToSize(sanitizePdfText(text), max) as string[];
  const entries = [
    ...(diagram ? [{ title: 'Model diagram', page: 0 }] : []),
    ...sections.map((section, index) => ({ title: `Table ${index + 1}. ${section.title}`, page: 0 })),
  ];
  doc.setProperties({ title: sanitizePdfText(`${metadata.modelName} - ${metadata.reportTitle}`), author: 'StatSEM', subject: metadata.calculationName });
  doc.addImage(reportLogo, 'PNG', margin, 72, 35, 35);
  doc.setFont('helvetica', 'bold').setFontSize(16).setTextColor('#5339a5');
  doc.text('StatSEM', margin + 48, 94);
  doc.setDrawColor('#5e469e').setLineWidth(1.2).line(margin, 120, width - margin, 120);
  doc.setFont('times', 'bold').setFontSize(29);
  color();
  const title = wrap(metadata.modelName);
  doc.text(title, margin, 170);
  let y = 170 + title.length * 34;
  doc.setFont('times', 'italic').setFontSize(17);
  for (const line of wrap(metadata.reportTitle)) { doc.text(line, margin, y); y += 21; }
  y += 24;
  const metadataFields: Array<[string, string | number]> = [
    ['Calculation', metadata.calculationName], ['Study', metadata.studyName], ['Dataset', metadata.datasetName],
    ['Generated', metadata.timestamp], ['Tables', sections.length],
    ...(metadata.nSamples ? [['Observations', metadata.nSamples] as [string, number]] : []),
  ];
  for (const [label, value] of metadataFields) {
    if (y > height - 100) { doc.addPage(); y = 78; }
    doc.setFont('helvetica', 'bold').setFontSize(10);
    doc.text(label, margin, y);
    doc.setFont('times', 'normal').setFontSize(12);
    const lines = wrap(String(value), textWidth - 108);
    doc.text(lines, margin + 108, y);
    y += Math.max(25, lines.length * 15 + 9);
  }

  // Reserve the contents pages, then populate each link with the actual destination.
  const contents: Array<{ entry: typeof entries[number]; page: number; y: number; lines: string[] }> = [];
  if (entries.length) {
    doc.addPage();
    y = 118;
    for (const entry of entries) {
      doc.setFont('times', 'normal').setFontSize(12);
      const lines = wrap(entry.title, textWidth - 54);
      const rowHeight = Math.max(21, 15 * lines.length + 6);
      if (y + rowHeight > height - 65) { doc.addPage(); y = 118; }
      contents.push({ entry, page: pageNumber(), y, lines });
      y += rowHeight;
    }
  }

  if (diagram) {
    doc.addPage();
    entries[0].page = pageNumber();
    doc.setFont('times', 'bold').setFontSize(12);
    color();
    doc.text('Figure 1', margin, 78);
    doc.setFont('times', 'italic');
    doc.text('Model diagram', margin, 98);
    const scale = Math.min(textWidth / diagram.width, (height - 170) / diagram.height);
    const w = diagram.width * scale;
    doc.addImage(diagram.dataUrl, 'PNG', (width - w) / 2, 120, w, diagram.height * scale, undefined, 'FAST');
  }

  let landscape: boolean | undefined;
  y = 78;
  sections.forEach((section, index) => {
    const wide = section.headers.length > 10;
    const orientation = wide ? 'landscape' : 'portrait';
    if (landscape !== wide) {
      doc.addPage('a4', orientation);
      landscape = wide;
      y = 78;
    }
    const tablePageHeight = doc.internal.pageSize.getHeight();
    const tableWidth = doc.internal.pageSize.getWidth() - 2 * margin;
    doc.setFont('times', 'italic').setFontSize(12);
    const caption = wrap(section.title, tableWidth);
    // Leave room for the caption, column headers, and at least a data row.
    if (y + caption.length * 15 + 79 > tablePageHeight - 56) { doc.addPage('a4', orientation); y = 78; }
    entries[index + Number(!!diagram)].page = pageNumber();
    color();
    doc.setFont('times', 'bold').setFontSize(12);
    doc.text(`Table ${index + 1}`, margin, y);
    doc.setFont('times', 'italic');
    doc.text(caption, margin, y + 16);
    const columnCount = section.headers.length;
    const stubWidth = columnCount > 1 ? Math.min(145, tableWidth / 3) : tableWidth;
    const dataWidth = Math.max(58, (tableWidth - stubWidth) / Math.max(1, columnCount - 1));
    autoTable(doc, {
      startY: y + 20 + caption.length * 15,
      head: [section.headers],
      body: section.rows,
      margin: { left: margin, right: margin, top: 72, bottom: 54 },
      theme: 'plain',
      showHead: 'everyPage',
      rowPageBreak: 'avoid',
      horizontalPageBreak: stubWidth + dataWidth * (columnCount - 1) > tableWidth + 0.01,
      horizontalPageBreakRepeat: /^(target|indicator)\b/i.test(section.headers[1] || '') ? [0, 1]
        : section.headers.length > 1 ? 0 : undefined,
      willDrawPage: () => {
        if (pageNumber() === entries[index + Number(!!diagram)].page) return;
        doc.setFont('times', 'italic').setFontSize(10);
        color(true);
        doc.text(`Table ${index + 1} (continued)`, margin, 61);
      },
      styles: { font: pdfTableFont, fontSize: 9, textColor: [32, 28, 49], cellPadding: { top: 4, right: 6, bottom: 4, left: 6 }, overflow: 'linebreak' },
      headStyles: { fontStyle: 'bold', halign: 'center', lineWidth: { top: 0.6, bottom: 0.5 }, lineColor: [82, 76, 94] },
      didParseCell: ({ cell, section: kind, row, column }) => {
        // Use identical widths for headings and body so horizontal page breaks
        // account for repeated columns and cell text wraps within its own column.
        cell.styles.cellWidth = column.index === 0 ? stubWidth : dataWidth;
        if (kind !== 'body') return;
        if (column.index > 0 || isDisplayedNumber(String(cell.raw))) cell.styles.halign = 'center';
        if (row.index === section.rows.length - 1) {
          cell.styles.lineWidth = { bottom: 0.6 };
          cell.styles.lineColor = [82, 76, 94];
        }
      },
    });
    y = (doc as typeof doc & { lastAutoTable: { finalY: number } }).lastAutoTable.finalY + 24;
    if (section.subtitle) {
      doc.setFont('times', 'italic').setFontSize(9);
      const note = wrap(`Note. ${section.subtitle}`, tableWidth);
      if (y + note.length * 12 > tablePageHeight - 54) { doc.addPage('a4', orientation); y = 76; }
      color(true);
      doc.text(note, margin, y - 6);
      y += note.length * 12 + 5;
    }
  });

  for (const page of new Set(contents.map(row => row.page))) {
    doc.setPage(page);
    doc.setFont('times', 'bold').setFontSize(24);
    color();
    doc.text('Contents', margin, 79);
  }
  for (const { entry, page, y: baseline, lines } of contents) {
    doc.setPage(page);
    doc.setFont('times', 'normal').setFontSize(12).setTextColor('#5339a5');
    doc.text(lines, margin, baseline);
    doc.text(String(entry.page), width - margin, baseline, { align: 'right' });
    doc.link(margin, baseline - 12, textWidth, lines.length * 15 + 4, { pageNumber: entry.page });
    doc.outline.add(null, sanitizePdfText(entry.title), { pageNumber: entry.page });
  }
  const total = doc.getNumberOfPages();
  for (let page = 1; page <= total; page++) {
    doc.setPage(page);
    const pageWidth = doc.internal.pageSize.getWidth();
    const pageHeight = doc.internal.pageSize.getHeight();
    doc.setFont('helvetica', 'normal').setFontSize(9);
    color(true);
    if (page > 1) {
      doc.addImage(reportLogo, 'PNG', margin, 24, 13, 13);
      doc.text('StatSEM', margin + 19, 35);
      doc.text(wrap(metadata.calculationName, pageWidth - 2 * margin - 85)[0] || '', pageWidth - margin, 35, { align: 'right' });
      doc.setDrawColor('#dfdae8').setLineWidth(0.5).line(margin, 43, pageWidth - margin, 43);
    }
    doc.text(`Page ${page} of ${total}`, pageWidth - margin, pageHeight - 27, { align: 'right' });
  }
  return doc;
}

export async function exportPdfReport(config: ReportConfig): Promise<boolean> {
  const doc = await buildPdfReport(config);
  return saveReportFile(doc.output('blob'), resultFileName(config, 'pdf'), 'PDF document', 'pdf');
}

/**
 * ═══ EXPORT WORD (DOCX) REPORT ═══
 * Generates an editable Microsoft Word document (.docx) with formatted tables and diagram.
 */
export async function exportDocxReport(config: ReportConfig): Promise<boolean> {
  const { metadata, sections } = compileReportData(config);
  const diagram = await reportDiagram(config);
  const diagramBytes = diagram && Uint8Array.from(atob(diagram.dataUrl.split(',')[1]), char => char.charCodeAt(0));
  const diagramScale = diagram ? Math.min(540 / diagram.width, 400 / diagram.height) : 1;

  const docChildren: any[] = [];

  // Title & Metadata
  docChildren.push(
    new Paragraph({
      text: `StatSEM · ${metadata.reportTitle}`,
      heading: HeadingLevel.TITLE,
      alignment: AlignmentType.LEFT,
      spacing: { after: 120 },
    }),
    new Paragraph({
      children: [
        new TextRun({ text: `${config.subjectLabel || 'Model'}: `, bold: true }),
        new TextRun({ text: `${metadata.modelName}   ` }),
        new TextRun({ text: `Study: `, bold: true }),
        new TextRun({ text: `${metadata.studyName}   ` }),
        new TextRun({ text: `Dataset: `, bold: true }),
        new TextRun({ text: `${metadata.datasetName}` }),
      ],
      spacing: { after: 80 },
    }),
    new Paragraph({
      children: [
        new TextRun({ text: `Date Generated: `, bold: true }),
        new TextRun({ text: `${metadata.timestamp}   ` }),
        ...(metadata.nSamples ? [
          new TextRun({ text: 'Sample Size (N): ', bold: true }),
          new TextRun({ text: `${metadata.nSamples}   ` }),
        ] : []),
        new TextRun({ text: 'Calculation: ', bold: true }),
        new TextRun({ text: metadata.calculationName }),
      ],
      spacing: { after: 200 },
    })
  );

  // Embedded Diagram
  if (diagramBytes) {
    const docxWidth = Math.round(diagram!.width * diagramScale);
    const docxHeight = Math.round(diagram!.height * diagramScale);
    docChildren.push(
      new Paragraph({
        text: 'Model Diagram',
        heading: HeadingLevel.HEADING_2,
        spacing: { before: 200, after: 100 },
      }),
      new Paragraph({
        children: [
          new ImageRun({
            type: 'png',
            data: diagramBytes,
            transformation: { width: docxWidth, height: docxHeight },
          }),
        ],
        spacing: { after: 240 },
      })
    );
  }

  // Sections and Tables
  sections.forEach((sec, idx) => {
    docChildren.push(
      new Paragraph({
        text: `${idx + 1}. ${sec.title}`,
        heading: HeadingLevel.HEADING_1,
        spacing: { before: 240, after: 60 },
      })
    );

    if (sec.subtitle) {
      docChildren.push(
        new Paragraph({
          children: [new TextRun({ text: sec.subtitle, italics: true, color: '64748B' })],
          spacing: { after: 120 },
        })
      );
    }

    const tableRows: TableRow[] = [];

    // Header row
    if (sec.headers.length > 0) {
      tableRows.push(
        new TableRow({
          tableHeader: true,
          children: sec.headers.map(
            h =>
              new TableCell({
                children: [new Paragraph({ children: [new TextRun({ text: h, bold: true, color: 'FFFFFF' })] })],
                shading: { fill: '1E293B' },
                margins: { top: 120, bottom: 120, left: 140, right: 140 },
              })
          ),
        })
      );
    }

    // Data rows
    sec.rows.forEach((r, rIdx) => {
      const bg = rIdx % 2 === 1 ? 'F8FAFC' : 'FFFFFF';
      tableRows.push(
        new TableRow({
          children: r.map(
            (c, cIdx) =>
              new TableCell({
                children: [
                  new Paragraph({
                    children: [new TextRun({ text: c, bold: cIdx === 0 })],
                    alignment: cIdx === 0 && !isDisplayedNumber(c) ? AlignmentType.LEFT : AlignmentType.CENTER,
                  }),
                ],
                shading: { fill: bg },
                margins: { top: 100, bottom: 100, left: 140, right: 140 },
              })
          ),
        })
      );
    });

    docChildren.push(
      new Table({
        rows: tableRows,
        width: { size: 100, type: WidthType.PERCENTAGE },
      })
    );

    docChildren.push(new Paragraph({ text: '', spacing: { after: 180 } }));
  });

  const doc = new Document({
    sections: [
      {
        properties: {},
        children: docChildren,
      },
    ],
  });

  const blob = await Packer.toBlob(doc);
  return saveReportFile(blob, resultFileName(config, 'docx'), 'Word document', 'docx');
}

function reportFileStem(value: string) {
  return value.replace(/[\\/:*?"<>|\s]+/g, '_').slice(0, 128) || 'Results';
}

function resultFileName(config: ReportConfig, extension: string) {
  return `${reportFileStem(config.modelName)}_${reportFileStem(config.reportTitle || 'Results report')}.${extension}`;
}

/** CSV cell with quoting and spreadsheet formula-injection protection. */
export function csvCell(value: string | number) {
  let text = String(value ?? '');
  if (/^\s*[=+@-]/.test(text) && !/^\s*[-+]?\d+(?:[.,]\d+)?%?\s*$/.test(text)) text = `'${text}`;
  return /[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
}

export function resultTablesCsv(sections: ReportSectionData[]): string {
  if (sections.length === 1) {
    return [sections[0].headers, ...sections[0].rows].map(row => row.map(csvCell).join(',')).join('\r\n');
  }
  const records = ['Table,Row,Column,Value'];
  for (const table of sections) table.rows.forEach((row, index) => {
    row.forEach((cell, column) => records.push([table.title, index + 1, table.headers[column], cell].map(csvCell).join(',')));
  });
  return records.join('\r\n');
}

export async function buildResultsWorkbook(config: ReportConfig) {
  const { default: ExcelJS } = await import('exceljs');
  const { metadata, sections } = compileReportData(config);
  const workbook = new ExcelJS.Workbook();
  workbook.creator = 'StatSEM';
  workbook.title = metadata.modelName;
  const index = sections.length > 1 ? workbook.addWorksheet('Index') : null;
  const used = new Set(['index']);
  index?.addRow(['Result table', 'Group', 'Rows']);
  for (const [order, section] of sections.entries()) {
    const base = section.title.replace(/[\\/?*:[\]]/g, '').replace(/^'+|'+$/g, '').trim() || `Table ${order + 1}`;
    let name = base.slice(0, 31).replace(/'+$/g, '');
    for (let i = 2; used.has(name.toLowerCase()) || name.toLowerCase() === 'history'; i++) {
      const suffix = ` ${i}`;
      name = base.slice(0, 31 - suffix.length) + suffix;
    }
    used.add(name.toLowerCase());
    const sheet = workbook.addWorksheet(name, { views: [{ state: 'frozen', ySplit: 1 }] });
    sheet.addRow(section.headers);
    section.rows.forEach(row => sheet.addRow(row));
    if (section.headers.length) sheet.autoFilter = { from: 'A1', to: { row: 1, column: section.headers.length } };
    index?.addRow([{ text: section.title, hyperlink: `#'${name.replaceAll("'", "''")}'!A1` }, section.group || 'Results', section.rows.length]);
  }
  workbook.eachSheet(sheet => {
    sheet.getRow(1).font = { bold: true, color: { argb: 'FFFFFFFF' } };
    sheet.getRow(1).fill = { type: 'pattern', pattern: 'solid', fgColor: { argb: 'FF38305A' } };
    sheet.columns.forEach(column => {
      let width = 12;
      column.eachCell?.({ includeEmpty: false }, cell => { width = Math.max(width, Math.min(55, cell.text.length + 3)); });
      column.width = width;
    });
  });
  return workbook;
}

export async function exportResultFile(config: ReportConfig, format: 'csv' | 'excel' | 'html'): Promise<boolean> {
  const { metadata, sections } = compileReportData(config);
  if (format === 'csv') return saveReportFile(new Blob(['\ufeff', resultTablesCsv(sections)], { type: 'text/csv;charset=utf-8' }),
    resultFileName(config, 'csv'), 'CSV document', 'csv');
  if (format === 'excel') {
    const workbook = await buildResultsWorkbook(config);
    const bytes = await workbook.xlsx.writeBuffer();
    return saveReportFile(new Blob([bytes], { type: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet' }),
      resultFileName(config, 'xlsx'), 'Excel workbook', 'xlsx');
  }
  const diagram = await reportDiagram(config);
  const html = createHtmlReport({ metadata, sections, logo: reportLogo, diagram: diagram?.dataUrl });
  return saveReportFile(new Blob([html], { type: 'text/html;charset=utf-8' }), resultFileName(config, 'html'), 'HTML report', 'html');
}
