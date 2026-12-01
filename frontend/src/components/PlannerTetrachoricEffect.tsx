import React, { useRef, useState } from 'react';
import { api } from '../utils/api';

type Effect = {
  correlation: number;
  approximate_correlation: number;
  proportion_1: number;
  proportion_2: number;
  effect_size: number | null;
  sample_size?: number;
  standard_error?: number;
  lower?: number;
  upper?: number;
};

const cells = ['X = 0, Y = 0', 'X = 0, Y = 1', 'X = 1, Y = 0', 'X = 1, Y = 1'];

export function PlannerTetrachoricEffect({ method, sensitivity, apply }: {
  method: string;
  sensitivity: boolean;
  apply: (result: Effect) => void;
}) {
  const [mode, setMode] = useState('probabilities');
  const [result, setResult] = useState<Effect | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const request = useRef(0);
  const counts = mode === 'counts';
  const format = (value: number) => Number(value.toPrecision(7));
  const reset = () => {
    request.current++;
    setBusy(false);
    setResult(null);
    setError('');
  };

  async function calculate(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();
    reset();
    const version = request.current;
    const data = new FormData(event.currentTarget);
    setBusy(true);
    try {
      const next = await api.planPower({
        test: 'tetrachoric_effect_size', table_input: mode, tetrachoric_method: method,
        cells: cells.map((_, index) => Number(data.get('cell' + index))),
        ...(counts ? { confidence: Number(data.get('confidence')) / 100, position: Number(data.get('position')) } : {}),
      });
      if (version === request.current) setResult(next);
    } catch (err) {
      if (version === request.current) setError(err instanceof Error ? err.message : 'Calculation failed');
    } finally {
      if (version === request.current) setBusy(false);
    }
  }

  return <details className="inline-analysis__detail power-planner__disclosure">
    <summary>Estimate correlation from a 2 × 2 table</summary>
    <div className="inline-analysis__content">
      <form onSubmit={calculate} onInput={reset}>
        <label className="power-planner__field">Table input
          <select className="settings-select" value={mode} onChange={event => { reset(); setMode(event.target.value); }}>
            <option value="probabilities">Expected probabilities</option>
            <option value="counts">Observed counts</option>
          </select>
        </label>
        <div className="power-planner__row" key={mode}>
          {cells.map((label, index) => <label className="power-planner__field" key={label}>{label}
            <input className="settings-input" type="number" name={'cell' + index} min={0} max={counts ? undefined : 1} step={counts ? 1 : 'any'} required />
          </label>)}
        </div>
        {counts && <div className="power-planner__row">
          <label className="power-planner__field">Confidence level (%)
            <input className="settings-input" type="number" name="confidence" min="0.01" max="99.99" step="any" defaultValue="95" required />
          </label>
          <label className="power-planner__field">Position in interval
            <input className="settings-input" type="number" name="position" min="0" max="1" step="any" defaultValue="0.5" required />
            <small>0 selects the lower bound and 1 selects the upper bound.</small>
          </label>
        </div>}
        <button type="submit" className="results-tool-btn" disabled={busy}>Estimate correlation</button>
      </form>
      {error && <p role="alert" className="power-planner__error">{error}</p>}
      {result && <div className="power-planner__chart">
        <table className="scientific-table"><tbody>
          <tr><td>Tetrachoric correlation</td><td>{format(result.correlation)}</td></tr>
          <tr><td>Bonett–Price approximation</td><td>{format(result.approximate_correlation)}</td></tr>
          <tr><td>Marginal probability X</td><td>{format(result.proportion_1)}</td></tr>
          <tr><td>Marginal probability Y</td><td>{format(result.proportion_2)}</td></tr>
          {result.standard_error != null && <tr><td>Standard error</td><td>{format(result.standard_error)}</td></tr>}
          {result.lower != null && result.upper != null && <tr><td>Confidence interval</td><td>{format(result.lower)} to {format(result.upper)}</td></tr>}
          {!sensitivity && result.effect_size != null && <tr><td>Correlation to use</td><td>{format(result.effect_size)}</td></tr>}
        </tbody></table>
        <button type="button" className="results-tool-btn" onClick={() => apply(result)} disabled={!sensitivity && result.effect_size == null}>
          {sensitivity ? 'Use marginal probabilities' : 'Use estimate'}
        </button>
        {!sensitivity && result.effect_size == null && <p>Choose an interval position with a correlation strictly inside −1 and 1.</p>}
      </div>}
    </div>
  </details>;
}
