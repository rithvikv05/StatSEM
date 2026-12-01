import React, { useEffect, useId, useRef, useState } from 'react';
import { SearchField } from './SearchAction';

const groups: Record<string, string[]> = {
  'Regression and correlation': ['regression','regression_coefficient','random_regression','slope_one','slope_two','intercept_two','logistic_power','poisson_power','pearson_exact','pearson_z','point_biserial','correlation_two','dependent_shared','dependent_distinct','tetrachoric'],
  'Means and variances': ['one_sample_t','paired_t','independent_t','one_sample_z','independent_z','variance_one','variance_ratio','hotelling_one','hotelling_two','wilcoxon_one','wilcoxon_paired','mann_whitney'],
  'ANOVA and MANOVA': ['anova','factorial_anova','ancova','factorial_ancova','rm_within','rm_between','rm_interaction','manova','manova_special','manova_between','manova_within','manova_interaction','mancova'],
  'Proportions and counts': ['proportions_z','proportions_unconditional','fisher_exact','mcnemar','exact_proportion','exact_sign','binomial_generic','chi_square'],
  'Structural equation models': ['cbsem','pls_sem'],
  'Generic tests': ['generic_t','generic_z','generic_f','generic_chi'],
};

export default function PlannerTestPicker({value, labels, onChange}: {
  value: string;
  labels: Record<string,string>;
  onChange: (value: string) => void;
}) {
  const id = useId();
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const search = useRef<HTMLInputElement>(null);
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [active, setActive] = useState(0);
  const searchTerms = query.trim().toLowerCase().split(/\s+/);
  const assigned = new Set(Object.values(groups).flat());
  const sections = Object.entries({...groups, Other:Object.keys(labels).filter(key => !assigned.has(key))})
    .map(([heading, keys]) => [heading, keys.filter(key => labels[key] && searchTerms.every(term =>
      (labels[key] + ' ' + heading).toLowerCase().includes(term)))] as const)
    .filter(([, keys]) => keys.length);
  const options = sections.flatMap(([, keys]) => keys);

  useEffect(() => {
    if (!open) return;
    search.current?.focus();
    const dismiss = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', dismiss);
    return () => document.removeEventListener('pointerdown', dismiss);
  }, [open]);

  useEffect(() => {
    if (open && options[active]) {
      document.getElementById(id + '-' + options[active])?.scrollIntoView({block:'nearest'});
    }
  }, [open, active, id, query]);

  const select = (key: string) => {
    onChange(key);
    setOpen(false);
    trigger.current?.focus();
  };

  return <div className="power-planner__field power-picker" ref={root} onKeyDown={event => {
    if (event.key === 'Escape' && open) {
      event.stopPropagation();
      setOpen(false);
      trigger.current?.focus();
    }
  }}>
    <span id={id + '-label'}>Statistical test</span>
    <button type="button" ref={trigger} className="settings-select power-picker__trigger" aria-expanded={open}
      aria-haspopup="listbox" aria-controls={open ? id + '-options' : undefined} aria-labelledby={id + '-label ' + id + '-value'}
      onClick={() => {setQuery(''); setActive(0); setOpen(!open);}}
      onKeyDown={event => {if (event.key === 'ArrowDown' && !open) { event.preventDefault(); setQuery(''); setActive(0); setOpen(true); }}}>
      <span id={id + '-value'}>{labels[value] ?? 'Choose a statistical test'}</span>
    </button>
    {open && <div className="tab-menu-dropdown power-picker__menu" onBlur={event => {
      if (event.relatedTarget && !root.current?.contains(event.relatedTarget as Node)) setOpen(false);
    }}>
      <div className="tab-menu-dropdown__search-wrap">
        <SearchField inputRef={search} value={query} onChange={value => {setQuery(value); setActive(0);}} label="Search statistical tests"
          controls={id + '-options'} activeDescendant={options[active] ? id + '-' + options[active] : undefined}
          inputClassName="tab-menu-dropdown__search-input" buttonClassName="tab-menu-dropdown__search-clear"
          onKeyDown={event => {
            if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
              event.preventDefault();
              setActive(index => Math.max(0, Math.min(options.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1))));
            } else if (event.key === 'Enter' && options[active]) {
              event.preventDefault();
              select(options[active]);
            }
          }} />
      </div>
      <div className="tab-menu-dropdown__list custom-scroll" id={id + '-options'} role="listbox" aria-labelledby={id + '-label'}>
        {sections.map(([heading, keys]) => <div key={heading} role="group" aria-label={heading}>
          <div className="power-picker__heading" aria-hidden="true">{heading}</div>
          {keys.map(key => <div id={id + '-' + key} key={key} role="option" aria-selected={key === value}
            className={`tab-menu-dropdown__item power-picker__option ${options[active] === key ? 'power-picker__option--active' : ''}`}
            onPointerMove={() => setActive(options.indexOf(key))} onMouseDown={event => event.preventDefault()} onClick={() => select(key)}>
            <span>{labels[key]}</span>{key === value && <span className="material-symbols-outlined" aria-hidden="true">check</span>}
          </div>)}
        </div>)}
      </div>
      {!options.length && <p className="tab-menu-dropdown__empty" role="status">No matching tests</p>}
    </div>}
  </div>;
}
