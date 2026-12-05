import type { ListPatch, PanelState } from './types';

// The page's address is the source of truth for what the record panel shows (ADR 0086). These
// functions only read and rewrite addresses; the adapter is what visits them.
const base = 'http://entity.invalid';

/** EP-B01: `new=1` wins over `panel`. */
export function readPanel(url: string): PanelState {
    const query = new URL(url, base).searchParams;
    const creating = query.get('new') === '1';

    return { creating, panel: creating ? null : query.get('panel') || null };
}

/** EP-B01: opening create removes `panel`, and opening a record removes `new`. */
export function panelUrl(url: string, next: Partial<PanelState>): string {
    const target = new URL(url, base);

    target.searchParams.delete('panel');
    target.searchParams.delete('new');
    // EP-B44: an expanded field belongs to the record and the list it was opened on.
    target.searchParams.delete('focus');

    if (next.creating) {
        target.searchParams.set('new', '1');
    } else if (next.panel) {
        target.searchParams.set('panel', next.panel);
    }

    return `${target.pathname}${target.search}`;
}

/** What the panel is keyed by: the record's id, `new` for the create form, or nothing. */
export function panelKey(state: PanelState): string | null {
    return state.creating ? 'new' : state.panel;
}

/**
 * EP-B01: changing the view, the search, the sort or a facet clears the open record. A blank value removes
 * its key, so the address carries only what the reader chose.
 */
export function listUrl(url: string, { facets, ...patch }: ListPatch): string {
    const target = new URL(url, base);

    target.searchParams.delete('panel');
    target.searchParams.delete('new');
    // EP-B44: an expanded field belongs to the record and the list it was opened on.
    target.searchParams.delete('focus');

    for (const [key, value] of Object.entries({ ...patch, ...facets })) {
        if (value) {
            target.searchParams.set(key, value);
        } else {
            target.searchParams.delete(key);
        }
    }

    return `${target.pathname}${target.search}`;
}

/** EP-B03: the same record, in the view that holds every open one, with no search and no facet. */
export function showAllUrl(url: string, facets: string[] = []): string {
    const target = new URL(url, base);

    target.searchParams.set('view', 'all');
    target.searchParams.delete('q');

    for (const key of facets) {
        target.searchParams.delete(key);
    }

    return `${target.pathname}${target.search}`;
}
