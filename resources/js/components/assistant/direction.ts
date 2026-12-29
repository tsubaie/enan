import type { CitationRef } from './types';

const ARABIC_RE = /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF]/g;
const LATIN_RE = /[A-Za-z]/g;
const CITE_RE = /\[\[cite:([a-z_]+):([0-9a-fA-F-]+)\]\]/g;

/** Detect dominant script direction for a reply (`ASST-B04`: Arabic RTL, English LTR). */
export function detectTextDirection(text: string, fallback: 'rtl' | 'ltr'): 'rtl' | 'ltr' {
    const cleaned = text.replace(CITE_RE, '');
    const arabicCount = cleaned.match(ARABIC_RE)?.length ?? 0;
    const latinCount = cleaned.match(LATIN_RE)?.length ?? 0;

    if (arabicCount === 0 && latinCount === 0) {
        return fallback;
    }
    return arabicCount >= latinCount ? 'rtl' : 'ltr';
}

export type ContentSegment = { kind: 'text'; text: string } | { kind: 'citation'; citation: CitationRef };

/** Split reply prose into text runs and verified inline citation chips (`ASST-B07`). */
export function splitInlineCitations(content: string, citations: CitationRef[]): ContentSegment[] {
    const byKey = new Map<string, CitationRef>();
    for (const citation of citations) {
        byKey.set(`${citation.entity_type}:${citation.id}`, citation);
    }

    const segments: ContentSegment[] = [];
    let lastIndex = 0;

    const pushText = (text: string) => {
        if (!text) return;
        const last = segments[segments.length - 1];
        if (last && last.kind === 'text') {
            last.text += text;
        } else {
            segments.push({ kind: 'text', text });
        }
    };

    for (const match of content.matchAll(CITE_RE)) {
        const index = match.index ?? 0;
        if (index > lastIndex) {
            pushText(content.slice(lastIndex, index));
        }
        const kind = match[1];
        const id = match[2];
        const found = byKey.get(`${kind}:${id}`);
        if (found && found.title) {
            segments.push({ kind: 'citation', citation: found });
        }
        lastIndex = index + match[0].length;
    }

    if (lastIndex < content.length) {
        pushText(content.slice(lastIndex));
    }

    return segments;
}
