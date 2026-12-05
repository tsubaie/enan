import { cleanup, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { CommitteeSelect } from './CommitteePicker';

afterEach(cleanup);

it('COMM-B03: the chosen label shortens with an ellipsis in a narrow property column', () => {
    renderWithMessages(<CommitteeSelect value="" committees={[]} onChange={() => {}} />);

    expect(screen.getByText('No committee').closest('[data-slot=select-value]')?.className).toBe('min-w-0 truncate');
});
