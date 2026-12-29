import { Fragment, type ReactNode } from 'react';

import { cn } from '@/lib/cn';

import { CitationChip } from './CitationChip';
import type { CitationRef } from './types';

type Props = {
    content: string;
    citations: CitationRef[];
    dir: 'rtl' | 'ltr';
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void;
    className?: string;
};

const CITE_RE = /^\[\[cite:([a-z_]+):([0-9a-fA-F-]+)\]\]/;
const HEADING_RE = /^(#{1,6})\s+(.*)$/;
const HR_RE = /^\s*(?:[-*_]\s*){3,}$/;
const UL_RE = /^(\s*)[-*•]\s+(.*)$/;
const OL_RE = /^(\s*)\d+[.)]\s+(.*)$/;
const TABLE_SEP_RE = /^\s*\|?(?:\s*:?-{3,}:?\s*\|)+\s*:?-{3,}:?\s*\|?\s*$/;

type ListNode = {
    ordered: boolean;
    indent: number;
    items: { text: string; children: ListNode[] }[];
};

function isSafeUrl(url: string): boolean {
    const trimmed = url.trim();
    return trimmed.startsWith('https://') || trimmed.startsWith('http://') || trimmed.startsWith('/');
}

function splitTableRow(line: string): string[] {
    const trimmed = line.trim().replace(/^\|/, '').replace(/\|$/, '');
    return trimmed.split('|').map((cell) => cell.trim());
}

/** ASST-B07: a chip already shows its record's name, so the same name written just before it is dropped. */
function withoutRepeatedNames(content: string, citations: CitationRef[]): string {
    return citations.reduce((text, { entity_type, id, title }) => {
        const marker = `[[cite:${entity_type}:${id}]]`;
        if (!title || !text.includes(marker)) return text;
        const name = title.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        const cite = marker.replace(/[[\]]/g, '\\$&');
        const repeated = new RegExp(`(?<![\\p{L}\\p{N}*_])(\\*\\*|__)?${name}\\1[ \\t]*(?=${cite})`, 'gu');

        return text.replace(repeated, '');
    }, content);
}

const SHORT_CELL = 16;

/** ASST-B10: a column of short values (dates, figures, a priority) is centred; names and sentences are not. */
function isShortColumn(rows: string[][], column: number): boolean {
    const cells = rows.map((row) => (row[column] ?? '').replace(/[*~`]/g, '').trim());

    return (
        column > 0 &&
        cells.some((cell) => cell !== '') &&
        cells.every((cell) => cell.length <= SHORT_CELL && !cell.includes('[[cite:'))
    );
}

/** Render inline Markdown (`**bold**`, `*italic*`, `~~del~~`, `` `code` ``, `[text](url)`, and `[[cite:kind:id]]`). */
function renderInline(
    text: string,
    citationMap: Map<string, CitationRef>,
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void,
    usedCitations: Set<string>,
    keyPrefix: string,
): ReactNode[] {
    const nodes: ReactNode[] = [];
    let i = 0;
    let plain = '';
    let tokenIndex = 0;

    const flushPlain = () => {
        if (plain) {
            nodes.push(<Fragment key={`${keyPrefix}-t-${tokenIndex++}`}>{plain}</Fragment>);
            plain = '';
        }
    };

    while (i < text.length) {
        const rest = text.slice(i);

        // 1. Inline record citation chip: [[cite:entity_type:uuid]]
        if (rest.startsWith('[[cite:')) {
            const match = rest.match(CITE_RE);
            if (match) {
                flushPlain();
                const mapKey = `${match[1]}:${match[2]}`;
                const citation = citationMap.get(mapKey);
                if (citation && citation.title) {
                    usedCitations.add(mapKey);
                    nodes.push(
                        <CitationChip
                            key={`${keyPrefix}-c-${tokenIndex++}`}
                            citation={citation}
                            onOpen={onOpenCitation}
                        />,
                    );
                }
                i += match[0].length;
                // Avoid awkward floating spaces before punctuation immediately following an inline pill.
                if (text[i] === ' ' && /^[\s]*[.,،؛:!?]/.test(text.slice(i))) {
                    while (text[i] === ' ') {
                        i += 1;
                    }
                }
                continue;
            }
            // Hide incomplete trailing citation marker while streaming.
            if (!rest.includes(']]')) {
                break;
            }
        }

        // 2. Inline code: `code`
        if (text[i] === '`') {
            const end = text.indexOf('`', i + 1);
            if (end !== -1) {
                flushPlain();
                nodes.push(
                    <code key={`${keyPrefix}-code-${tokenIndex++}`} dir="ltr">
                        {text.slice(i + 1, end)}
                    </code>,
                );
                i = end + 1;
                continue;
            }
        }

        // 3. Bold: **...** or __...__
        if (rest.startsWith('**') || rest.startsWith('__')) {
            const marker = rest.slice(0, 2);
            const end = text.indexOf(marker, i + 2);
            if (end !== -1 && end > i + 2) {
                flushPlain();
                const inner = text.slice(i + 2, end);
                nodes.push(
                    <strong key={`${keyPrefix}-b-${tokenIndex++}`} className="font-semibold text-text">
                        {renderInline(inner, citationMap, onOpenCitation, usedCitations, `${keyPrefix}-b${tokenIndex}`)}
                    </strong>,
                );
                i = end + 2;
                continue;
            }
        }

        // 4. Strikethrough: ~~...~~
        if (rest.startsWith('~~')) {
            const end = text.indexOf('~~', i + 2);
            if (end !== -1 && end > i + 2) {
                flushPlain();
                const inner = text.slice(i + 2, end);
                nodes.push(
                    <del key={`${keyPrefix}-d-${tokenIndex++}`} className="opacity-75">
                        {renderInline(inner, citationMap, onOpenCitation, usedCitations, `${keyPrefix}-d${tokenIndex}`)}
                    </del>,
                );
                i = end + 2;
                continue;
            }
        }

        // 5. Italic: *...* (not ** and not lone bullet/space)
        if (text[i] === '*' && text[i + 1] !== '*' && text[i + 1] !== ' ') {
            const end = text.indexOf('*', i + 1);
            if (end !== -1 && end > i + 1 && text[end - 1] !== ' ') {
                flushPlain();
                const inner = text.slice(i + 1, end);
                nodes.push(
                    <em key={`${keyPrefix}-i-${tokenIndex++}`}>
                        {renderInline(inner, citationMap, onOpenCitation, usedCitations, `${keyPrefix}-i${tokenIndex}`)}
                    </em>,
                );
                i = end + 1;
                continue;
            }
        }

        // 6. Markdown link: [label](url)
        if (text[i] === '[' && !rest.startsWith('[[')) {
            const closeBracket = text.indexOf(']', i + 1);
            if (closeBracket !== -1 && text[closeBracket + 1] === '(') {
                const closeParen = text.indexOf(')', closeBracket + 2);
                if (closeParen !== -1) {
                    const label = text.slice(i + 1, closeBracket);
                    const href = text.slice(closeBracket + 2, closeParen).trim();
                    if (isSafeUrl(href)) {
                        flushPlain();
                        const external = href.startsWith('http://') || href.startsWith('https://');
                        nodes.push(
                            <a
                                key={`${keyPrefix}-a-${tokenIndex++}`}
                                href={href}
                                target={external ? '_blank' : undefined}
                                rel={external ? 'noopener noreferrer' : undefined}
                            >
                                {renderInline(
                                    label,
                                    citationMap,
                                    onOpenCitation,
                                    usedCitations,
                                    `${keyPrefix}-a${tokenIndex}`,
                                )}
                            </a>,
                        );
                        i = closeParen + 1;
                        continue;
                    }
                }
            }
        }

        plain += text[i];
        i += 1;
    }

    flushPlain();
    return nodes;
}

function parseListBlock(lines: string[], startIndex: number): { list: ListNode; nextIndex: number } {
    const firstLine = lines[startIndex] ?? '';
    const firstUl = firstLine.match(UL_RE);
    const firstOl = firstLine.match(OL_RE);
    const ordered = Boolean(firstOl && !firstUl);
    const baseIndent = (firstUl?.[1] ?? firstOl?.[1] ?? '').length;

    const root: ListNode = { ordered, indent: baseIndent, items: [] };
    const stack: ListNode[] = [root];
    let index = startIndex;

    while (index < lines.length) {
        const line = lines[index] ?? '';
        const ulMatch = line.match(UL_RE);
        const olMatch = line.match(OL_RE);
        const match = ulMatch ?? olMatch;
        if (!match) break;

        const isOrdered = Boolean(olMatch && !ulMatch);
        const indent = match[1].length;
        const itemText = match[2];

        while (stack.length > 1 && indent < stack[stack.length - 1].indent) {
            stack.pop();
        }

        const current = stack[stack.length - 1];
        if (indent > current.indent && current.items.length > 0) {
            const nested: ListNode = { ordered: isOrdered, indent, items: [{ text: itemText, children: [] }] };
            current.items[current.items.length - 1].children.push(nested);
            stack.push(nested);
        } else {
            current.items.push({ text: itemText, children: [] });
        }

        index += 1;
    }

    return { list: root, nextIndex: index };
}

function renderListNode(
    list: ListNode,
    citationMap: Map<string, CitationRef>,
    onOpenCitation: (citation: CitationRef, trigger: HTMLElement) => void,
    usedCitations: Set<string>,
    keyPrefix: string,
): ReactNode {
    const Tag = list.ordered ? 'ol' : 'ul';
    return (
        <Tag key={keyPrefix}>
            {list.items.map((item, idx) => (
                <li key={`${keyPrefix}-li-${idx}`}>
                    {renderInline(item.text, citationMap, onOpenCitation, usedCitations, `${keyPrefix}-li-${idx}`)}
                    {item.children.map((child, childIdx) =>
                        renderListNode(
                            child,
                            citationMap,
                            onOpenCitation,
                            usedCitations,
                            `${keyPrefix}-li-${idx}-sub-${childIdx}`,
                        ),
                    )}
                </li>
            ))}
        </Tag>
    );
}

/** Pure Markdown renderer for Assistant replies using Enan's `.markdown` typography + inline citation chips. */
export function AssistantMarkdown({ content, citations, dir, onOpenCitation, className }: Props) {
    const citationMap = new Map<string, CitationRef>();
    for (const citation of citations) {
        citationMap.set(`${citation.entity_type}:${citation.id}`, citation);
    }
    const usedCitations = new Set<string>();

    const lines = withoutRepeatedNames(content, citations).replace(/\r\n/g, '\n').split('\n');
    const blocks: ReactNode[] = [];
    let i = 0;

    while (i < lines.length) {
        const line = lines[i] ?? '';

        // Blank line
        if (!line.trim()) {
            i += 1;
            continue;
        }

        // Fenced code block
        if (line.trimStart().startsWith('```')) {
            const codeLines: string[] = [];
            i += 1;
            while (i < lines.length && !lines[i].trimStart().startsWith('```')) {
                codeLines.push(lines[i]);
                i += 1;
            }
            if (i < lines.length) i += 1;
            blocks.push(
                <pre key={`pre-${i}`} dir="ltr" className="overflow-x-auto p-3 text-xs">
                    <code>{codeLines.join('\n')}</code>
                </pre>,
            );
            continue;
        }

        // Horizontal rule
        if (HR_RE.test(line)) {
            blocks.push(<hr key={`hr-${i}`} className="my-3 border-border/60" />);
            i += 1;
            continue;
        }

        // Heading
        const headingMatch = line.match(HEADING_RE);
        if (headingMatch) {
            const level = headingMatch[1].length;
            const headingContent = renderInline(headingMatch[2], citationMap, onOpenCitation, usedCitations, `h-${i}`);
            const HeadingTag = `h${Math.min(level, 4)}` as 'h1' | 'h2' | 'h3' | 'h4';
            blocks.push(<HeadingTag key={`h-${i}`}>{headingContent}</HeadingTag>);
            i += 1;
            continue;
        }

        // Blockquote
        if (line.trimStart().startsWith('>')) {
            const quoteLines: string[] = [];
            const start = i;
            while (i < lines.length && lines[i].trimStart().startsWith('>')) {
                quoteLines.push(lines[i].trimStart().replace(/^>\s?/, ''));
                i += 1;
            }
            blocks.push(
                <blockquote key={`bq-${start}`}>
                    {quoteLines.map((qLine, qIdx) => (
                        <p key={`bq-${start}-${qIdx}`}>
                            {renderInline(qLine, citationMap, onOpenCitation, usedCitations, `bq-${start}-${qIdx}`)}
                        </p>
                    ))}
                </blockquote>,
            );
            continue;
        }

        // Table
        if (line.includes('|') && i + 1 < lines.length && TABLE_SEP_RE.test(lines[i + 1])) {
            const start = i;
            const headers = splitTableRow(line);
            i += 2;
            const rows: string[][] = [];
            while (i < lines.length && lines[i].includes('|') && lines[i].trim()) {
                rows.push(splitTableRow(lines[i]));
                i += 1;
            }
            const short = headers.map((_, column) => isShortColumn(rows, column));
            blocks.push(
                <div key={`tbl-${start}`} className="answer-table">
                    <table>
                        <thead>
                            <tr>
                                {headers.map((header, hIdx) => (
                                    <th key={hIdx} scope="col" data-short={short[hIdx] || undefined}>
                                        {renderInline(
                                            header,
                                            citationMap,
                                            onOpenCitation,
                                            usedCitations,
                                            `th-${start}-${hIdx}`,
                                        )}
                                    </th>
                                ))}
                            </tr>
                        </thead>
                        <tbody>
                            {rows.map((row, rIdx) => (
                                <tr key={rIdx}>
                                    {row.map((cell, cIdx) => (
                                        <td key={cIdx} data-short={short[cIdx] || undefined}>
                                            {renderInline(
                                                cell,
                                                citationMap,
                                                onOpenCitation,
                                                usedCitations,
                                                `td-${start}-${rIdx}-${cIdx}`,
                                            )}
                                        </td>
                                    ))}
                                </tr>
                            ))}
                        </tbody>
                    </table>
                </div>,
            );
            continue;
        }

        // Lists (bullet or numbered, with nested sublists)
        if (UL_RE.test(line) || OL_RE.test(line)) {
            const start = i;
            const { list, nextIndex } = parseListBlock(lines, i);
            blocks.push(renderListNode(list, citationMap, onOpenCitation, usedCitations, `list-${start}`));
            i = nextIndex;
            continue;
        }

        // Paragraph: accumulate until blank line or block boundary
        const paraLines: string[] = [];
        const start = i;
        while (
            i < lines.length &&
            lines[i].trim() !== '' &&
            !lines[i].trimStart().startsWith('```') &&
            !HEADING_RE.test(lines[i]) &&
            !HR_RE.test(lines[i]) &&
            !lines[i].trimStart().startsWith('>') &&
            !UL_RE.test(lines[i]) &&
            !OL_RE.test(lines[i]) &&
            !(lines[i].includes('|') && i + 1 < lines.length && TABLE_SEP_RE.test(lines[i + 1]))
        ) {
            paraLines.push(lines[i]);
            i += 1;
        }

        blocks.push(
            <p key={`p-${start}`}>
                {paraLines.map((pLine, pIdx) => (
                    <Fragment key={`pl-${start}-${pIdx}`}>
                        {pIdx > 0 && <br />}
                        {renderInline(pLine, citationMap, onOpenCitation, usedCitations, `p-${start}-${pIdx}`)}
                    </Fragment>
                ))}
            </p>,
        );
    }

    // The map, not the list: a record two tools read is cited once.
    const extraCitations = [...citationMap].filter(([key, c]) => c.title && !usedCitations.has(key)).map(([, c]) => c);

    return (
        <div dir={dir} className={cn('grid grid-cols-1 gap-2.5', className)}>
            <div className="markdown text-[15px] text-text">{blocks}</div>
            {extraCitations.length > 0 && (
                <div className="flex flex-wrap items-center gap-1 pt-0.5">
                    {extraCitations.map((citation) => (
                        <CitationChip
                            key={`${citation.entity_type}:${citation.id}`}
                            citation={citation}
                            onOpen={onOpenCitation}
                        />
                    ))}
                </div>
            )}
        </div>
    );
}
