import React, { useRef, useState } from 'react';
import { api } from '../utils/api';

const distributions = {
  normal: ['Normal', [['mean', 'Mean', '0'], ['sd', 'Standard deviation', '1']]],
  t: ['Student t', [['df1', 'Degrees of freedom', '20'], ['noncentrality', 'Noncentrality', '0']]],
  f: ['F', [['df1', 'Numerator df', '3'], ['df2', 'Denominator df', '30'], ['noncentrality', 'Noncentrality', '0']]],
  chi_square: ['Chi-square', [['df1', 'Degrees of freedom', '4'], ['noncentrality', 'Noncentrality', '0']]],
  binomial: ['Binomial', [['trials', 'Trials', '20'], ['event_probability', 'Event probability', '0.5']]],
  poisson: ['Poisson', [['mean', 'Mean', '5']]],
  beta: ['Beta', [['shape_a', 'First shape', '2'], ['shape_b', 'Second shape', '3']]],
  gamma: ['Gamma', [['shape_a', 'Shape', '2'], ['rate', 'Rate', '1']]],
  exponential: ['Exponential', [['rate', 'Rate', '1']]],
  uniform: ['Uniform', [['minimum', 'Minimum', '0'], ['maximum', 'Maximum', '1']]],
  pearson_r: ['Sample Pearson r', [['sample_size', 'Sample size', '40'], ['correlation', 'Population correlation', '0']]],
  multiple_r2: ['Sample multiple R²', [['sample_size', 'Sample size', '40'], ['predictors', 'Predictors', '3'], ['population_r2', 'Population R²', '0.1']]],
  hypergeometric: ['Hypergeometric', [['population', 'Population size', '30'], ['successes', 'Population successes', '12'], ['trials', 'Draws', '10']]],
} as const;

export default function PlannerDistributionCalculator() {
  const [family, setFamily] = useState<keyof typeof distributions>('normal');
  const [operation, setOperation] = useState('probability');
  const [output, setOutput] = useState<Record<string, number> | null>(null);
  const [error, setError] = useState('');
  const [busy, setBusy] = useState(false);
  const request = useRef(0);
  const clear = () => { request.current++; setOutput(null); setError(''); setBusy(false); };
  const calculate = async (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    clear();
    const id = request.current;
    const inputs = Array.from(new FormData(event.currentTarget), ([key, value]) => [key, Number(value)]);
    setBusy(true);
    try {
      const result = await api.planPower({ test: 'distribution', family, operation, ...Object.fromEntries(inputs) });
      if (id === request.current) setOutput(result);
    } catch (err) {
      if (id === request.current) setError(err instanceof Error ? err.message : 'Calculation failed');
    } finally {
      if (id === request.current) setBusy(false);
    }
  };
  const parameters: readonly (readonly [string, string, string])[] = distributions[family][1];
  return <details className="inline-analysis__detail power-planner__disclosure">
    <summary>Distribution calculator</summary>
    <div className="inline-analysis__content">
      <form onSubmit={calculate} onInput={clear}>
        <div className="power-planner__row">
          <label className="power-planner__field">Distribution<select className="settings-select" value={family} onChange={event => setFamily(event.target.value as keyof typeof distributions)}>
            {Object.entries(distributions).map(([key, [label]]) => <option key={key} value={key}>{label}</option>)}
          </select></label>
          <label className="power-planner__field">Calculation<select className="settings-select" value={operation} onChange={event => setOperation(event.target.value)}>
            <option value="probability">Tail probabilities</option><option value="quantile">Quantile</option>
          </select></label>
        </div>
        <div className="power-planner__row" key={family}>
          {parameters.map(([key, label, initial]) => <label className="power-planner__field" key={key}>{label}<input className="settings-input" name={key} type="number" step="any" required defaultValue={initial} /></label>)}
          <label className="power-planner__field" key={operation}>{operation === 'probability' ? 'Value x' : 'Cumulative probability'}<input className="settings-input" name="value" type="number" step="any" required defaultValue={operation === 'probability' ? (['beta','pearson_r','multiple_r2'].includes(family) ? '0.25' : '1.96') : '0.975'} /></label>
        </div>
        <button type="submit" className="btn btn-primary power-planner__calculate" disabled={busy}>{busy ? 'Calculating…' : 'Calculate'}</button>
      </form>
      {error && <p role="alert" className="power-planner__error">{error}</p>}
      {output && <table className="scientific-table power-planner__chart"><tbody>
        {Object.entries({cdf:'P(X ≤ x)',upper_tail:'P(X > x)',quantile:'Quantile'}).filter(([key]) => key in output)
          .map(([key, label]) => <tr key={key}><td>{label}</td><td>{Number(output[key].toPrecision(9))}</td></tr>)}
      </tbody></table>}
    </div>
  </details>;
}
