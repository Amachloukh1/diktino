import { t, getLocale } from '@/i18n';
/**
 * Diktino: Word export (.docx) of a Protokoll / Zusammenfassung.
 *
 * Simple layout: header line "Diktino" (text only, no logo),
 * title, meeting title and date, then the Markdown content (headings, lists,
 * tables). Font Arial, page numbers in the footer.
 */

import {
  AlignmentType,
  BorderStyle,
  Document,
  Footer,
  Header,
  HeadingLevel,
  LevelFormat,
  Packer,
  PageNumber,
  Paragraph,
  ShadingType,
  Table,
  TableCell,
  TableRow,
  TextRun,
  WidthType,
} from 'docx';
import { InlineRun, MarkdownBlock, parseMarkdownBlocks, runsToText } from './markdown-blocks';

export const DOCX_FONT = 'Arial';
const BODY_SIZE = 22; // half-points: 11 pt
const ACCENT = '1F3864';
const NUMBERING_REF = 'diktat-numbered';

export interface DocxExportOptions {
  /** Document title, e.g. "Protokoll" or "Zusammenfassung". */
  title: string;
  meetingTitle?: string;
  /** Date of the meeting; formatted as German long date. */
  date?: Date | string | null;
  /** Participants of the meeting, listed under the date. */
  participants?: string[];
  markdown: string;
}

export function formatGermanDate(date: Date | string | null | undefined): string {
  if (!date) return '';
  const d = typeof date === 'string' ? new Date(date) : date;
  if (Number.isNaN(d.getTime())) return '';
  return d.toLocaleDateString(getLocale(), { day: 'numeric', month: 'long', year: 'numeric' });
}

function textRuns(runs: InlineRun[], extra: { bold?: boolean; color?: string } = {}): TextRun[] {
  return runs.map(
    (run) =>
      new TextRun({
        text: run.text,
        bold: run.bold || extra.bold,
        italics: run.italic,
        color: extra.color,
        font: run.code ? 'Consolas' : undefined,
      })
  );
}

const HEADING_LEVELS = [
  HeadingLevel.HEADING_1,
  HeadingLevel.HEADING_2,
  HeadingLevel.HEADING_3,
  HeadingLevel.HEADING_4,
  HeadingLevel.HEADING_5,
  HeadingLevel.HEADING_6,
];

const CELL_BORDER = { style: BorderStyle.SINGLE, size: 4, color: 'A6A6A6' };

function tableFromBlock(block: Extract<MarkdownBlock, { type: 'table' }>): Table {
  const columns = Math.max(block.header.length, 1);
  const cell = (runs: InlineRun[], header: boolean) =>
    new TableCell({
      children: [new Paragraph({ children: textRuns(runs, { bold: header }) })],
      shading: header ? { type: ShadingType.CLEAR, color: 'auto', fill: 'D9E2F3' } : undefined,
      margins: { top: 60, bottom: 60, left: 100, right: 100 },
      borders: { top: CELL_BORDER, bottom: CELL_BORDER, left: CELL_BORDER, right: CELL_BORDER },
    });
  const row = (cells: InlineRun[][], header: boolean) =>
    new TableRow({
      tableHeader: header,
      children: Array.from({ length: columns }, (_, i) => cell(cells[i] ?? [], header)),
    });
  return new Table({
    width: { size: 100, type: WidthType.PERCENTAGE },
    rows: [row(block.header, true), ...block.rows.map((cells) => row(cells, false))],
  });
}

/** Build the docx document model (exported for tests). */
export function buildDocxDocument(options: DocxExportOptions): Document {
  const blocks = parseMarkdownBlocks(options.markdown);
  const children: (Paragraph | Table)[] = [];

  children.push(
    new Paragraph({
      heading: HeadingLevel.TITLE,
      children: [new TextRun({ text: options.title })],
      spacing: { after: 120 },
    })
  );
  const meta: [string, string][] = [];
  if (options.meetingTitle?.trim()) meta.push([t("Besprechung"), options.meetingTitle.trim()]);
  const date = formatGermanDate(options.date);
  if (date) meta.push([t("Datum"), date]);
  const participants = (options.participants ?? []).map((p) => p.trim()).filter(Boolean);
  if (participants.length) meta.push([t("Teilnehmende"), participants.join(', ')]);
  for (const [label, value] of meta) {
    children.push(
      new Paragraph({
        children: [new TextRun({ text: `${label}: `, bold: true }), new TextRun({ text: value })],
        spacing: { after: 40 },
      })
    );
  }
  children.push(
    new Paragraph({
      border: { bottom: { style: BorderStyle.SINGLE, size: 6, color: ACCENT, space: 4 } },
      spacing: { after: 240 },
      children: [],
    })
  );

  // Skip a leading Markdown H1 that only repeats the document title.
  let start = 0;
  const first = blocks[0];
  if (first?.type === 'heading' && first.level === 1 &&
      runsToText(first.runs).trim().toLowerCase() === options.title.trim().toLowerCase()) {
    start = 1;
  }

  let numberingInstance = 0;
  let previous: MarkdownBlock | undefined;
  for (const block of blocks.slice(start)) {
    switch (block.type) {
      case 'heading':
        children.push(
          new Paragraph({
            heading: HEADING_LEVELS[Math.min(block.level, 6) - 1],
            children: textRuns(block.runs),
          })
        );
        break;
      case 'paragraph':
        children.push(new Paragraph({ children: textRuns(block.runs), spacing: { after: 120 } }));
        break;
      case 'list-item': {
        const runs = block.checked === undefined
          ? block.runs
          : [{ text: block.checked ? '☒ ' : '☐ ' }, ...block.runs];
        if (block.ordered) {
          const startsList = previous?.type !== 'list-item' || (!previous.ordered && previous.level >= block.level);
          if (startsList) numberingInstance++;
          children.push(
            new Paragraph({
              children: textRuns(runs),
              numbering: { reference: NUMBERING_REF, level: block.level, instance: numberingInstance },
            })
          );
        } else {
          children.push(new Paragraph({ children: textRuns(runs), bullet: { level: block.level } }));
        }
        break;
      }
      case 'table':
        children.push(tableFromBlock(block));
        children.push(new Paragraph({ children: [] }));
        break;
      case 'rule':
        children.push(
          new Paragraph({
            border: { bottom: { style: BorderStyle.SINGLE, size: 4, color: 'A6A6A6', space: 4 } },
            children: [],
          })
        );
        break;
    }
    previous = block;
  }

  return new Document({
    creator: 'Diktino',
    title: [options.title, options.meetingTitle].filter(Boolean).join(' – '),
    styles: {
      default: {
        document: { run: { font: DOCX_FONT, size: BODY_SIZE }, paragraph: { spacing: { line: 276 } } },
        title: { run: { font: DOCX_FONT, size: 40, bold: true, color: ACCENT } },
        heading1: { run: { font: DOCX_FONT, size: 30, bold: true, color: ACCENT }, paragraph: { spacing: { before: 240, after: 120 } } },
        heading2: { run: { font: DOCX_FONT, size: 26, bold: true, color: ACCENT }, paragraph: { spacing: { before: 200, after: 100 } } },
        heading3: { run: { font: DOCX_FONT, size: 23, bold: true }, paragraph: { spacing: { before: 160, after: 80 } } },
        heading4: { run: { font: DOCX_FONT, size: 22, bold: true, italics: true } },
      },
    },
    numbering: {
      config: [
        {
          reference: NUMBERING_REF,
          levels: Array.from({ length: 9 }, (_, level) => ({
            level,
            format: [LevelFormat.DECIMAL, LevelFormat.LOWER_LETTER, LevelFormat.LOWER_ROMAN][level % 3],
            text: `%${level + 1}.`,
            alignment: AlignmentType.START,
            style: { paragraph: { indent: { left: 720 * (level + 1), hanging: 360 } } },
          })),
        },
      ],
    },
    sections: [
      {
        properties: {
          page: { margin: { top: 1417, bottom: 1134, left: 1417, right: 1134 } },
        },
        headers: {
          default: new Header({
            children: [
              new Paragraph({
                children: [new TextRun({ text: 'Diktino', bold: true, color: ACCENT, size: 24 })],
                border: { bottom: { style: BorderStyle.SINGLE, size: 6, color: ACCENT, space: 4 } },
              }),
            ],
          }),
        },
        footers: {
          default: new Footer({
            children: [
              new Paragraph({
                alignment: AlignmentType.RIGHT,
                children: [
                  new TextRun({ children: [t("Seite "), PageNumber.CURRENT, t(" von "), PageNumber.TOTAL_PAGES], color: '595959' }),
                ],
              }),
            ],
          }),
        },
        children,
      },
    ],
  });
}

/** Render the .docx file as bytes. */
export async function buildDocxBytes(options: DocxExportOptions): Promise<Uint8Array> {
  const buffer = await Packer.toArrayBuffer(buildDocxDocument(options));
  return new Uint8Array(buffer);
}
