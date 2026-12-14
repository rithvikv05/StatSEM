import type { jsPDF } from 'jspdf';
import regular from '../assets/report-fonts/DejaVuSerif.ttf?inline';
import bold from '../assets/report-fonts/DejaVuSerif-Bold.ttf?inline';

export const pdfTableFont = 'DejaVu Serif';

export function registerPdfTableFonts(doc: jsPDF) {
  for (const [file, source, style] of [
    ['DejaVuSerif.ttf', regular, 'normal'],
    ['DejaVuSerif-Bold.ttf', bold, 'bold'],
  ]) {
    doc.addFileToVFS(file, source.slice(source.indexOf(',') + 1));
    doc.addFont(file, pdfTableFont, style);
  }
}
