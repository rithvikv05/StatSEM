import React, { useState } from 'react';
import { ChevronRight } from 'lucide-react';
import type { PreflightIssue } from '../utils/calculation-preflight';

export function CalculationPreflight({ estimator, summary, issues, onData, onSettings, onConstruct, onGroups }: {
  estimator: string;
  summary: string;
  issues: PreflightIssue[];
  onData?: () => void;
  onSettings?: () => void;
  onConstruct?: (id: string) => void;
  onGroups?: () => void;
}) {
  const [expanded, setExpanded] = useState<{ state: string; open: boolean }>();
  const blocking = issues.filter(issue => issue.severity !== 'warning').length;
  const state = blocking ? 'blocked' : issues.length ? 'warning' : 'ready';
  const open = expanded?.state === state ? expanded.open : issues.length > 0;
  const status = blocking ? 'Needs attention' : issues.length ? 'Review warnings' : summary ? 'Ready' : 'Setup checked';
  return (
    <details className="calculation-preflight" open={open} onToggle={event => {
      if (event.currentTarget.open !== open) setExpanded({ state, open: event.currentTarget.open });
    }}>
      <summary>
        <ChevronRight size={13} aria-hidden="true" />
        <span className="calculation-preflight__status" data-state={state} aria-live="polite">{status}</span>
        <span className="calculation-preflight__summary">{summary || estimator}</span>
      </summary>
      <div className="calculation-preflight__content">
        {estimator && summary && <p>{estimator}</p>}
        {issues.length > 0 && <ul>{issues.map(({ message, action, constructId, severity }, index) => {
          const fix = constructId && onConstruct ? () => onConstruct(constructId) : action === 'data' ? onData : action === 'settings' ? onSettings : action === 'groups' ? onGroups : undefined;
          return <li key={index} data-severity={severity ?? 'blocking'}>
            <span>{message}</span>
            {fix && <button type="button" onClick={fix}>{constructId && onConstruct ? 'Show on canvas' : action === 'data' ? 'Review data setup' : action === 'groups' ? 'Open data groups' : 'Review settings'}</button>}
          </li>;
        })}</ul>}
      </div>
    </details>
  );
}
