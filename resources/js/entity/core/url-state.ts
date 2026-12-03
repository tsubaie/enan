import type { PanelState } from './types';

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
