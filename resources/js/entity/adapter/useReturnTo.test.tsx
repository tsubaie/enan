import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vite-plus/test';

import { useReturnLabel, useReturnTo } from './useReturnTo';

vi.mock('@inertiajs/react', () => import('@/testing/inertia'));

afterEach(() => {
    cleanup();
    sessionStorage.clear();
    window.history.replaceState(null, '', '/');
});

function Origin() {
    const returnTo = useReturnTo('Audit Committee');

    return <a href={returnTo('/notes?panel=n1')}>Minutes</a>;
}

function Label({ href }: { href: string }) {
    return <output>{useReturnLabel(href) ?? 'none'}</output>;
}

it('EP-B57: the name of the record a link leaves stays in this tab, not in the address', () => {
    window.history.replaceState(null, '', '/committees?panel=c1&return_to=%2Fpeople%3Fpanel%3Dp1');
    render(<Origin />);

    expect(screen.getByRole('link', { name: 'Minutes' }).getAttribute('href')).toBe(
        '/notes?panel=n1&return_to=%2Fcommittees%3Fpanel%3Dc1',
    );

    render(<Label href="/committees?panel=c1" />);
    expect(screen.getByText('Audit Committee')).toBeTruthy();
});

it('EP-B57: a record this tab has not seen has no name to offer', () => {
    render(<Label href="/committees?panel=c9" />);

    expect(screen.getByText('none')).toBeTruthy();
});
