import { act, cleanup, fireEvent, screen } from '@testing-library/react';
import { afterEach, expect, test, vi } from 'vite-plus/test';

import { renderWithMessages } from '@/testing/render';

import Assistant from './Assistant';
import type { Setting } from './types';

const writeSpy = vi.hoisted(() => vi.fn());

vi.mock('@inertiajs/react', () => ({
    Head: () => null,
    Link: ({ children, href, className }: { children?: React.ReactNode; href: string; className?: string }) => (
        <a href={href} className={className}>
            {children}
        </a>
    ),
}));

vi.mock('./write', () => ({
    useWrite: () => ({
        send: writeSpy,
        pending: false,
        errors: {},
    }),
}));

const voice = vi.hoisted(() => ({
    play: vi.fn<
        (voice: string, told: { playing: () => void; ended: (unheard: 'key' | 'failed' | null) => void }) => () => void
    >(),
    stop: vi.fn(),
}));
vi.mock('@/components/assistant/call/voice-preview', () => ({ playVoice: voice.play }));

// Tested on its own.
vi.mock('./AboutMe', () => ({ AboutMe: () => null }));

afterEach(() => {
    cleanup();
    writeSpy.mockReset();
});

const openTab = (name: string) => fireEvent.click(screen.getByRole('tab', { name }));

const baseSettings = (overrides: Record<string, unknown> = {}): Setting[] => [
    { key: 'ai.enabled', value: true, default: false },
    { key: 'ai.assistant_chat_enabled', value: true, default: false },
    { key: 'ai.assistant_chat_monthly_budget_micros', value: null, default: null },
    { key: 'ai.assistant_call_enabled', value: overrides['ai.assistant_call_enabled'] ?? false, default: false },
    { key: 'ai.assistant_call_monthly_budget_micros', value: null, default: null },
    { key: 'ai.assistant_call_model', value: 'gpt-realtime-2.1', default: 'gpt-realtime-2.1' },
    { key: 'ai.assistant_call_voice', value: 'cedar', default: 'marin' },
    { key: 'ai.local_only', value: overrides['ai.local_only'] ?? false, default: false },
    {
        key: 'ai.assistant_avatar',
        value: overrides['ai.assistant_avatar'] ?? 'classic',
        default: 'classic',
    },
    {
        key: 'ai.assistant_name',
        value: overrides['ai.assistant_name'] ?? null,
        default: null,
    },
    {
        key: 'ai.assistant_personality',
        value: overrides['ai.assistant_personality'] ?? null,
        default: null,
    },
];

const usage = {
    assistant_chat: {
        spent_micros: 20_000_000,
        reserved_micros: 0,
        run_count: 14,
        limit_micros: 20_000_000,
        limit_reached: true,
    },
    assistant_call: { spent_micros: 0, reserved_micros: 0, run_count: 0, limit_micros: null, limit_reached: false },
};

test('ASST-B03: admin Assistant page toggles chat, sets its monthly cap, resets default personality, and saves a face', () => {
    renderWithMessages(<Assistant settings={baseSettings()} ai={{ usage }} />);

    openTab('Name & style');
    expect(screen.getByRole('tab', { selected: true }).textContent).toBe('Name & style');
    expect(screen.getByRole('radio', { name: 'Default' }).getAttribute('aria-checked')).toBe('true');

    // The others wait behind their tabs.
    expect(screen.queryByRole('checkbox', { name: 'Text chat' })).toBeNull();
    fireEvent.click(screen.getByRole('radio', { name: 'Robot' }));
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_avatar', value: 'visor' },
    });

    fireEvent.click(screen.getByRole('radio', { name: 'Bubble' }));
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_avatar', value: 'bubble' },
    });

    openTab('Chat & calls');
    fireEvent.click(screen.getByRole('checkbox', { name: 'Text chat' }));
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_chat_enabled', value: false },
    });

    expect(screen.getByText('$20.00 of $20.00 this month')).toBeTruthy();
    expect(screen.getByText(/Monthly limit reached for this feature/i)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Edit limit' }));
    fireEvent.change(screen.getByLabelText(/Text Chat monthly limit/i), { target: { value: '25' } });
    fireEvent.click(screen.getByRole('button', { name: /Save/i }));
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_chat_monthly_budget_micros', value: 25_000_000 },
    });

    openTab('Name & style');
    fireEvent.change(screen.getByLabelText(/Assistant name/i), { target: { value: 'Noura' } });
    // What is typed is kept while another tab is looked at.
    openTab('About me');
    openTab('Name & style');
    fireEvent.click(screen.getAllByRole('button', { name: /Save/i })[0]);
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_name', value: 'Noura' },
    });

    const personalityBox = screen.getByLabelText(/How it speaks/) as HTMLTextAreaElement;
    expect(personalityBox.value).toContain('Calm, concise, and executive');

    fireEvent.change(personalityBox, {
        target: { value: 'Lead with risks first and stay concise.' },
    });
    fireEvent.click(screen.getAllByRole('button', { name: /Save/i })[1]);
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_personality', value: 'Lead with risks first and stay concise.' },
    });

    fireEvent.click(screen.getByRole('button', { name: /Reset to default/i }));
    expect(personalityBox.value).toContain('Calm, concise, and executive');
});

test('ASST-B03: Reset to default persists null when a custom personality was saved', () => {
    renderWithMessages(
        <Assistant settings={baseSettings({ 'ai.assistant_personality': 'Custom executive tone.' })} ai={{ usage }} />,
    );

    openTab('Name & style');
    const personalityBox = screen.getByLabelText(/How it speaks/) as HTMLTextAreaElement;
    expect(personalityBox.value).toBe('Custom executive tone.');

    fireEvent.click(screen.getByRole('button', { name: /Reset to default/i }));
    expect(personalityBox.value).toContain('Calm, concise, and executive');
    expect(writeSpy).toHaveBeenCalledWith({
        url: '/admin/settings',
        method: 'patch',
        data: { key: 'ai.assistant_personality', value: null },
    });
});

test('ASST-B03: beside the monthly limit stands what one reply sets aside, rounded up to the cent', () => {
    renderWithMessages(<Assistant settings={baseSettings()} ai={{ usage }} reply_cost_micros={1_167_361} />);

    fireEvent.click(screen.getAllByRole('button', { name: /Edit limit/ })[0]);
    expect(screen.getByText(/can set aside up to \$1\.17 /)).toBeTruthy();
});

test('ASST-B03: a face saved before the present ones reads as the default', () => {
    renderWithMessages(<Assistant settings={baseSettings({ 'ai.assistant_avatar': 'female' })} ai={{ usage }} />);
    openTab('Name & style');
    expect(screen.getByRole('radio', { name: 'Default' }).getAttribute('aria-checked')).toBe('true');
});

test('ASST-C01: calls have a switch and a monthly limit of their own, and say when local AI blocks them', () => {
    renderWithMessages(<Assistant settings={baseSettings()} ai={{ usage }} />);
    // Without a voice service there is nothing to call through, and the page says so and where to go.
    expect(screen.getByText(/need a connection to OpenAI or Google Gemini/)).toBeTruthy();
    expect(screen.getByRole('link', { name: 'Set up AI connections' }).getAttribute('href')).toBe('/admin/ai');
    expect(screen.queryByRole('radiogroup', { name: 'Voice' })).toBeNull();
    cleanup();

    renderWithMessages(
        <Assistant
            calls_ready={true}
            settings={baseSettings({ 'ai.assistant_call_enabled': true, 'ai.local_only': true })}
            ai={{ usage }}
        />,
    );
    expect(screen.getByText(/Calls are blocked while AI is kept local/)).toBeTruthy();
    expect(screen.getByText('Voice calls: needs attention')).toBeTruthy();

    fireEvent.click(screen.getByRole('checkbox', { name: 'Voice calls' }));
    expect(writeSpy).toHaveBeenLastCalledWith(
        expect.objectContaining({ data: { key: 'ai.assistant_call_enabled', value: false } }),
    );

    fireEvent.click(screen.getAllByRole('button', { name: 'Edit limit' })[1]);
    const limit = screen.getByLabelText('Voice calls monthly limit (USD)');
    fireEvent.change(limit, { target: { value: '15' } });
    fireEvent.click(screen.getAllByRole('button', { name: 'Save changes' })[0]);
    expect(writeSpy).toHaveBeenLastCalledWith(
        expect.objectContaining({ data: { key: 'ai.assistant_call_monthly_budget_micros', value: 15_000_000 } }),
    );
});

const VOICES = ['Marin', 'Cedar', 'Coral', 'Ash'].map((name) => ({ id: name.toLowerCase(), name, note: '' }));

function Calls({
    model = 'gpt-realtime-2.1',
    connected = ['openai', 'gemini'],
    voices = VOICES,
    on = true,
}: {
    model?: string;
    connected?: string[];
    on?: boolean;
    voices?: { id: string; name: string; note: string }[];
}) {
    const settings = baseSettings({ 'ai.assistant_call_enabled': on }).map((each) =>
        each.key === 'ai.assistant_call_model' ? { ...each, value: model } : each,
    );
    const ready = connected.includes(model.startsWith('gpt') ? 'openai' : 'gemini');
    return (
        <Assistant
            calls_ready={ready}
            call_providers={connected}
            call_voices={voices}
            settings={settings}
            ai={{ usage }}
        />
    );
}

test('ASST-C01: a model can be chosen when its service is connected', async () => {
    renderWithMessages(<Calls connected={['openai']} />);
    fireEvent.click(screen.getByRole('combobox', { name: 'Model' }));
    const gemini = await screen.findByRole('option', { name: /Gemini Live 1/ });
    expect(screen.getByText('Google Gemini — not connected')).toBeTruthy();
    expect(gemini.getAttribute('aria-disabled')).toBe('true');
    expect(gemini.textContent).toContain('Highly recommended for Arabic');
    expect(screen.getAllByRole('option')).toHaveLength(3);
    cleanup();

    // The chosen one was disconnected: another can be chosen, and no voice of it is offered.
    renderWithMessages(<Calls model="gemini-live-1" connected={['openai']} on={false} />);
    expect(screen.getByText(/service is not connected/)).toBeTruthy();
    expect(screen.getByRole('combobox', { name: 'Model' })).toBeTruthy();
    expect(screen.queryByRole('radiogroup', { name: 'Voice' })).toBeNull();
    cleanup();

    // Off by choice: there is nothing to set.
    renderWithMessages(<Calls on={false} />);
    expect(screen.queryByRole('combobox', { name: 'Model' })).toBeNull();
});

test('ASST-C11: two voices of Gemini are recommended, the rest are a press away, and a refused key is explained', () => {
    const many = ['Kore', 'Iapetus', ...Array.from({ length: 13 }, (_, at) => `Voice${at}`)].map((name) => ({
        id: name,
        name,
        note: 'Clear',
    }));
    voice.play.mockReturnValue(voice.stop);
    renderWithMessages(<Calls model="gemini-live-1" voices={many} />);
    expect(screen.getAllByRole('radio', { name: /Recommended/ }).map((each) => each.textContent)).toEqual([
        'KoreRecommended · Clear',
        'IapetusRecommended · Clear',
    ]);
    // The one saved is another service's, so the first is used, and is shown as chosen.
    expect(screen.getByRole('radio', { name: /Kore/ }).getAttribute('aria-checked')).toBe('true');
    expect(screen.getAllByRole('radio')).toHaveLength(2);
    fireEvent.click(screen.getByRole('button', { name: 'Show all 15 voices' }));
    fireEvent.click(screen.getByRole('button', { name: 'Hear Voice12' }));
    act(() => voice.play.mock.lastCall![1].ended('key'));
    expect(screen.getByRole('alert').textContent).toContain('refused the key');
});

test('ASST-C11: a voice is heard before it is chosen, one at a time', () => {
    voice.play.mockReturnValue(voice.stop);
    renderWithMessages(<Calls voices={VOICES} />);
    expect(screen.getByRole('radio', { name: /Cedar/ }).getAttribute('aria-checked')).toBe('true');

    fireEvent.click(screen.getByRole('button', { name: 'Show all 4 voices' }));
    fireEvent.click(screen.getByRole('button', { name: 'Hear Coral' }));
    expect(voice.play).toHaveBeenLastCalledWith('coral', expect.anything());
    // Hearing it chooses nothing.
    expect(writeSpy).not.toHaveBeenCalled();
    act(() => voice.play.mock.lastCall![1].playing());
    fireEvent.click(screen.getByRole('button', { name: 'Hear Ash' }));
    expect(voice.stop).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole('button', { name: 'Stop Ash' }));
    expect(voice.stop).toHaveBeenCalledTimes(2);

    fireEvent.click(screen.getByRole('button', { name: 'Hear Ash' }));
    act(() => voice.play.mock.lastCall![1].ended('failed'));
    expect(screen.getByRole('alert').textContent).toContain('could not be played');

    fireEvent.click(screen.getByRole('radio', { name: 'Ash' }));
    expect(writeSpy).toHaveBeenLastCalledWith(
        expect.objectContaining({ data: { key: 'ai.assistant_call_voice', value: 'ash' } }),
    );
});
