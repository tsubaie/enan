import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { CreateNote } from './CreateNote';
import { templateBody } from './templates';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

const mount = () =>
    renderWithMessages(<CreateNote api={{ action: '/notes', cancel: () => {} }} today="2026-12-05" committees={[]} />);

describe('CreateNote', () => {
    it('NOTES-B01: a note needs only a title, and is dated today with no type and no content', () => {
        mount();
        fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'Board prep' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(posted).toHaveBeenCalledExactlyOnceWith('/notes', {
            title: 'Board prep',
            note_type: '',
            note_date: '2026-12-05',
            committee_id: '',
        });
    });

    it('NOTES-I01: a refused title is said under the field', () => {
        server.errors = { title: 'required' };
        mount();
        fireEvent.change(screen.getByLabelText('Note title'), { target: { value: 'x' } });
        fireEvent.click(screen.getByRole('button', { name: 'Create' }));

        expect(screen.getByRole('alert').textContent).toBe('Check the entered values.');
    });

    it('NOTES-B27: a template is its sections in the reader’s language, falling back to English', () => {
        expect(templateBody('meeting', 'en')).toContain('## Attendees\n@\n\n## Agenda\n- ');
        expect(templateBody('one_on_one', 'ar')).toContain('## نقاط الحديث\n- [ ] ');
        expect(templateBody('one_on_one', 'ar-u-nu-latn')).toContain('## نقاط الحديث\n- [ ] ');
        expect(templateBody('meeting', 'fr')).toBe(templateBody('meeting', 'en'));
        expect(templateBody('', 'en')).toBe('');
    });
});
