import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

import { EntityPanel } from './EntityPanel';

afterEach(cleanup);

it('EP-B50: the bar copies the link of the open record and says so', async () => {
    const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();

    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });

    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <EntityPanel name="Renew the lease" close={() => {}}>
                <h2>Renew the lease</h2>
            </EntityPanel>
        </ToastHost>,
    );

    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'Copy link' }));
    });

    expect(writeText).toHaveBeenCalledExactlyOnceWith(window.location.href);
    expect(screen.getAllByText('Link copied').length).toBeGreaterThan(0);
});
