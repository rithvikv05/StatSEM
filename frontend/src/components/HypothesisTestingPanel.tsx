import React, { useMemo, useState } from 'react';
import { useStore } from '../store';
import { formatNumber, formatPValue, normalizeDecimalDigits } from '../utils/number-format';
import { getHypothesisEvidence, hypothesisDecisionLabels, type Hypotheses, type Hypothesis } from '../utils/hypotheses';

interface HypothesisTestingPanelProps {
  results: unknown;
  model?: unknown;
  hypotheses?: Hypotheses;
  onSave?: (key: string, hypothesis: Hypothesis | null) => Promise<void>;
  available?: boolean;
  loadError?: string;
}

const directions = { '+/-': 'Either direction', '+': 'Positive', '-': 'Negative' } as const;

export function HypothesisTestingPanel({ results, model, hypotheses = {}, onSave, available = true, loadError }: HypothesisTestingPanelProps) {
  const settings = useStore(state => state.settings);
  const digits = normalizeDecimalDigits(settings.decimalDigits);
  const { rows, intervalLabel, testedDirection, note, outcome } = useMemo(() => getHypothesisEvidence(results, model), [results, model]);
  const [editing, setEditing] = useState<{ key: string; value: Hypothesis }>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const activeRow = rows.find(row => row.key === editing?.key);
  const absent = Object.entries(hypotheses).filter(([key]) => !rows.some(row => row.key === key));
  const fmt = (value: unknown) => formatNumber(value, digits, settings.decimalSystem);
  const fmtP = (value: unknown) => formatPValue(value, digits, settings.decimalSystem);

  function edit(row: (typeof rows)[number]) {
    const saved = hypotheses[row.key];
    const used = new Set(Object.values(hypotheses).map(item => item.label.trim().toLowerCase()));
    let index = 1;
    while (used.has(`h${index}`)) index++;
    setError('');
    setEditing({ key: row.key, value: {
      label: saved?.label ?? `H${index}`,
      statement: saved?.statement ?? '',
      direction: saved?.direction ?? testedDirection,
      decision: saved?.evidence === row.evidence ? saved.decision : '',
      evidence: row.evidence,
    } });
  }

  function change<K extends keyof Hypothesis>(field: K, value: Hypothesis[K]) {
    setEditing(previous => previous && ({ ...previous, value: { ...previous.value, [field]: value } }));
  }

  async function save(key: string, value: Hypothesis | null) {
    if (!onSave || saving) return;
    setSaving(true);
    setError('');
    try {
      await onSave(key, value ? { ...value, label: value.label.trim(), statement: value.statement.trim() } : null);
      setEditing(undefined);
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : 'Could not save the hypothesis.');
    } finally {
      setSaving(false);
    }
  }

  return <section className="hypotheses-panel">
    {loadError && <p className="results-notice results-notice--danger" role="alert" data-no-export="true">{loadError}</p>}
    {onSave && !available && !loadError && <p className="results-empty-note" role="status" data-no-export="true">Loading hypotheses…</p>}
    {error && <p className="results-notice results-notice--danger" role="alert" data-no-export="true">{error}</p>}
    {editing && activeRow && <form className="hypotheses-editor" data-no-export="true" onSubmit={event => {
      event.preventDefault();
      void save(editing.key, editing.value);
    }}>
      <h3>{activeRow.path}</h3>
      <div className="hypotheses-editor__fields">
        <label>Label<input className="settings-input" autoFocus required maxLength={24} value={editing.value.label} onChange={e => change('label', e.target.value)} /></label>
        <label>Expected direction<select className="settings-select" value={editing.value.direction} onChange={e => change('direction', e.target.value as Hypothesis['direction'])}>
          {Object.entries(directions).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
        </select></label>
        <label>Decision<select className="settings-select" value={editing.value.decision} onChange={e => change('decision', e.target.value as Hypothesis['decision'])}>
          {Object.entries(hypothesisDecisionLabels).map(([key, label]) => <option key={key} value={key}>{label}</option>)}
        </select></label>
      </div>
      <label>Hypothesis statement<textarea className="settings-input" rows={2} maxLength={500} value={editing.value.statement} onChange={e => change('statement', e.target.value)} /></label>
      <div className="hypotheses-editor__actions">
        {hypotheses[editing.key] && <button type="button" className="results-tool-btn" disabled={saving} onClick={() => void save(editing.key, null)}>Unlink</button>}
        <button type="button" className="results-tool-btn" disabled={saving} onClick={() => { setEditing(undefined); setError(''); }}>Cancel</button>
        <button type="submit" className="btn btn-primary" disabled={saving || !editing.value.label.trim()}>{saving ? 'Saving…' : 'Save hypothesis'}</button>
      </div>
    </form>}
    {rows.length ? <>
      <table className="scientific-table" data-report-title="Hypotheses">
        <thead><tr><th>Hypothesis</th><th>Effect</th><th>Expected direction</th><th>Estimate</th><th>{intervalLabel}</th><th><i>p</i> value</th><th>Test outcome</th><th>Decision</th>{onSave && <th data-no-export="true"><span className="hypotheses-panel__sr-only">Link or edit</span></th>}</tr></thead>
        <tbody>{rows.map(row => {
          const saved = hypotheses[row.key];
          const direction = saved?.direction ?? testedDirection;
          return <tr key={row.key} data-no-export={saved ? undefined : 'true'}>
            <td>{saved?.label ?? '—'}{saved?.statement && <span className="hypotheses-panel__statement">{saved.statement}</span>}</td>
            <td>{row.path}{row.kind === 'indirect' && <span className="hypotheses-panel__statement">Specific indirect effect</span>}</td>
            <td>{saved ? directions[direction] : '—'}</td>
            <td>{fmt(row.estimate)}</td>
            <td>{row.lower !== undefined && row.upper !== undefined ? `[${fmt(row.lower)}, ${fmt(row.upper)}]` : '—'}</td>
            <td>{fmtP(row.pValue)}</td>
            <td>{outcome(row, direction)}</td>
            <td>{saved?.decision && saved.evidence !== row.evidence ? 'Review needed' : saved ? hypothesisDecisionLabels[saved.decision] : '—'}</td>
            {onSave && <td data-no-export="true"><button type="button" className="results-tool-btn" aria-label={`${saved ? 'Edit' : 'Link'} hypothesis for ${row.path}`} disabled={!available || saving} onClick={() => edit(row)}>{saved ? 'Edit' : 'Link'}</button></td>}
          </tr>;
        })}</tbody>
      </table>
      {note && <p className="hypotheses-panel__note" data-report-note>{note}</p>}
    </> : <p className="results-empty-note">Run a model with structural or indirect effects to link hypotheses.</p>}
    {onSave && absent.length > 0 && <details className="hypotheses-panel__missing" data-no-export="true">
      <summary>{absent.length} saved {absent.length === 1 ? 'hypothesis has' : 'hypotheses have'} no matching effect in this result</summary>
      <ul>{absent.map(([key, value]) => <li key={key}><span>{value.label}{value.statement ? ` · ${value.statement}` : ''}</span>
        <button type="button" className="results-tool-btn" disabled={!available || saving} onClick={() => void save(key, null)}>Unlink</button></li>)}</ul>
    </details>}
  </section>;
}
