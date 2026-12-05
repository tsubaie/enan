import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { createPortal } from 'react-dom';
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

it("a choice made in a control's popup is not a press on the property, so the popup is not opened again", () => {
    const press = vi.fn<() => void>();

    render(
        <Property label="Type">
            <button type="button" onClick={press}>
                None
            </button>
            {createPortal(<div role="option">Board meeting</div>, document.body)}
        </Property>,
    );

    fireEvent.click(screen.getByRole('option'));
    expect(press).not.toHaveBeenCalled();
});
