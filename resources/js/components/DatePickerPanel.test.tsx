import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import DatePickerPanel from './DatePickerPanel';

afterEach(cleanup);

it('EP-B42: opening focuses the selected day and arrow keys cross months without committing', () => {
    const pick = vi.fn();
    renderWithMessages(<DatePickerPanel today="2026-12-14" value="2026-12-31" pick={pick} />);
    const selected = screen.getByRole('button', { name: 'Dec 31, 2026' });
    expect(document.activeElement).toBe(selected);
    fireEvent.keyDown(selected, { key: 'ArrowRight' });
    const next = screen.getByRole('button', { name: 'Jan 1, 2027' });
    expect(document.activeElement).toBe(next);
    expect(pick).not.toHaveBeenCalled();
    fireEvent.click(next);
    expect(pick).toHaveBeenCalledExactlyOnceWith('2027-01-01');
});

it('EP-B42: an empty RTL picker focuses today and moves right to the previous day', () => {
    renderWithMessages(
        <div dir="rtl">
            <DatePickerPanel today="2026-12-14" value={null} pick={() => {}} />
        </div>,
    );
    const today = screen.getByRole('button', { name: 'Dec 14, 2026' });
    expect(document.activeElement).toBe(today);
    fireEvent.keyDown(today, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Dec 13, 2026' }));
});
