import { cleanup, fireEvent, screen } from '@testing-library/react';
import type { ComponentProps } from 'react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import { VoiceCallScreen } from './VoiceCallScreen';

afterEach(cleanup);

function show(props: Partial<ComponentProps<typeof VoiceCallScreen>> = {}) {
    const on = {
        onInterrupt: vi.fn(),
        onCaptions: vi.fn(),
        onMute: vi.fn(),
        onType: vi.fn(),
        onEnd: vi.fn(),
        onRetry: vi.fn(),
    };
    renderWithMessages(
        <VoiceCallScreen
            dir="ltr"
            state="listening"
            seconds={9}
            muted={false}
            captions={true}
            lines={[
                { who: 'user', text: 'ما المهام المتأخرة؟' },
                { who: 'assistant', text: 'Three tasks are late.' },
            ]}
            {...on}
            {...props}
        />,
    );
    return on;
}
const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));

test('ASST-C03: the call says in words what it is doing, and is interrupted by a tap only while it speaks', () => {
    show();
    expect(screen.getByRole('status').textContent).toBe('Listening…');
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Speak or tap to interrupt' }).disabled).toBe(true);
    cleanup();

    const on = show({ state: 'speaking' });
    expect(screen.getByRole('status').textContent).toBe('Speaking…');
    press('Speak or tap to interrupt');
    expect(on.onInterrupt).toHaveBeenCalled();
    cleanup();

    show({ muted: true });
    expect(screen.getByRole('status').textContent).toBe('Your microphone is muted');
    cleanup();

    show({ muted: true, state: 'speaking' });
    expect(screen.getByRole<HTMLButtonElement>('button', { name: 'Tap to interrupt' }).disabled).toBe(false);
});

test('ASST-C03: captions follow the language spoken, and can be put away', () => {
    const on = show();
    expect(screen.getByText('ما المهام المتأخرة؟').getAttribute('dir')).toBe('rtl');
    expect(screen.getByText('Three tasks are late.').getAttribute('dir')).toBe('ltr');
    press('Captions');
    expect(on.onCaptions).toHaveBeenCalledWith(false);
    cleanup();

    show({ assistantName: 'Noura' });
    expect(screen.getByText('Noura:')).toBeTruthy();
    cleanup();

    show({ captions: false });
    expect(screen.queryByText('Three tasks are late.')).toBeNull();
});

test('ASST-C02: the three controls mute, go back to typing and end the call', () => {
    const on = show();
    press('Mute');
    expect(on.onMute).toHaveBeenCalledWith(true);
    press('Type');
    expect(on.onType).toHaveBeenCalled();
    press('End');
    expect(on.onEnd).toHaveBeenCalled();
});

test('ASST-C04: a call that cannot go on says why and offers the chat, and another try where one may help', () => {
    const on = show({ problem: 'microphone' });
    expect(screen.getByRole('alert').textContent).toContain('Microphone access is unavailable');
    press('Continue in text');
    expect(on.onType).toHaveBeenCalled();
    press('Try again');
    expect(on.onRetry).toHaveBeenCalled();
    cleanup();

    show({ problem: 'unreachable' });
    expect(screen.getByRole('alert').textContent).toContain('The call could not start');
    expect(screen.getByRole('alert').textContent).not.toContain('saved');
    expect(screen.getByRole('button', { name: 'Try again' })).toBeTruthy();
    cleanup();

    show({ problem: 'limit' });
    expect(screen.getByRole('alert').textContent).toContain('The monthly limit for calls has been reached');
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
});
