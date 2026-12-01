// Each head starts at x=0 where it meets the shaft and ends at its node-facing tip.
export const connectionHeads = {
  solid: { length: 7, d: 'M0 -2.6 7 0 0 2.6Z' },
  open: { length: 7, d: 'M.5 -2.6 6.5 0 .5 2.6Z', outlined: true },
  circle: { length: 6, d: 'M0 0a3 3 0 1 0 6 0 3 3 0 1 0 -6 0' },
  ring: { length: 6, d: 'M.5 0a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0 -5 0', outlined: true },
  square: { length: 6, d: 'M0 -3h6v6H0Z' },
  'square-open': { length: 6, d: 'M.5 -2.5h5v5h-5Z', outlined: true },
  diamond: { length: 8, d: 'M0 0 4 -3.2 8 0 4 3.2Z' },
  'diamond-open': { length: 8, d: 'M.5 0 4 -3 7.5 0 4 3Z', outlined: true },
  bar: { length: 1, d: 'M.5 -3.5v7', outlined: true },
};

export function isDottedConnection(dash) {
  return ['0 4', '1 3', '2 4'].includes(dash);
}

export function nodeBoundaryOffset(dx, dy, width, height, shape, inset = 0, cornerRadius = 0) {
  const rx = width / 2;
  const ry = height / 2;
  if ((!dx && !dy) || !rx || !ry) return { x: 0, y: 0 };
  const x = Math.abs(dx);
  const y = Math.abs(dy);
  let scale = 1 / Math.max(x / rx, y / ry);
  if (shape === 'circle') {
    scale = 1 / Math.hypot(x / rx, y / ry);
  } else if ((shape === 'hexagon' || shape === 'octagon') && inset < Math.min(rx, ry)) {
    const ax = shape === 'hexagon' ? 1 / (2 * (rx - inset)) : 1 / (rx - inset);
    const ay = 1 / (ry - inset);
    const plane = (shape === 'hexagon' ? 1 : 1.414) + inset * Math.hypot(ax, ay);
    scale = Math.min(scale, plane / (ax * x + ay * y));
  } else if (shape === 'rounded') {
    const radius = Math.min(cornerRadius + inset, rx, ry);
    const cx = rx - radius;
    const cy = ry - radius;
    if (x * scale > cx && y * scale > cy) {
      const a = x * x + y * y;
      const b = x * cx + y * cy;
      scale = (b + Math.sqrt(Math.max(0, b * b - a * (cx * cx + cy * cy - radius * radius)))) / a;
    }
  }
  return { x: dx * scale, y: dy * scale };
}

// Paths emitted by the editor contain absolute M/L/Q commands. The first and
// last control points give the exact direction of the shaft at its endpoints.
export function connectionStrokeGeometry(d, start, end, width, dotted = false) {
  const words = d.trim().split(/\s+/);
  const headAt = (type) => Object.hasOwn(connectionHeads, type) ? connectionHeads[type] : undefined;
  const startHead = headAt(start);
  const endHead = headAt(end);
  if ((!startHead && !endHead) || words.length < 6) return { shaft: d, heads: [] };
  const read = (i) => ({ x: Number(words[i]), y: Number(words[i + 1]) });
  const points = [read(1), read(4), read(words.length - (words[words.length - 3] === 'L' ? 5 : 4)), read(words.length - 2)];
  const ray = (anchor, control, head) => {
    const dx = control.x - anchor.x;
    const dy = control.y - anchor.y;
    const length = Math.hypot(dx, dy);
    return head && length > 0 ? { head, anchor, dx: dx / length, dy: dy / length, length } : null;
  };
  const first = ray(points[0], points[1], startHead);
  const last = ray(points[3], points[2], endHead);
  let scale = Math.min(4, Math.max(0.5, width));
  let cap = dotted ? width / 2 : 0;
  if (words.length === 6) {
    const space = (first || last)?.length ?? 0;
    const total = (first?.head.length ?? 0) + (last?.head.length ?? 0);
    if (total) scale = Math.min(scale, space * 0.8 / total);
    cap = Math.min(cap, space * 0.09);
  } else {
    for (const endpoint of [first, last]) {
      if (endpoint) scale = Math.min(scale, endpoint.length * 0.8 / endpoint.head.length);
    }
  }
  const heads = [];
  for (const [index, endpoint] of [[1, first], [words.length - 2, last]]) {
    if (!endpoint || !scale) continue;
    const { anchor, dx, dy, head, length } = endpoint;
    const setback = head.length * scale;
    const joinX = anchor.x + dx * setback;
    const joinY = anchor.y + dy * setback;
    const extra = Math.min(cap, Math.max(0, length * 0.9 - setback));
    words[index] = String(joinX + dx * extra);
    words[index + 1] = String(joinY + dy * extra);
    const angle = Math.atan2(-dy, -dx) * 180 / Math.PI;
    heads.push({ ...head, transform: `translate(${joinX} ${joinY}) rotate(${angle}) scale(${scale})` });
  }
  return { shaft: words.join(' '), heads };
}
