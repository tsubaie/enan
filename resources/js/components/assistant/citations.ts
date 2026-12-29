import type { CitationRef } from './types';

/** ASST-B07: a chip already shows its record's name, so the same name written just before it is dropped. */
export function withoutRepeatedNames(content: string, citations: CitationRef[]): string {
    return citations.reduce((text, { entity_type, id, title }) => {
        const marker = `[[cite:${entity_type}:${id}]]`;
        if (!title || !text.includes(marker)) return text;
        const name = title.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
        const cite = marker.replace(/[[\]]/g, '\\$&');
        const repeated = new RegExp(`(?<![\\p{L}\\p{N}*_])(\\*\\*|__)?${name}\\1[ \\t]*(?=${cite})`, 'gu');

        return text.replace(repeated, '');
    }, content);
}

/** ASST-B15: a message to paste elsewhere, with each record's name where its link was. */
export function asPlainText(content: string, citations: CitationRef[]): string {
    const titles = new Map(citations.map(({ entity_type, id, title }) => [`${entity_type}:${id}`, title]));

    return withoutRepeatedNames(content, citations)
        .replace(/\[\[cite:([a-z_]+:[0-9a-fA-F-]+)\]\]/g, (_, record: string) => titles.get(record) ?? '')
        .trim();
}
