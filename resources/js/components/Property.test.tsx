import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { Property } from './Property';

afterEach(cleanup);

it('EP-B25: a press on the label is a press on the control, and a press on the control is one press', () => {
    const press = vi.fn<() => void>();

    render(
        <Property label="Status">
            <button type="button" onClick={press}>
                Inbox
            </button>
        </Property>,
    );

    fireEvent.click(screen.getByText('Status'));
    expect(press).toHaveBeenCalledOnce();
    expect(document.activeElement).toBe(screen.getByRole('button'));

    fireEvent.click(screen.getByRole('button'));
    expect(press).toHaveBeenCalledTimes(2);
});
