import React, { useState } from 'react';

type Calculator = {
  inputs: string[];
  evaluate: (values: number[]) => number;
};

const ratio: Calculator = {
  inputs: ['Alternative variance', 'Reference variance'],
  evaluate: ([alt, ref]) => alt > 0 && ref > 0 ? alt / ref : NaN,
};
const standardized = (denominator: string): Calculator => ({
  inputs: ['Expected mean difference', denominator],
  evaluate: ([delta, sd]) => sd > 0 ? Math.abs(delta) / sd : NaN,
});
const eta: Calculator = {
  inputs: ['Partial η² for the tested effect'],
  evaluate: ([v]) => v >= 0 && v < 1 ? Math.sqrt(v / (1 - v)) : NaN,
};

const exponentiatedSlope: Calculator = {
  inputs: ['Expected regression coefficient on the log scale'],
  evaluate: ([beta]) => Math.exp(beta),
};
const calculators: Record<string, Calculator> = {
  logistic_power: {...exponentiatedSlope, inputs: ['Expected logistic coefficient (log odds ratio)']},
  poisson_power: exponentiatedSlope,
  wilcoxon_one: standardized('Population SD of observations'),
  wilcoxon_paired: standardized('Population SD of paired differences'),
  mann_whitney: standardized('Group 1 SD'),
  slope_one: {
    inputs: ['Population correlation', 'Predictor SD', 'Outcome SD'],
    evaluate: ([r, sx, sy]) => Math.abs(r) < 1 && sx > 0 && sy > 0 ? r * sy / sx : NaN,
  },
  slope_two: {
    inputs: ['Expected group 1 slope', 'Expected group 2 slope'],
    evaluate: ([first, second]) => Math.abs(first - second),
  },
  random_regression: {
    inputs: ['Population multiple correlation R'],
    evaluate: ([r]) => r >= 0 && r < 1 ? r * r : NaN,
  },
  intercept_two: {
    inputs: ['Expected group 1 intercept', 'Expected group 2 intercept'],
    evaluate: ([first, second]) => Math.abs(first - second),
  },
  point_biserial: {
    inputs: ['Expected group mean difference', 'Common within-group SD', 'Group 2 prevalence'],
    evaluate: ([delta, sd, p]) => {
      if (sd <= 0 || p <= 0 || p >= 1) return NaN;
      const difference = Math.abs(delta) * Math.sqrt(p * (1 - p));
      return difference / Math.hypot(sd,difference);
    },
  },
  exact_sign: {
    inputs: ['Probability of a positive difference among non-tied pairs'],
    evaluate: ([p]) => p >= 0 && p <= 1 ? p - 0.5 : NaN,
  },
  regression: {
    inputs: ['Full-model R²', 'Reduced-model R² (0 for an overall test)'],
    evaluate: ([full, reduced]) => full < 1 && reduced >= 0 && full >= reduced
      ? (full - reduced) / (1 - full) : NaN,
  },
  variance_one: ratio,
  variance_ratio: ratio,
  one_sample_t: standardized('Population SD'),
  one_sample_z: standardized('Known population SD'),
  independent_t: standardized('Common within-group SD'),
  independent_z: standardized('Known common SD'),
  paired_t: standardized('SD of within-pair differences'),
  anova: eta, factorial_anova: eta, factorial_ancova: eta, ancova: eta,
  correlation_two: {
    inputs: ['Group 1 correlation', 'Group 2 correlation'],
    evaluate: ([a,b]) => Math.abs(a)<1 && Math.abs(b)<1 ? Math.atanh(a)-Math.atanh(b) : NaN,
  },
};

export function PlannerEffectSize({test, apply}: {test: string; apply: (value: number) => void}) {
  const [entries,setEntries] = useState<string[]>([]);
  const calculator = calculators[test === 'regression_coefficient' ? 'regression' : test];
  if (!calculator) return null;
  const valid = calculator.inputs.every((_,i) => entries[i]?.trim() && Number.isFinite(Number(entries[i])));
  const effect = valid ? calculator.evaluate(entries.map(Number)) : NaN;
  return <details className="inline-analysis__detail power-planner__disclosure"><summary>Calculate effect size</summary>
    <div className="inline-analysis__content">
      <div className="power-planner__row">{calculator.inputs.map((label,i) =>
        <label key={label} className="power-planner__field">{label}
          <input className="settings-input" type="number" step="any" value={entries[i] ?? ''} onChange={event => {
            const value = event.target.value;
            setEntries(previous => {
              const updated = [...previous];
              updated[i] = value;
              return updated;
            });
          }} />
        </label>)}</div>
      <div className="power-planner__effect-actions">
        <button className="results-tool-btn" type="button" disabled={!Number.isFinite(effect)} onClick={() => apply(effect)}>Use effect size</button>
        {Number.isFinite(effect) && <output aria-label="Calculated effect size">{Number(effect.toPrecision(7))}</output>}
      </div>
    </div>
  </details>;
}
