import React, { useState } from 'react';

const templates = {
  moderation: { label: 'Moderation', mediator: false, moderator: true, paths: ['XY'], adjusted: ['XY'] },
  mediation: { label: 'Mediation', mediator: true, moderator: false, paths: ['XM', 'MY', 'XY'], adjusted: [] },
  firstStage: { label: 'First-stage moderated mediation', mediator: true, moderator: true, paths: ['XM', 'MY', 'XY'], adjusted: ['XM'] },
  secondStage: { label: 'Second-stage moderated mediation', mediator: true, moderator: true, paths: ['XM', 'MY', 'XY'], adjusted: ['MY'] },
} as const;

type TemplateName = keyof typeof templates;

export function pathTemplateLayout(name: TemplateName, columns: Record<string, string>) {
  const template = templates[name];
  const roles = ['X', 'Y', ...(template.mediator ? ['M'] : []), ...(template.moderator ? ['W'] : [])];
  if (roles.some(role => !columns[role]) || new Set(roles.map(role => columns[role])).size !== roles.length) {
    throw new Error('Choose a different dataset column for each role.');
  }
  const positions: Record<string, [number, number, number]> = {
    X: [120, 140, -100], M: [370, 300, 105], Y: [620, 140, 105], W: [370, 475, 105],
  };
  const id = (role: string) => `path-template-${role}`;
  const nodes = roles.flatMap(role => {
    const [x, y, dx] = positions[role];
    return [
      { id: id(role), label: columns[role], x, y, isLatent: true, type: 'reflective', shape: 'rect' },
      { id: `${id(role)}-indicator`, label: columns[role], x: x + dx, y, parentId: id(role), isLatent: false },
    ];
  });
  return {
    nodes,
    edges: template.paths.map(path => ({ id: `path-${path}`, sourceId: id(path[0]), targetId: id(path[1]) })),
    moderatingEffects: template.adjusted.map(path => ({
      id: `moderation-${path}`, source: id(path[0]), target: id(path[1]), moderator: id('W'), method: 'two_stage',
    })),
  };
}

export function PathTemplateModal({ columns, onClose, onBuild }: {
  columns: string[];
  onClose: () => void;
  onBuild: (layout: ReturnType<typeof pathTemplateLayout>) => void;
}) {
  const [template, setTemplate] = useState<TemplateName>('mediation');
  const [selected, setSelected] = useState<Record<string, string>>({});
  const [error, setError] = useState('');
  const visible = [
    ['X', 'Predictor'], ['Y', 'Outcome'],
    ...(templates[template].mediator ? [['M', 'Mediator']] : []),
    ...(templates[template].moderator ? [['W', 'Moderator']] : []),
  ];
  return <div className="modal-overlay active">
    <form className="modal" role="dialog" aria-modal="true" aria-labelledby="path-template-title"
      onSubmit={event => {
        event.preventDefault();
        try { onBuild(pathTemplateLayout(template, selected)); }
        catch (reason) { setError(reason instanceof Error ? reason.message : 'Could not build the path model.'); }
      }}>
      <div className="modal__header"><h2 className="modal__title" id="path-template-title">Path model template</h2></div>
      <div className="modal__body">
        <label className="modal__field"><span className="modal__label">Model</span>
          <select className="modal__input" value={template} onChange={e => { setTemplate(e.target.value as TemplateName); setError(''); }}>
            {Object.entries(templates).map(([key, { label }]) => <option key={key} value={key}>{label}</option>)}
          </select>
        </label>
        {visible.map(([role, label]) => <label className="modal__field" key={role}><span className="modal__label">{label}</span>
          <select required className="modal__input" value={selected[role] || ''} onChange={e => setSelected(previous => ({ ...previous, [role]: e.target.value }))}>
            <option value="">Choose a dataset column</option>
            {columns.map(column => <option key={column} value={column}>{column}</option>)}
          </select>
        </label>)}
        {error && <p role="alert">{error}</p>}
      </div>
      <div className="modal__footer"><button type="button" className="modal__btn-cancel" onClick={onClose}>Cancel</button>
        <button type="submit" className="modal__btn-create">Build model</button></div>
    </form>
  </div>;
}
