import { cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, test, vi } from 'vite-plus/test';

import { posted, server } from '@/testing/inertia';
import { renderWithMessages } from '@/testing/render';

import { AboutMe } from './AboutMe';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

beforeEach(() => {
    posted.mockReset();
    server.errors = {};
});
afterEach(cleanup);

test('ASST-B13: About me says it goes with every message, counts, and saves only a change', () => {
    renderWithMessages(<AboutMe saved="I run operations." name="John Smith" />);

    const save = screen.getByRole<HTMLButtonElement>('button', { name: 'Save changes' });
    expect(screen.getByText(/with every message/)).toBeTruthy();
    expect(screen.getByText('17 / 300')).toBeTruthy();
    expect(save.disabled).toBe(true);

    fireEvent.change(screen.getByLabelText('About me'), { target: { value: 'I run finance.' } });
    fireEvent.click(save);
    expect(posted).toHaveBeenCalledExactlyOnceWith('/account/preferences', {
        key: 'user.about_me',
        value: 'I run finance.',
    });
});

test('ASST-B13: an empty About me starts with who the person is', () => {
    renderWithMessages(<AboutMe saved="" name="John Smith" />);

    expect(screen.getByLabelText<HTMLTextAreaElement>('About me').value).toBe('I am John Smith.');
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Save changes' }).disabled).toBe(false);
});
