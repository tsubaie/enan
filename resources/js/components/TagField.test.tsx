import { cleanup, fireEvent, screen } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, describe, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { TagField } from './TagField';

afterEach(cleanup);

const mount = (tags: string[], suggestions = ['board', 'finance', 'legal']) => {
    const save = vi.fn<(tags: string[]) => void>();

    renderWithMessages(<TagField tags={tags} suggestions={suggestions} save={save} />);

    return { save, input: screen.getByRole('combobox', { name: 'Add a tag' }) };
};

describe('TagField', () => {
    it('PEOPLE-B10: offers the tags in use that are not on the record, and adds the one picked', () => {
        const { save, input } = mount(['Board']);

        fireEvent.focus(input);

        expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual(['finance', 'legal']);

        fireEvent.mouseDown(screen.getByRole('option', { name: 'legal' }));

        expect(save).toHaveBeenCalledExactlyOnceWith(['Board', 'legal']);
    });

    it('PEOPLE-B10: a new name is added with Enter or a comma, once, whatever its case', () => {
        const { save, input } = mount(['Board']);

        fireEvent.change(input, { target: { value: ' donors ' } });

        expect(screen.getByRole('option', { name: 'Add "donors"' })).toBeTruthy();

        fireEvent.keyDown(input, { key: 'Enter' });
        fireEvent.change(input, { target: { value: 'BOARD' } });
        fireEvent.keyDown(input, { key: ',' });

        expect(save).toHaveBeenCalledExactlyOnceWith(['Board', 'donors']);
    });

    it('PEOPLE-B10: a second tag added before the first is saved keeps the first', () => {
        const { save, input } = mount([]);

        fireEvent.change(input, { target: { value: 'board' } });
        fireEvent.keyDown(input, { key: 'Enter' });
        fireEvent.change(input, { target: { value: 'legal' } });
        fireEvent.keyDown(input, { key: 'Enter' });

        expect(save).toHaveBeenLastCalledWith(['board', 'legal']);
    });

    it('PEOPLE-B10: the reply to an earlier save does not drop a tag added since', () => {
        const save = vi.fn<(tags: string[]) => void>();

        function Record() {
            const [saved, setSaved] = useState<string[]>([]);

            return (
                <>
                    <TagField tags={saved} suggestions={[]} save={save} />
                    <button onClick={() => setSaved(['board'])}>reply</button>
                </>
            );
        }

        renderWithMessages(<Record />);

        const add = (tag: string) => {
            const input = screen.getByRole('combobox');

            fireEvent.change(input, { target: { value: tag } });
            fireEvent.keyDown(input, { key: 'Enter' });
        };

        add('board');
        add('legal');
        fireEvent.click(screen.getByRole('button', { name: 'reply' }));
        add('finance');

        expect(save).toHaveBeenLastCalledWith(['board', 'legal', 'finance']);
    });

    it('PEOPLE-B10: the list closes when a tag is added, and does not come back by itself', () => {
        const { input } = mount(['a', 'b', 'c', 'd']);

        fireEvent.focus(input);
        expect(screen.getByRole('listbox')).toBeTruthy();

        fireEvent.mouseDown(screen.getByRole('option', { name: 'legal' }));
        expect(screen.queryByRole('listbox')).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: 'Remove tag legal' }));
        expect(screen.queryByRole('listbox')).toBeNull();
    });

    it('PEOPLE-B10: the list stays while a long name scrolls inside the input, and closes when the page scrolls', () => {
        const { input } = mount([]);

        fireEvent.focus(input);
        fireEvent.scroll(input);
        expect(screen.getByRole('listbox')).toBeTruthy();

        fireEvent.scroll(document.body);
        expect(screen.queryByRole('listbox')).toBeNull();
    });

    it('PEOPLE-B10: a chip is removed by the button inside it', () => {
        const { save } = mount(['Board', 'finance']);

        fireEvent.click(screen.getByRole('button', { name: 'Remove tag Board' }));

        expect(save).toHaveBeenCalledExactlyOnceWith(['finance']);
    });

    it('PEOPLE-B10: at five tags the input gives its place to the count', () => {
        const five = Array.from({ length: 5 }, (_, index) => `tag ${index}`);

        renderWithMessages(<TagField tags={five} suggestions={[]} save={vi.fn()} />);

        expect(screen.queryByRole('combobox')).toBeNull();
        expect(screen.getByRole('status').textContent).toBe('5 of 5 tags');
    });

    it('NOTES-I03: a record with its own limit takes tags up to it', () => {
        const five = Array.from({ length: 5 }, (_, index) => `tag ${index}`);

        renderWithMessages(<TagField tags={five} suggestions={[]} limit={10} save={vi.fn()} />);

        expect(screen.getByRole('combobox')).toBeTruthy();
    });

    it('PEOPLE-B10: the fifth tag moves the keyboard to its remove button', () => {
        const { input } = mount(['a', 'b', 'c', 'd']);

        input.focus();
        fireEvent.change(input, { target: { value: 'zed' } });
        fireEvent.keyDown(input, { key: 'Enter' });

        expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Remove tag zed' }));
    });
});
