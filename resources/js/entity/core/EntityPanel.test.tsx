import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { ToastHost } from '@/components/Toast';
import { renderWithMessages } from '@/testing/render';

import { EntityPanel } from './EntityPanel';

afterEach(cleanup);

const choose = async (item: string) => {
    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    });
    await act(async () => {
        fireEvent.click(screen.getByRole('menuitem', { name: item }));
    });
};

it('EP-B50: the bar has one menu, which copies the link and moves the record to the trash', async () => {
    const remove = vi.fn<() => void>();
    const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();

    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });

    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <EntityPanel name="Renew the lease" close={() => {}} remove={remove}>
                <h2>Renew the lease</h2>
            </EntityPanel>
        </ToastHost>,
    );

    await choose('Copy link');
    expect(writeText).toHaveBeenCalledExactlyOnceWith(window.location.href);
    expect(screen.getAllByText('Link copied').length).toBeGreaterThan(0);

    await choose('Move to trash');
    expect(remove).toHaveBeenCalledOnce();
});

it('EP-B37: a record in the trash is not offered the trash again', async () => {
    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <EntityPanel name="Renew the lease" close={() => {}}>
                <h2>Renew the lease</h2>
            </EntityPanel>
        </ToastHost>,
    );

    await act(async () => {
        fireEvent.click(screen.getByRole('button', { name: 'More actions' }));
    });

    expect(screen.queryByRole('menuitem', { name: 'Move to trash' })).toBeNull();
});

it('EP-B57: a record opened from another offers the way back, and its copied link leaves it out', async () => {
    const go = vi.fn<() => void>();
    const writeText = vi.fn<(text: string) => Promise<void>>().mockResolvedValue();

    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    window.history.replaceState(null, '', '/notes?panel=n1&return_to=%2Fcommittees%3Fpanel%3Dc1&return_label=Audit');

    renderWithMessages(
        <ToastHost label="Notifications" closeLabel="Close">
            <EntityPanel name="Minutes" close={() => {}} back={{ label: 'Audit Committee', go }}>
                <h2>Minutes</h2>
            </EntityPanel>
        </ToastHost>,
    );

    fireEvent.click(screen.getByRole('button', { name: 'Back to Audit Committee' }));
    expect(go).toHaveBeenCalledOnce();

    await choose('Copy link');
    expect(writeText).toHaveBeenCalledExactlyOnceWith(`${window.location.origin}/notes?panel=n1`);

    window.history.replaceState(null, '', '/');
});
