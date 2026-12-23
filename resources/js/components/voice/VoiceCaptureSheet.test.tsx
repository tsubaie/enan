import { act, cleanup, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vite-plus/test';

import { resetVoiceDraftMemoryStore, saveVoiceDraft, type VoiceDraft } from '@/lib/voice-drafts';
import { renderWithMessages } from '@/testing/render';

import { VoiceCaptureSheet } from './VoiceCaptureSheet';

function makeDraft(overrides: Partial<VoiceDraft> = {}): VoiceDraft {
    const now = Date.now();
    return {
        id: 'recovered-1',
        userKey: 'user-1',
        blob: new Blob(['RIFF....WAVEdata'], { type: 'audio/wav' }),
        mimeType: 'audio/wav',
        filename: 'briefing.wav',
        durationSeconds: 42,
        capturedAt: new Date(now).toISOString(),
        capturedAtUncertain: false,
        mode: 'meeting',
        diarize: true,
        createdAt: now,
        updatedAt: now,
        ...overrides,
    };
}

const limitsPayload = {
    max_bytes: 25 * 1024 * 1024,
    client_stop_bytes: 24 * 1024 * 1024,
    max_duration_seconds: 900,
    client_stop_duration_seconds: 899,
    chunk_seconds: 5,
    accepted_mimes: ['audio/webm', 'audio/wav'],
    speech_configured: true,
    destination_label: 'api.openai.com',
    destination_local: false,
};

beforeEach(() => {
    resetVoiceDraftMemoryStore();
    vi.stubGlobal(
        'fetch',
        vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
            const url = typeof input === 'string' ? input : input instanceof URL ? input.toString() : input.url;
            if (url === '/api/v1/voice-uploads/limits') {
                return new Response(JSON.stringify(limitsPayload), { status: 200 });
            }
            if (url === '/api/v1/voice-uploads' && init?.method === 'POST') {
                return new Response(
                    JSON.stringify({
                        upload_id: 'up-1',
                        status: 'open',
                        received_sequences: [],
                        total_bytes: 0,
                        capture_id: null,
                        expires_at: new Date(Date.now() + 3600_000).toISOString(),
                    }),
                    { status: 200 },
                );
            }
            if (url.startsWith('/api/v1/voice-uploads/up-1/chunks/')) {
                return new Response(
                    JSON.stringify({
                        upload_id: 'up-1',
                        status: 'open',
                        received_sequences: [0],
                        total_bytes: 16,
                        capture_id: null,
                        expires_at: new Date(Date.now() + 3600_000).toISOString(),
                    }),
                    { status: 200 },
                );
            }
            if (url === '/api/v1/voice-uploads/up-1/commit') {
                return new Response(
                    JSON.stringify({
                        id: 'cap-1',
                        mode: 'meeting',
                        status: 'ready',
                        duration_seconds: 42,
                        captured_at: new Date().toISOString(),
                        captured_at_uncertain: false,
                        has_audio: true,
                        transcript: 'Confirmed action plan for Q4.',
                        segments: [
                            {
                                speaker: 'speaker_0',
                                start_seconds: 5.2,
                                end_seconds: 8.4,
                                text: 'Confirmed action plan for Q4.',
                            },
                        ],
                        error_code: null,
                        transcribed_at: new Date().toISOString(),
                        audio_expires_at: null,
                        transcript_expires_at: null,
                    }),
                    { status: 200 },
                );
            }
            return new Response('{}', { status: 404 });
        }),
    );
});

afterEach(() => {
    cleanup();
    resetVoiceDraftMemoryStore();
    vi.unstubAllGlobals();
});

describe('VoiceCaptureSheet (VOICE-B01)', () => {
    it('never starts recording automatically on open and requires an explicit user gesture', async () => {
        const getUserMedia = vi.fn();
        Object.defineProperty(navigator, 'mediaDevices', {
            configurable: true,
            value: { getUserMedia },
        });

        renderWithMessages(<VoiceCaptureSheet open={true} onOpenChange={() => {}} userKey="user-1" />);

        expect(await screen.findByRole('button', { name: /start recording/i })).toBeTruthy();
        expect(getUserMedia).not.toHaveBeenCalled();
    });

    it('shows recovered account-scoped draft without auto-uploading and completes verified upload on click', async () => {
        await saveVoiceDraft(makeDraft({ id: 'rec-1', userKey: 'user-1' }));
        await saveVoiceDraft(makeDraft({ id: 'rec-other', userKey: 'user-2', filename: 'other-user.wav' }));

        renderWithMessages(<VoiceCaptureSheet open={true} onOpenChange={() => {}} userKey="user-1" />);

        expect(await screen.findByText('briefing.wav')).toBeTruthy();
        expect(screen.queryByText('other-user.wav')).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: /upload & transcribe/i }));

        await waitFor(() => {
            expect(screen.getByText('Confirmed action plan for Q4.')).toBeTruthy();
        });
        expect(screen.getByRole('button', { name: '00:05' })).toBeTruthy();
        expect(screen.queryByText(/NaN/)).toBeNull();

        // Recovered draft must preserve its saved mode (`meeting`) and `diarize: true` instead of idle defaults.
        const fetchMock = vi.mocked(fetch);
        const openCall = fetchMock.mock.calls.find(
            ([input, init]) => input === '/api/v1/voice-uploads' && init?.method === 'POST',
        );
        const openBody = typeof openCall?.[1]?.body === 'string' ? openCall[1].body : '{}';
        expect(JSON.parse(openBody)).toMatchObject({
            mode: 'meeting',
            diarize: true,
        });
    });

    it('shows the speaker-separation toggle only in Meeting mode and lets users uncheck it', async () => {
        renderWithMessages(<VoiceCaptureSheet open={true} onOpenChange={() => {}} userKey="user-1" />);

        expect(await screen.findByRole('button', { name: /start recording/i })).toBeTruthy();
        expect(screen.queryByText(/identify separate speakers/i)).toBeNull();

        fireEvent.click(screen.getByRole('radio', { name: /meeting/i }));
        const toggle = screen.getByRole('checkbox');
        expect(toggle.getAttribute('aria-checked')).toBe('true');

        fireEvent.click(toggle);
        expect(toggle.getAttribute('aria-checked')).toBe('false');

        fireEvent.click(screen.getByRole('radio', { name: /auto/i }));
        expect(screen.queryByText(/identify separate speakers/i)).toBeNull();
    });

    it('imports an audio file and asks to confirm its recording date before upload', async () => {
        renderWithMessages(<VoiceCaptureSheet open={true} onOpenChange={() => {}} userKey="user-1" />);

        const input = screen.getByLabelText(/import audio/i) as HTMLInputElement;
        const file = new File(['RIFF....WAVEdata'], 'memo.m4a', { type: 'audio/mp4', lastModified: Date.now() });
        fireEvent.change(input, { target: { files: [file] } });

        expect(await screen.findByText('memo.m4a')).toBeTruthy();
        expect(screen.getByText(/recording date/i)).toBeTruthy();
        expect(screen.getByRole('button', { name: /upload & transcribe/i })).toBeTruthy();
    });

    it('VOICE-B09: Continue in background closes the sheet and resets to a fresh recorder on reopen', async () => {
        const baseFetch = vi.mocked(fetch).getMockImplementation()!;
        vi.mocked(fetch).mockImplementation(async (input, init) => {
            const url = typeof input === 'string' ? input : input instanceof Request ? input.url : String(input);
            if (url === '/api/v1/voice-uploads/up-1/commit') {
                return new Response(
                    JSON.stringify({
                        id: 'cap-bg',
                        mode: 'auto',
                        status: 'transcribing',
                        duration_seconds: 12,
                        captured_at: new Date().toISOString(),
                        captured_at_uncertain: false,
                        has_audio: true,
                        transcript: null,
                        segments: [],
                        error_code: null,
                        transcribed_at: null,
                        audio_expires_at: null,
                        transcript_expires_at: null,
                    }),
                    { status: 200 },
                );
            }
            return baseFetch(input, init);
        });

        await saveVoiceDraft(makeDraft({ id: 'bg-1', userKey: 'user-1' }));
        const onOpenChange = vi.fn();

        let setSheetOpen: (next: boolean) => void = () => {};
        function Harness() {
            const [open, setOpen] = useState(true);
            setSheetOpen = setOpen;
            return (
                <VoiceCaptureSheet
                    open={open}
                    onOpenChange={(next) => {
                        onOpenChange(next);
                        setOpen(next);
                    }}
                    userKey="user-1"
                />
            );
        }

        renderWithMessages(<Harness />);

        expect(await screen.findByText('briefing.wav')).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: /upload & transcribe/i }));

        const continueBtn = await screen.findByRole('button', { name: /continue in background/i });
        fireEvent.click(continueBtn);
        expect(onOpenChange).toHaveBeenCalledWith(false);

        // Reopening the mounted sheet starts fresh at the recorder instead of the old capture.
        act(() => setSheetOpen(true));
        expect(await screen.findByRole('button', { name: /start recording/i })).toBeTruthy();
    });

    it('resets to a fresh recorder when closed externally via Review in voice inbox', async () => {
        await saveVoiceDraft(makeDraft({ id: 'res-1', userKey: 'user-1' }));
        const openedInboxFor = vi.fn();

        let setSheetOpen: (next: boolean) => void = () => {};
        function Harness() {
            const [open, setOpen] = useState(true);
            setSheetOpen = setOpen;
            return (
                <VoiceCaptureSheet
                    open={open}
                    onOpenChange={setOpen}
                    userKey="user-1"
                    onOpenInbox={(captureId) => {
                        openedInboxFor(captureId);
                        setOpen(false);
                    }}
                />
            );
        }

        renderWithMessages(<Harness />);

        expect(await screen.findByText('briefing.wav')).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: /upload & transcribe/i }));

        expect(await screen.findByText('Confirmed action plan for Q4.')).toBeTruthy();
        fireEvent.click(screen.getByRole('button', { name: /review in recordings/i }));
        expect(openedInboxFor).toHaveBeenCalledWith('cap-1');

        // Reopening the persistently mounted sheet must start at the fresh recorder, never the previous transcript.
        act(() => setSheetOpen(true));
        expect(await screen.findByRole('button', { name: /start recording/i })).toBeTruthy();
        expect(screen.queryByText('Confirmed action plan for Q4.')).toBeNull();
    });

    it('displays contextual target banner when launched from a Note or Committee and allows detaching', async () => {
        renderWithMessages(
            <VoiceCaptureSheet
                open={true}
                onOpenChange={() => {}}
                userKey="user-1"
                initialTarget={{ type: 'note', id: 'note-42', label: 'Board Briefing' }}
                initialMode="meeting"
            />,
        );

        expect(await screen.findByText(/recording for board briefing/i)).toBeTruthy();

        fireEvent.click(screen.getByRole('button', { name: /detach linked record/i }));
        expect(screen.queryByText(/recording for board briefing/i)).toBeNull();
    });

    it('resets recording mode back to auto when reopened globally after committee dictation', async () => {
        let setProps: (next: { open: boolean; mode?: 'auto' | 'meeting' }) => void = () => {};
        function Harness() {
            const [state, setState] = useState<{ open: boolean; mode?: 'auto' | 'meeting' }>({
                open: true,
                mode: 'meeting',
            });
            setProps = setState;
            return (
                <VoiceCaptureSheet
                    open={state.open}
                    onOpenChange={(open) => setState((prev) => ({ ...prev, open }))}
                    userKey="user-1"
                    initialTarget={
                        state.mode === 'meeting' ? { type: 'committee', id: 'comm-1', label: 'Board Committee' } : null
                    }
                    initialMode={state.mode}
                />
            );
        }

        renderWithMessages(<Harness />);

        // Opened from a committee: Meeting mode + speaker diarization toggle are active.
        expect(await screen.findByText(/recording for board committee/i)).toBeTruthy();
        expect(screen.getByText(/identify separate speakers/i)).toBeTruthy();

        // Close and reopen globally with no initialMode: resets back to Auto (no diarization toggle).
        act(() => setProps({ open: false, mode: undefined }));
        act(() => setProps({ open: true, mode: undefined }));
        expect(await screen.findByRole('button', { name: /start recording/i })).toBeTruthy();
        expect(screen.queryByText(/recording for board committee/i)).toBeNull();
        expect(screen.queryByText(/identify separate speakers/i)).toBeNull();
    });

    it('offers Add to note primary action, hides mode switcher, and filters unrelated drafts during direct note dictation', async () => {
        await saveVoiceDraft(makeDraft({ id: 'global-unrelated', userKey: 'user-1', filename: 'other.wav' }));
        await saveVoiceDraft(
            makeDraft({
                id: 'dict-1',
                userKey: 'user-1',
                mode: 'transcript',
                filename: 'note-memo.wav',
                target: { type: 'note', id: 'note-1', label: 'Board Minutes' },
            }),
        );
        const onInsertTranscript = vi.fn();

        renderWithMessages(
            <VoiceCaptureSheet
                open={true}
                onOpenChange={() => {}}
                userKey="user-1"
                initialTarget={{ type: 'note', id: 'note-1', label: 'Board Minutes' }}
                initialMode="transcript"
                onInsertTranscript={onInsertTranscript}
                onOpenInbox={vi.fn()}
            />,
        );

        expect(await screen.findByText(/recording for board minutes/i)).toBeTruthy();
        expect(await screen.findByText('note-memo.wav')).toBeTruthy();
        expect(screen.queryByText('other.wav')).toBeNull();
        expect(screen.queryByRole('button', { name: /detach linked record/i })).toBeNull();

        fireEvent.click(screen.getByRole('button', { name: /upload & transcribe/i }));
        const insertBtn = await screen.findByRole('button', { name: /add to note/i });
        fireEvent.click(insertBtn);

        expect(onInsertTranscript).toHaveBeenCalledWith('Confirmed action plan for Q4.');
    });
});
