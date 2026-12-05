import { cleanup, fireEvent, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AddEntryForm } from './Notes';

const visit = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ href, children }: { href: string; children: ReactNode }) => <a href={href}>{children}</a>,
    router: { visit, reload: () => {}, get: () => {} },
    usePage: () => ({ url: '/admin', props: {}, flash: {} }),
}));

beforeEach(() => visit.mockReset());
afterEach(cleanup);

const names = { id: 'Identifier', en: 'English label', ar: 'Arabic label', add: 'Add type' };
const type = (label: string, value: string) => fireEvent.change(screen.getByLabelText(label), { target: { value } });

test('ADMIN-B08: a type is added by a new identifier and a label in each language', () => {
    const added = vi.fn();

    renderWithMessages(<AddEntryForm names={names} taken={['other']} onAdd={added} />);
    type('Identifier', 'Site_Visit');
    type('English label', ' Site visit ');
    type('Arabic label', 'زيارة موقع');
    fireEvent.click(screen.getByRole('button', { name: 'Add type' }));

    expect(added).toHaveBeenCalledExactlyOnceWith('site_visit', { en: 'Site visit', ar: 'زيارة موقع' });
});

test('ADMIN-B08: an identifier already in the list cannot be added again', () => {
    renderWithMessages(<AddEntryForm names={names} taken={['other']} onAdd={() => {}} />);
    type('Identifier', 'other');
    type('English label', 'Other');
    type('Arabic label', 'أخرى');

    expect(screen.getByRole('button', { name: 'Add type' })).toHaveProperty('disabled', true);
});
