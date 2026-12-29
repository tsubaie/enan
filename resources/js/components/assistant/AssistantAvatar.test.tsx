import { cleanup, render } from '@testing-library/react';
import { afterEach, expect, test } from 'vite-plus/test';

import { ASSISTANT_FACES, AssistantAvatar } from './AssistantAvatar';

afterEach(cleanup);

test('ASST-B03: every face moves while it thinks, the bubble by its dots, and an old answer keeps still', () => {
    for (const face of ASSISTANT_FACES) {
        const { container } = render(<AssistantAvatar variant={face} searching={true} />);
        expect(container.querySelector('.face-searching')).toBeTruthy();
        expect(container.querySelectorAll('.face-dot')).toHaveLength(face === 'bubble' ? 3 : 0);
        expect(container.querySelectorAll('.face-look .face-eye')).toHaveLength(face === 'bubble' ? 0 : 2);
    }

    const still = render(<AssistantAvatar variant="visor" />).container;
    expect(still.querySelector('.face-eye, .face-look, .face-searching')).toBeNull();
});
