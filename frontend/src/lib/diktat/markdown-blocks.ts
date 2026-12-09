/**
 * Diktino: a small Markdown reader for exports (Word, plain text).
 *
 * Covers what the user's AI provider returns for Zusammenfassung and
 * Protokoll: headings, paragraphs, bullet and numbered lists (nested by
 * indentation), GFM pipe tables, horizontal rules and inline **bold**,
 * *italic* and `code`. Anything else is kept as plain paragraph text.
 */

export interface InlineRun {
  text: string;
  bold?: boolean;
  italic?: boolean;
  code?: boolean;
}

export type MarkdownBlock =
  | { type: 'heading'; level: number; runs: InlineRun[] }
  | { type: 'paragraph'; runs: InlineRun[] }
  | { type: 'list-item'; ordered: boolean; level: number; number: number; checked?: boolean; runs: InlineRun[] }
  | { type: 'table'; header: InlineRun[][]; rows: InlineRun[][][] }
  | { type: 'rule' };

const HEADING_RE = /^(#{1,6})\s+(.*?)\s*#*\s*$/;
const BULLET_RE = /^(\s*)[-*+]\s+(.*)$/;
const ORDERED_RE = /^(\s*)(\d+)[.)]\s+(.*)$/;
const RULE_RE = /^\s{0,3}([-*_])(\s*\1){2,}\s*$/;
const TABLE_SEPARATOR_RE = /^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)*\|?\s*$/;
const TASK_RE = /^\[([ xX])\]\s+(.*)$/;

/** Parse inline emphasis. Unmatched markers are kept as text. */
export function parseInline(text: string): InlineRun[] {
  const runs: InlineRun[] = [];
  const re = /(\*\*|__)(.+?)\1|(\*|_)(?!\s)(.+?)(?<!\s)\3|`([^`]+)`/g;
  let last = 0;
  let match: RegExpExecArray | null;
  const push = (run: InlineRun) => {
    if (run.text) runs.push(run);
  };
  while ((match = re.exec(text)) !== null) {
    // `snake_case_words` should not become italic.
    if (match[3] === '_' && /\w/.test(text[match.index - 1] ?? '')) continue;
    push({ text: text.slice(last, match.index) });
    if (match[2] !== undefined) {
      for (const inner of parseInline(match[2])) push({ ...inner, bold: true });
    } else if (match[4] !== undefined) {
      for (const inner of parseInline(match[4])) push({ ...inner, italic: true });
    } else if (match[5] !== undefined) {
      push({ text: match[5], code: true });
    }
    last = match.index + match[0].length;
  }
  push({ text: text.slice(last) });
  return runs.map((run) => ({ ...run, text: unescapeMarkdown(stripLinks(run.text)) }));
}

/** `[label](url)` -> `label (url)`; keeps exports readable without hyperlinks. */
function stripLinks(text: string): string {
  return text.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_m, label: string, url: string) =>
    label === url ? label : `${label} (${url})`
  );
}

function unescapeMarkdown(text: string): string {
  return text.replace(/\\([\\`*_{}\[\]()#+\-.!|>])/g, '$1');
}

function splitTableRow(line: string): string[] {
  let row = line.trim();
  if (row.startsWith('|')) row = row.slice(1);
  if (row.endsWith('|') && !row.endsWith('\\|')) row = row.slice(0, -1);
  const cells: string[] = [];
  let current = '';
  for (let i = 0; i < row.length; i++) {
    if (row[i] === '\\' && row[i + 1] === '|') {
      current += '|';
      i++;
    } else if (row[i] === '|') {
      cells.push(current.trim());
      current = '';
    } else {
      current += row[i];
    }
  }
  cells.push(current.trim());
  return cells;
}

function indentLevel(indent: string): number {
  const width = indent.replace(/\t/g, '    ').length;
  return Math.min(Math.floor(width / 2), 8);
}

export function parseMarkdownBlocks(markdown: string): MarkdownBlock[] {
  const lines = markdown.replace(/\r\n?/g, '\n').split('\n');
  const blocks: MarkdownBlock[] = [];
  let paragraph: string[] = [];
  let inFence = false;
  let fence: string[] = [];
  // Indentation of list levels, so "  - " under "1. " nests correctly.
  const listIndents: number[] = [];

  const flushParagraph = () => {
    if (paragraph.length) {
      blocks.push({ type: 'paragraph', runs: parseInline(paragraph.join(' ')) });
      paragraph = [];
    }
  };

  const listLevel = (indent: string): number => {
    const width = indent.replace(/\t/g, '    ').length;
    while (listIndents.length && listIndents[listIndents.length - 1] > width) listIndents.pop();
    if (!listIndents.length || listIndents[listIndents.length - 1] < width) listIndents.push(width);
    return Math.min(listIndents.length - 1, indentLevel(indent) + 1, 8);
  };

  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];

    if (/^\s*(```|~~~)/.test(line)) {
      if (inFence) {
        blocks.push({ type: 'paragraph', runs: [{ text: fence.join('\n'), code: true }] });
        fence = [];
        inFence = false;
      } else {
        flushParagraph();
        inFence = true;
      }
      continue;
    }
    if (inFence) {
      fence.push(line);
      continue;
    }

    if (!line.trim()) {
      flushParagraph();
      continue;
    }

    const heading = HEADING_RE.exec(line);
    if (heading) {
      flushParagraph();
      listIndents.length = 0;
      blocks.push({ type: 'heading', level: heading[1].length, runs: parseInline(heading[2]) });
      continue;
    }

    if (RULE_RE.test(line)) {
      flushParagraph();
      listIndents.length = 0;
      blocks.push({ type: 'rule' });
      continue;
    }

    if (line.includes('|') && i + 1 < lines.length && TABLE_SEPARATOR_RE.test(lines[i + 1])) {
      flushParagraph();
      listIndents.length = 0;
      const header = splitTableRow(line).map(parseInline);
      const rows: InlineRun[][][] = [];
      i += 2;
      while (i < lines.length && lines[i].trim() && lines[i].includes('|')) {
        const cells = splitTableRow(lines[i]);
        while (cells.length < header.length) cells.push('');
        rows.push(cells.slice(0, Math.max(header.length, 1)).map(parseInline));
        i++;
      }
      i--;
      blocks.push({ type: 'table', header, rows });
      continue;
    }

    const bullet = BULLET_RE.exec(line);
    const ordered = bullet ? null : ORDERED_RE.exec(line);
    if (bullet || ordered) {
      flushParagraph();
      const indent = (bullet ?? ordered)![1];
      let text = bullet ? bullet[2] : ordered![3];
      let checked: boolean | undefined;
      const task = TASK_RE.exec(text);
      if (task) {
        checked = task[1].toLowerCase() === 'x';
        text = task[2];
      }
      blocks.push({
        type: 'list-item',
        ordered: !!ordered,
        level: listLevel(indent),
        number: ordered ? parseInt(ordered[2], 10) : 0,
        checked,
        runs: parseInline(text),
      });
      continue;
    }

    // Continuation line of a list item (indented, no marker).
    const previous = blocks[blocks.length - 1];
    if (!paragraph.length && previous?.type === 'list-item' && /^\s+\S/.test(line)) {
      previous.runs.push({ text: ' ' }, ...parseInline(line.trim()));
      continue;
    }

    listIndents.length = 0;
    paragraph.push(line.trim().replace(/^>\s?/, ''));
  }
  if (inFence && fence.length) {
    blocks.push({ type: 'paragraph', runs: [{ text: fence.join('\n'), code: true }] });
  }
  flushParagraph();
  return blocks;
}

export function runsToText(runs: InlineRun[]): string {
  return runs.map((run) => run.text).join('');
}

/** Plain-text rendering for "Als Text speichern" and clipboard use. */
export function markdownToPlainText(markdown: string): string {
  const out: string[] = [];
  let previous: MarkdownBlock['type'] | null = null;
  for (const block of parseMarkdownBlocks(markdown)) {
    const separate = previous !== null && !(previous === 'list-item' && block.type === 'list-item');
    if (separate) out.push('');
    switch (block.type) {
      case 'heading': {
        const text = runsToText(block.runs);
        out.push(text);
        if (block.level <= 2) out.push((block.level === 1 ? '=' : '-').repeat(Math.min(text.length, 80)));
        break;
      }
      case 'paragraph':
        out.push(runsToText(block.runs));
        break;
      case 'list-item': {
        const indent = '   '.repeat(block.level);
        const marker = block.checked !== undefined
          ? (block.checked ? '[x]' : '[ ]')
          : block.ordered ? `${block.number}.` : '•';
        out.push(`${indent}${marker} ${runsToText(block.runs)}`);
        break;
      }
      case 'table': {
        const rows = [block.header, ...block.rows].map((row) => row.map(runsToText));
        const widths = block.header.map((_, col) =>
          Math.min(40, Math.max(...rows.map((row) => (row[col] ?? '').length)))
        );
        const fmt = (row: string[]) => widths.map((w, col) => (row[col] ?? '').padEnd(w)).join(' | ').trimEnd();
        out.push(fmt(rows[0]));
        out.push(widths.map((w) => '-'.repeat(Math.max(w, 1))).join('-+-'));
        for (const row of rows.slice(1)) out.push(fmt(row));
        break;
      }
      case 'rule':
        out.push('—'.repeat(20));
        break;
    }
    previous = block.type;
  }
  return out.join('\n').replace(/\n{3,}/g, '\n\n').trim() + '\n';
}
