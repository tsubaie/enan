import { cleanup, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { PersonRow } from './PersonRow';
import type { Person } from './types';

afterEach(cleanup);

const person: Person = {
    id: '0195c1f0-0000-7000-8000-00000000000a',
    revision: 1,
    full_name: 'Amal Hassan',
    display_name: null,
    honorific: null,
    organization: 'Enan',
    role_title: 'Chief of staff',
    kind: 'internal',
    email: null,
    phone: null,
    tags: ['board', 'finance', 'legal'],
    is_assignable: true,
    color_hue: null,
    initials: null,
    open_tasks: 3,
    late_tasks: 1,
    note_count: 2,
};

describe('PersonRow', () => {
    it('PEOPLE-B02: a card says who the person is and what they are carrying', () => {
        renderWithMessages(<PersonRow person={person} />);

        expect(screen.getByText('Amal Hassan')).toBeTruthy();
        expect(screen.getByText('AH')).toBeTruthy();
        expect(screen.getByText('Chief of staff').closest('[data-card-facts]')).toBeTruthy();
        expect(screen.getByText('3 open tasks')).toBeTruthy();
        expect(screen.getByText('1 late').className).toContain('text-danger');
        expect(screen.getByText('2 notes')).toBeTruthy();
        expect(screen.getByText('Internal')).toBeTruthy();
        expect(screen.getByText('finance')).toBeTruthy();
        expect(screen.queryByText('legal')).toBeNull();
    });

    it('PEOPLE-B02: someone with nothing open says so, and nothing about late tasks', () => {
        renderWithMessages(<PersonRow person={{ ...person, open_tasks: 0, late_tasks: 0, note_count: 0, tags: [] }} />);

        expect(screen.getByText('No open tasks')).toBeTruthy();
        expect(screen.queryByText(/late/u)).toBeNull();
        expect(screen.queryByText(/note/u)).toBeNull();
    });
});
