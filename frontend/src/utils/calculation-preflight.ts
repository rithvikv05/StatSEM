import type { ModelSpec } from './api';
import type { DataGroup } from '../mga/types';
import { getGroupRows } from '../mga/groupUtils';

export type PreflightIssue = {
  message: string;
  severity?: 'warning';
  action?: 'data' | 'settings' | 'groups';
  constructId?: string;
};

type DataOptions = {
  missing: 'mean' | 'listwise' | 'casewise' | 'none' | 'pairwise';
  selectedGroupId?: string | null;
  filter?: { column: string; value: string | number | boolean } | null;
  groupColumn?: string;
  weightColumn?: string | null;
  weightAfterListwise?: boolean;
  policy?: 'pls' | 'strict' | 'by-construct' | 'setup-only';
  minimum?: number;
  moreCasesThanIndicators?: boolean;
  excludeControls?: boolean;
  ignoreSmallBlocks?: number;
  meanUnavailable?: boolean;
};

const number = (value: unknown): number => {
  if (typeof value === 'number' || typeof value === 'boolean') return Number(value);
  if (typeof value === 'string' && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(value.trim())) return Number(value);
  return NaN;
};

const missingCell = (value: unknown, numeric: number) =>
  value == null || (typeof value === 'string' && !value.trim()) || numeric === -99;

export function inspectCalculation(spec: ModelSpec | undefined, columns: string[], rows: unknown[][], groups: DataGroup[], options: DataOptions) {
  const issues: PreflightIssue[] = [];
  const constructs = spec?.constructs ?? [];
  if (!constructs.length) issues.push({ message: 'Add a construct to the model canvas.' });
  if (!columns.length) issues.push({ message: 'Select a dataset for this model.', action: 'data' });
  const columnIndex = new Map(columns.map((column, index) => [column, index]));
  const indicatorColumns = new Map(spec?.indicators?.map(({ id, column }) => [id, column]));
  const blocks = constructs.map(construct => {
    const positions = new Set<number>();
    if (!construct.indicators.length) {
      issues.push({ message: `Construct “${construct.name}” has no indicators.`, constructId: construct.id });
    }
    for (const id of construct.indicators) {
      const column = indicatorColumns.get(id) ?? id;
      const index = columnIndex.get(column);
      if (index !== undefined) positions.add(index);
      else if (columns.length) issues.push({ message: `Indicator “${column}” is missing from the dataset.`, constructId: construct.id });
    }
    return [...positions];
  });
  const ids = new Set(constructs.map(({ id }) => id));
  if (spec?.paths.some(({ from, to }) => !ids.has(from) || !ids.has(to))) {
    issues.push({ message: 'A path references a construct that is missing from the model.' });
  }

  if (options.missing === 'pairwise') issues.push({ message: 'Choose a supported missing-data treatment.', action: 'data' });
  const group = groups.find(candidate => candidate.id === options.selectedGroupId);
  if (options.selectedGroupId && !group) issues.push({ message: 'The selected data group is unavailable. Choose another group.', action: 'data' });
  if (issues.length || !rows.length || options.policy === 'setup-only') {
    return { issues, summary: rows.length && columns.length ? `${rows.length.toLocaleString()} dataset cases` : '' };
  }

  let selected = group ? getGroupRows(columns, rows, group).rows : rows;
  const filter = group?.terms?.length === 1 && group.terms[0].operator === 'is equal to'
    ? { column: group.terms[0].column, value: group.terms[0].value1 }
    : options.filter;
  if (filter) {
    const index = columnIndex.get(filter.column);
    if (index === undefined) issues.push({ message: 'The group filter refers to a missing dataset column.', action: 'data' });
    else selected = selected.filter(row => {
      const value = row[index];
      return typeof value === 'number' || typeof value === 'boolean'
        ? (typeof filter.value === 'number' || typeof filter.value === 'boolean') && Number(value) === Number(filter.value)
        : value === filter.value;
    });
  }
  const groupIndex = options.groupColumn ? columnIndex.get(options.groupColumn) : undefined;
  if (options.groupColumn && groupIndex === undefined) issues.push({ message: 'Choose an available group column.', action: 'settings' });
  const weight = options.weightColumn ? columnIndex.get(options.weightColumn) : undefined;
  if (options.weightColumn && weight === undefined) issues.push({ message: 'Select an available observation weight column.', action: 'data' });

  const required = [...new Set(blocks.flatMap((indices, i) =>
    options.excludeControls && 'is_control' in constructs[i] && constructs[i].is_control ? [] : indices))];
  const byConstruct = options.policy === 'by-construct';
  const countedBlocks = blocks.flatMap((indices, i) => indices.length >= (options.ignoreSmallBlocks ?? 1) ? [{ indices, construct: constructs[i], count: 0 }] : []);
  const observed = new Set<number>();
  const groupCounts = new Map<string | number | boolean, number>();
  const minimum = options.moreCasesThanIndicators ? required.length + 1 : options.minimum ?? 2;
  const listwise = ['listwise', 'casewise'].includes(options.missing);
  let incomplete = 0;
  let usable = 0;
  let ungrouped = 0;
  let invalidWeight = false;
  let invalidCell: number | undefined;
  let wrongWidth = false;
  for (const row of selected) {
    if (row.length !== columns.length) {
      wrongWidth = true;
      continue;
    }
    const groupValue = groupIndex === undefined ? undefined : row[groupIndex];
    if (groupIndex !== undefined && (missingCell(groupValue, number(groupValue)) ||
      (typeof groupValue !== 'string' && typeof groupValue !== 'number' && typeof groupValue !== 'boolean'))) {
      ungrouped++;
      continue;
    }
    const missing = byConstruct ? new Set<number>() : undefined;
    let hasMissing = false;
    for (const index of required) {
      const value = row[index];
      const parsed = number(value);
      if (missingCell(value, parsed) || (options.policy !== 'strict' && !Number.isFinite(parsed))) {
        hasMissing = true;
        missing?.add(index);
      }
      else if (options.policy === 'strict' && (!Number.isFinite(parsed) || typeof value === 'boolean')) invalidCell ??= index;
      else observed.add(index);
    }
    if (missing) for (const block of countedBlocks) {
      if (block.indices.every(index => !missing.has(index))) block.count++;
    }
    if (hasMissing) incomplete++;
    const kept = !listwise || !hasMissing;
    if (weight !== undefined && (!options.weightAfterListwise || kept)) {
      const value = number(row[weight]);
      if (!Number.isFinite(value) || value <= 0) invalidWeight = true;
    }
    if (kept) usable++;
    if ((typeof groupValue === 'string' || typeof groupValue === 'number' || typeof groupValue === 'boolean') &&
      (groupCounts.size <= 8 || groupCounts.has(groupValue))) {
      groupCounts.set(groupValue, (groupCounts.get(groupValue) ?? 0) + Number(kept));
    }
  }

  if (wrongWidth) issues.push({ message: 'At least one dataset row has the wrong number of columns.', action: 'data' });
  if (invalidWeight) issues.push({ message: 'Observation weights must be finite and positive.', action: 'data' });
  if (invalidCell !== undefined) issues.push({ message: `“${columns[invalidCell]}” contains nonnumeric observations.`, action: 'data' });
  if (incomplete && options.missing === 'none') {
    issues.push({ message: `${incomplete.toLocaleString()} cases have missing model data. Choose a missing-data treatment.`, action: 'data' });
  }
  if (options.missing === 'mean') {
    if (incomplete && options.meanUnavailable) issues.push({ message: 'Choose listwise deletion for prediction with missing values.', action: 'data' });
    const empty = required.find(index => !observed.has(index));
    if (empty !== undefined && selected.length) issues.push({ message: `“${columns[empty]}” has no observed values for mean replacement.`, action: 'data' });
  }
  if (!byConstruct && groupIndex === undefined && usable < minimum) {
    issues.push({ message: `This calculation requires at least ${minimum} usable cases. The current setup has ${usable.toLocaleString()}.`, action: 'data' });
  }
  if (byConstruct) {
    if (!countedBlocks.length) issues.push({ message: `At least one construct needs ${options.ignoreSmallBlocks ?? 1} distinct indicators.`, action: 'settings' });
    for (const { count, construct } of countedBlocks) {
      if (count < minimum) issues.push({ message: `“${construct.name}” has ${count} complete cases. At least ${minimum} are required.`, action: 'data' });
    }
  }
  if (groupIndex !== undefined && (groupCounts.size < 2 || groupCounts.size > 8)) {
    issues.push({ message: 'Choose a group column with two to eight observed levels.', action: 'settings' });
  } else {
    for (const [label, count] of groupCounts) {
      if (count < minimum) {
        issues.push({ message: `Group “${label}” has ${count} usable cases. At least ${minimum} are required.`, action: 'settings' });
      } else if (count < 10) {
        issues.push({ message: `Group “${label}” has ${count} usable cases. Review the group size before interpreting estimates.`, severity: 'warning', action: 'settings' });
      }
    }
  }
  if (group && usable >= minimum && usable < 10 && !byConstruct) {
    issues.push({ message: `“${group.name}” has ${usable} usable cases. Review the group size before interpreting estimates.`, severity: 'warning', action: 'groups' });
  }

  const blockCounts = countedBlocks.map(({ count }) => count);
  const summary = byConstruct
    ? [blockCounts.every(count => count === blockCounts[0]) ? (blockCounts.length ? `${blockCounts[0].toLocaleString()} complete cases per construct` : '') :
        `${Math.min(...blockCounts).toLocaleString()}–${Math.max(...blockCounts).toLocaleString()} complete cases per construct`]
    : [`${(options.missing === 'none' ? usable - incomplete : usable).toLocaleString()} usable cases`,
        listwise && incomplete ? `${incomplete.toLocaleString()} excluded by listwise deletion` : '',
        options.missing === 'mean' && incomplete ? `${incomplete.toLocaleString()} with missing values for mean replacement` : ''];
  if (ungrouped) summary.push(`${ungrouped.toLocaleString()} missing a group value`);
  if (selected.length < rows.length) summary.push(`${(rows.length - selected.length).toLocaleString()} outside selection`);
  return { issues, summary: summary.filter(Boolean).join(' · '), usable: byConstruct ? undefined : usable,
    hasMissing: incomplete > 0 };
}
