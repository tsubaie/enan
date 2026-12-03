import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vite-plus/test';

import { Field } from '@/components/Field';

afterEach(cleanup);

describe('EP-B19 a field owns the identifiers for its control', () => {
    it('points the label at the control and stays quiet without an error', () => {
        render(<Field label="Email">{(control) => <input {...control} />}</Field>);

        const input = screen.getByLabelText('Email');

        expect(input.getAttribute('aria-invalid')).toBeNull();
        expect(input.getAttribute('aria-errormessage')).toBeNull();
        expect(screen.queryByRole('alert')).toBeNull();
    });

    it('links the error to the control and marks it invalid', () => {
        render(
            <Field label="Email" error="Enter a valid email">
                {(control) => <input {...control} />}
            </Field>,
        );

        const input = screen.getByLabelText('Email');
        const error = screen.getByRole('alert');

        expect(error.textContent).toBe('Enter a valid email');
        expect(input.getAttribute('aria-invalid')).toBe('true');
        expect(input.getAttribute('aria-errormessage')).toBe(error.id);
    });
});
