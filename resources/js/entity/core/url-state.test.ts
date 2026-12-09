import { describe, expect, it } from 'vite-plus/test';

import {
    listUrl,
    panelKey,
    panelUrl,
    readPanel,
    readReturn,
    returnOrigin,
    showAllUrl,
    withoutReturn,
    withReturn,
} from './url-state';

describe('url-state', () => {
    it('EP-B01: new=1 wins over panel', () => {
        expect(readPanel('/tasks?panel=abc&new=1')).toEqual({ panel: null, creating: true });
        expect(readPanel('/tasks?panel=abc')).toEqual({ panel: 'abc', creating: false });
        expect(readPanel('/tasks?panel=')).toEqual({ panel: null, creating: false });
        expect(readPanel('/tasks')).toEqual({ panel: null, creating: false });
    });

    it('EP-B01: opening create removes panel, and opening a record removes new', () => {
        expect(panelUrl('/tasks?view=today&panel=abc', { creating: true })).toBe('/tasks?view=today&new=1');
        expect(panelUrl('/tasks?view=today&new=1', { panel: 'abc' })).toBe('/tasks?view=today&panel=abc');
    });

    it('EP-B02: closing keeps every other part of the address', () => {
        expect(panelUrl('/tasks?view=today&panel=abc', {})).toBe('/tasks?view=today');
        expect(panelUrl('/tasks?panel=abc', {})).toBe('/tasks');
        // EP-B44: an expanded field does not follow the reader to another record or another list.
        expect(panelUrl('/notes?panel=abc&focus=content', { panel: 'def' })).toBe('/notes?panel=def');
        expect(listUrl('/notes?panel=abc&focus=content', { view: 'archived' })).toBe('/notes?view=archived');
    });

    it('EP-B01: changing the view, the search or the sort clears the open record', () => {
        expect(listUrl('/tasks?view=today&panel=abc', { view: 'inbox' })).toBe('/tasks?view=inbox');
        expect(listUrl('/tasks?view=today&new=1', { q: 'lease' })).toBe('/tasks?view=today&q=lease');
        expect(listUrl('/tasks?view=all&q=lease&sort=title', { q: '', sort: '' })).toBe('/tasks?view=all');
    });

    it('EP-B03: Show in All keeps the open record and drops the search', () => {
        expect(showAllUrl('/tasks?view=today&q=lease&panel=abc')).toBe('/tasks?view=all&panel=abc');
        expect(showAllUrl('/tasks?panel=abc')).toBe('/tasks?panel=abc&view=all');
    });

    it('TASKS-B05: a facet travels under its own key, and an empty one leaves the address', () => {
        expect(listUrl('/tasks?view=all&panel=abc', { facets: { priority: 'urgent' } })).toBe(
            '/tasks?view=all&priority=urgent',
        );
        expect(listUrl('/tasks?view=all&priority=urgent&due=2026-12-06', { facets: { priority: '' } })).toBe(
            '/tasks?view=all&due=2026-12-06',
        );
        expect(showAllUrl('/tasks?view=today&priority=urgent&panel=abc', ['priority', 'due'])).toBe(
            '/tasks?view=all&panel=abc',
        );
    });

    it('keys the panel by what it shows', () => {
        expect(panelKey({ panel: 'abc', creating: false })).toBe('abc');
        expect(panelKey({ panel: null, creating: true })).toBe('new');
        expect(panelKey({ panel: null, creating: false })).toBeNull();
    });

    it('EP-B57: a link remembers the record it came from, one step back only, and never its name', () => {
        const from = '/committees?view=all&panel=c1&return_to=%2Fnotes%3Fpanel%3Dn0';
        const href = withReturn('/notes?panel=n1', from);

        expect(href).toBe('/notes?panel=n1&return_to=%2Fcommittees%3Fview%3Dall%26panel%3Dc1');
        expect(readReturn(href)).toEqual({ href: '/committees?view=all&panel=c1', page: 'committees' });
        expect(returnOrigin(from)).toBe('/committees?view=all&panel=c1');
    });

    it('EP-B57: only a record page of this app is a way back', () => {
        const back = (to: string) => readReturn(`/notes?panel=n1&return_to=${encodeURIComponent(to)}`);

        expect(back('/tasks?view=all&panel=t1')).toEqual({ href: '/tasks?view=all&panel=t1', page: 'tasks' });
        expect(back('https://evil.example/committees')).toBeNull();
        expect(back('//evil.example/committees')).toBeNull();
        expect(back('/\\evil.example/committees')).toBeNull();
        expect(back('/admin/users')).toBeNull();
        expect(back('/committees/../admin')).toBeNull();
        expect(back('javascript:alert(1)')).toBeNull();
        expect(readReturn('/notes?panel=n1')).toBeNull();
    });

    it('EP-B57: opening another record, closing, or changing the list leaves the way back behind', () => {
        const url = '/notes?panel=n1&return_to=%2Fcommittees%3Fpanel%3Dc1';

        expect(panelUrl(url, { panel: 'n2' })).toBe('/notes?panel=n2');
        expect(panelUrl(url, { panel: null })).toBe('/notes');
        expect(listUrl(url, { view: 'all' })).toBe('/notes?view=all');
        expect(withoutReturn(`http://localhost:8000${url}`)).toBe('http://localhost:8000/notes?panel=n1');
    });
});
