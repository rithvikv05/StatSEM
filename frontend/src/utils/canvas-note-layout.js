export function layoutCanvasNote(label, { width, fontSize, letterSpacing = 0, lineSpacing = 1.25, listStyle, textCase }, measure) {
  const convert = (text) => {
    if (textCase === 'upper') return text.toUpperCase();
    if (textCase === 'lower') return text.toLowerCase();
    if (textCase === 'title') return text.toLowerCase().replace(/(^|[^\p{L}\p{N}])(\p{L})/gu, (_, prefix, first) => prefix + first.toUpperCase());
    return text;
  };
  const lines = [];
  const measureLine = (text) => measure(text) + Math.max(0, Array.from(text).length - 1) * letterSpacing;
  String(label ?? '').split(/\r?\n/).forEach((paragraph, index) => {
    const marker = listStyle === 'bullet' ? '• ' : listStyle === 'number' ? `${index + 1}. ` : '';
    const indent = measureLine(marker) + (marker ? letterSpacing : 0);
    const words = convert(paragraph).trim().split(/\s+/).filter(Boolean);
    let text = '';
    let firstLine = true;
    function addLine(final) {
      lines.push({ text, marker: firstLine ? marker : '', indent, final, width: measureLine(text) });
      firstLine = false;
      text = '';
    }
    for (const word of words) {
      const candidate = text ? `${text} ${word}` : word;
      if (text && measureLine(candidate) > width - indent) addLine(false);
      text = text ? `${text} ${word}` : word;
    }
    addLine(true);
  });
  return { lines, lineHeight: fontSize * lineSpacing };
}
