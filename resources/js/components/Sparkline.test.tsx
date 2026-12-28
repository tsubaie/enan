import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, it } from 'vite-plus/test';

import { Sparkline } from './Sparkline';

afterEach(cleanup);

it('HOME-B20: the line ends in a dot on today, a steady count is a level line, and one always zero draws nothing', () => {
    const { container, rerender } = render(<Sparkline values={[2, 2, 2]} />);
    const dot = container.querySelector('circle');

    expect(dot?.getAttribute('cx')).toBe('116');
    expect(dot?.getAttribute('cy')).toBe('20');
    expect(container.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true');

    expect(container.querySelectorAll('path[fill^="url"]')).toHaveLength(0);

    rerender(<Sparkline values={[0, 0, 0]} />);
    expect(container.querySelector('svg')).toBeNull();
});
