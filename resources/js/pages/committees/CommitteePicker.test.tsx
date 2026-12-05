import { cleanup, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { CommitteeSelect } from './CommitteePicker';

afterEach(cleanup);

it('COMM-B03: "No committee" shortens with an ellipsis in a narrow property column', () => {
    renderWithMessages(<CommitteeSelect value="" committees={[]} onChange={() => {}} />);

    expect(screen.getByText('No committee').className).toContain('truncate');
});
