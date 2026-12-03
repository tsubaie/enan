import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { Input } from './Input';
import { Textarea } from './Textarea';

afterEach(cleanup);

describe('text fields', () => {
    it('EP-B45: an empty field follows the page, and a filled one follows its text', () => {
        render(<Input aria-label="Title" />);

        const field = screen.getByRole<HTMLInputElement>('textbox', { name: 'Title' });

        expect(field.hasAttribute('dir')).toBe(false);

        fireEvent.input(field, { target: { value: 'مهمة' } });
        expect(field.dir).toBe('auto');

        fireEvent.input(field, { target: { value: '' } });
        expect(field.hasAttribute('dir')).toBe(false);
    });

    it('EP-B45: a field that arrives with text takes its direction at once', () => {
        render(<Textarea aria-label="Description" defaultValue="Slides" />);

        expect(screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Description' }).dir).toBe('auto');
    });

    it('a pinned direction is kept', () => {
        render(<Input aria-label="Email" dir="ltr" />);

        const field = screen.getByRole<HTMLInputElement>('textbox', { name: 'Email' });

        fireEvent.input(field, { target: { value: 'مهمة' } });
        expect(field.dir).toBe('ltr');
    });
});
