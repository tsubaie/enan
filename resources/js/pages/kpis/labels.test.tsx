import { cleanup, screen } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { useKpiLabels } from './labels';

afterEach(cleanup);

function Differences() {
    const labels = useKpiLabels();

    return (
        <p data-testid="figures">
            {[
                labels.difference(-1.5, 'percent'),
                labels.difference(180, 'count'),
                labels.difference(-250, 'sar'),
                labels.difference(0, 'count'),
            ].join(' | ')}
        </p>
    );
}

it('KPIS-B05: a difference carries its sign and unit, and is points between two percentages', () => {
    renderWithMessages(<Differences />);

    expect(screen.getByTestId('figures').textContent).toBe('-1.5 pp | +180 | -250 SAR | 0');
});
