import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { AccentSetting, GlowSetting } from './setting-controls';

vi.mock('@inertiajs/react', () => ({ router: { visit: vi.fn() } }));

afterEach(() => {
    cleanup();
    document.documentElement.removeAttribute('style');
    delete document.documentElement.dataset.accent;
});

test('ADMIN-B80: the glow follows the slider at once and is saved when it is let go', () => {
    const save = vi.fn();
    renderWithMessages(<GlowSetting setting={{ key: 'workspace.glow', value: 100, default: 100 }} save={save} />);
    const slider = screen.getByRole('slider', { name: 'Glow strength' });

    fireEvent.change(slider, { target: { value: '40' } });
    expect(document.documentElement.style.getPropertyValue('--glow')).toBe('0.4');
    expect(slider.getAttribute('aria-valuetext')).toBe('40%');
    expect(save).not.toHaveBeenCalled();

    fireEvent.pointerUp(slider);
    expect(save).toHaveBeenCalledExactlyOnceWith({ key: 'workspace.glow', value: 40 });
});

test('ADMIN-B80: the page takes a highlight colour as it is chosen, and it is saved', () => {
    const save = vi.fn();
    renderWithMessages(
        <AccentSetting setting={{ key: 'workspace.accent', value: 'blue', default: 'blue' }} save={save} />,
    );
    expect(screen.getByRole<HTMLInputElement>('radio', { name: 'Blue' }).checked).toBe(true);

    fireEvent.click(screen.getByRole('radio', { name: 'Teal' }));
    expect(screen.getByRole<HTMLInputElement>('radio', { name: 'Teal' }).checked).toBe(true);
    expect(document.documentElement.dataset.accent).toBe('teal');
    expect(save).toHaveBeenCalledExactlyOnceWith({ key: 'workspace.accent', value: 'teal' });
});
