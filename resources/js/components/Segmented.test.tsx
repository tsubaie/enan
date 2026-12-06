import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { Segmented } from './Segmented';

afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
});

test('EP-B28: the capsule sits under the chosen segment and moves to the next one chosen', () => {
    // jsdom lays nothing out: each segment is 40 wide, placed by its position in the group.
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockReturnValue(40);
    vi.spyOn(HTMLElement.prototype, 'offsetLeft', 'get').mockImplementation(function (this: HTMLElement) {
        return [...(this.parentElement?.querySelectorAll('label') ?? [])].indexOf(this as HTMLLabelElement) * 40;
    });

    const options = [
        { value: 'a', label: 'A' },
        { value: 'b', label: 'B' },
        { value: 'c', label: 'C' },
    ];
    const view = render(<Segmented label="Pick" value="a" options={options} onChange={() => {}} />);
    const capsule = view.container.querySelector<HTMLElement>('.glide');

    expect(capsule?.style.width).toBe('40px');
    expect(capsule?.style.transform).toBe('translateX(0px)');

    view.rerender(<Segmented label="Pick" value="c" options={options} onChange={() => {}} />);

    expect(capsule?.style.transform).toBe('translateX(80px)');
});
