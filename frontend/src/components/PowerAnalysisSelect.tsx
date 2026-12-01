import React from 'react';

export const PowerAnalysisSelect: React.FC<{ fixedSample?: boolean; hideSensitivity?: boolean; basicOnly?: boolean; value: string; onChange: (value: string) => void }> = ({ value, onChange, basicOnly, fixedSample, hideSensitivity }) => (
  <label className="power-planner__field"><span>Analysis type</span>
    <select className="settings-select" value={value} onChange={event => onChange(event.target.value)}>
      {!fixedSample && <option value="a_priori">A priori · required sample size</option>}
      <option value="post_hoc">Post hoc · achieved power</option>
      {!hideSensitivity && <option value="sensitivity">Sensitivity · detectable effect</option>}
      {!basicOnly && <><option value="criterion">Criterion · required alpha</option>
      <option value="compromise">Compromise · alpha and power</option></>}
    </select>
  </label>
);
