import type { CallLine } from '../types';

export type Usage = {
    text_in: number;
    text_cached: number;
    audio_in: number;
    audio_cached: number;
    text_out: number;
    audio_out: number;
};

export const NOTHING_USED: Usage = {
    text_in: 0,
    text_cached: 0,
    audio_in: 0,
    audio_cached: 0,
    text_out: 0,
    audio_out: 0,
};

export type Tool = { id: string; name: string; args: string };

/** What happens on a call, whichever service holds it. */
export type LineEvent =
    | { type: 'open' }
    /** The connection dropped for a moment, came back, or is gone. */
    | { type: 'shaky' }
    | { type: 'steady' }
    | { type: 'lost' }
    /** The member began to speak, or finished: their words may come later. */
    | { type: 'hearing' }
    | { type: 'heard'; id: string }
    /** More of what is being said, or with `whole` all of it. */
    | { type: 'words'; id: string; who: CallLine['who']; text: string; whole: boolean }
    /** The voice is composing an answer, or is done with it. */
    | { type: 'answering' }
    | { type: 'answered'; ok: boolean; tools: Tool[] }
    /** A tool asked for in the middle of an answer. */
    | { type: 'tool'; tool: Tool }
    | { type: 'speaking'; on: boolean }
    /** Everything this connection has used so far. */
    | { type: 'spent'; usage: Usage };

/** How one service words its events, and wants to be answered. */
export interface Dialect {
    read(event: never): LineEvent[];
    /** What to send with the answer of a tool. */
    toolAnswer(tool: Tool, output: string): object;
    /** What to send for the voice to go on after its tools, when it does not by itself. */
    goOn: object | null;
    /** What to send for the voice to stop. None when the service has no such thing. */
    interrupt(answering: boolean): object[];
}

type Tokens = { text_tokens?: number; audio_tokens?: number };

/** The events of OpenAI's Realtime API that a call acts on, with only the fields it reads. */
type OpenAiEvent = {
    type: string;
    item_id?: string;
    delta?: string;
    transcript?: string;
    response?: {
        status?: string;
        output?: { type: string; call_id?: string; name?: string; arguments?: string }[];
        usage?: {
            input_tokens?: number;
            output_tokens?: number;
            input_token_details?: Tokens & { cached_tokens_details?: Tokens };
            output_token_details?: Tokens;
        };
    };
};

/** OpenAI, and ElevenLabs, which speaks the same. */
export function openAiDialect(): Dialect {
    const spent = { ...NOTHING_USED };

    const answered = (response: OpenAiEvent['response']): LineEvent[] => {
        const { input_token_details: read, output_token_details: wrote, ...all } = response?.usage ?? {};
        // Tokens that are not told apart are text.
        spent.text_in += read?.text_tokens ?? (read?.audio_tokens === undefined ? (all.input_tokens ?? 0) : 0);
        spent.audio_in += read?.audio_tokens ?? 0;
        spent.text_cached += read?.cached_tokens_details?.text_tokens ?? 0;
        spent.audio_cached += read?.cached_tokens_details?.audio_tokens ?? 0;
        spent.text_out += wrote?.text_tokens ?? (wrote?.audio_tokens === undefined ? (all.output_tokens ?? 0) : 0);
        spent.audio_out += wrote?.audio_tokens ?? 0;

        const ok = response?.status === 'completed';
        const tools = (ok ? (response.output ?? []) : [])
            .filter((item) => item.type === 'function_call')
            .map((item) => ({ id: item.call_id ?? '', name: item.name ?? '', args: item.arguments ?? '{}' }));
        return [
            { type: 'spent', usage: { ...spent } },
            { type: 'answered', ok, tools },
        ];
    };

    return {
        read(event: OpenAiEvent) {
            const id = event.item_id ?? '';
            switch (event.type) {
                case 'input_audio_buffer.speech_started':
                    return [{ type: 'hearing' }];
                case 'input_audio_buffer.committed':
                    return [{ type: 'heard', id }];
                case 'conversation.item.input_audio_transcription.completed':
                    return [{ type: 'words', id, who: 'user', text: event.transcript ?? '', whole: true }];
                case 'conversation.item.input_audio_transcription.failed':
                    return [{ type: 'words', id, who: 'user', text: '', whole: true }];
                case 'response.output_audio_transcript.delta':
                    return [{ type: 'words', id, who: 'assistant', text: event.delta ?? '', whole: false }];
                case 'response.output_audio_transcript.done':
                    return [{ type: 'words', id, who: 'assistant', text: event.transcript ?? '', whole: true }];
                case 'response.created':
                    return [{ type: 'answering' }];
                case 'output_audio_buffer.started':
                    return [{ type: 'speaking', on: true }];
                case 'output_audio_buffer.stopped':
                case 'output_audio_buffer.cleared':
                    return [{ type: 'speaking', on: false }];
                case 'response.done':
                    return answered(event.response);
                default:
                    return [];
            }
        },
        toolAnswer: ({ id }, output) => ({
            type: 'conversation.item.create',
            item: { type: 'function_call_output', call_id: id, output },
        }),
        goOn: { type: 'response.create' },
        interrupt: (answering) => [
            ...(answering ? [{ type: 'response.cancel' }] : []),
            { type: 'output_audio_buffer.clear' },
        ],
    };
}

type Counted = { modality: string; tokens: number }[];

/** The events of Gemini's Live Interactions API that a call acts on. */
type GeminiEvent = {
    event_type: string;
    transcript_id?: string;
    source?: 'user' | 'model';
    transcription_type?: string;
    text?: string;
    call_id?: string;
    name?: string;
    arguments?: object;
    status?: string;
    usage?: {
        total_thought_tokens?: number;
        input_tokens_by_modality?: Counted;
        output_tokens_by_modality?: Counted;
    };
};

export function geminiDialect(): Dialect {
    /** Who says what is being written down, and what is written so far. */
    const saying = new Map<string, { who: CallLine['who']; text: string }>();
    const count = (tokens: Counted | undefined, sound: boolean) =>
        (tokens ?? [])
            .filter(({ modality }) => (modality === 'audio') === sound)
            .reduce((sum, { tokens }) => sum + tokens, 0);

    /** It counts from the start of the connection by itself. */
    const spent = (usage: NonNullable<GeminiEvent['usage']>): LineEvent => ({
        type: 'spent',
        usage: {
            ...NOTHING_USED,
            text_in: count(usage.input_tokens_by_modality, false),
            audio_in: count(usage.input_tokens_by_modality, true),
            text_out: count(usage.output_tokens_by_modality, false) + (usage.total_thought_tokens ?? 0),
            audio_out: count(usage.output_tokens_by_modality, true),
        },
    });
    const status = (now: string | undefined): LineEvent[] => {
        if (now === 'in_progress') return [{ type: 'answering' }];
        if (now === 'idle') return [{ type: 'answered', ok: true, tools: [] }];
        return now === 'completed' || now === 'failed' || now === 'cancelled' ? [{ type: 'lost' }] : [];
    };

    return {
        read(event: GeminiEvent) {
            const id = event.transcript_id ?? '';
            const line = saying.get(id);
            switch (event.event_type) {
                // It takes nothing before this, though the connection is open.
                case 'interaction.connected':
                    return [{ type: 'open' }];
                case 'output.transcript.start': {
                    const who = event.source === 'user' ? 'user' : 'assistant';
                    saying.set(id, { who, text: '' });
                    return [
                        ...(who === 'user' ? [{ type: 'hearing' as const }] : []),
                        { type: 'words', id, who, text: '', whole: false },
                    ];
                }
                case 'output.transcript.delta':
                    // An interim guess is said again once it is certain.
                    if (!line || event.transcription_type === 'interim') return [];
                    line.text += event.text ?? '';
                    return [{ type: 'words', id, who: line.who, text: event.text ?? '', whole: false }];
                case 'output.transcript.stop':
                    if (!line) return [];
                    saying.delete(id);
                    return [
                        { type: 'words', id, who: line.who, text: line.text, whole: true },
                        ...(line.who === 'user' ? [{ type: 'heard' as const, id }] : []),
                    ];
                case 'output.audio.start':
                    return [{ type: 'speaking', on: true }];
                case 'output.audio.stop':
                case 'output.interrupted':
                    return [{ type: 'speaking', on: false }];
                case 'function_call':
                    return [
                        {
                            type: 'tool',
                            tool: {
                                id: event.call_id ?? '',
                                name: event.name ?? '',
                                args: JSON.stringify(event.arguments ?? {}),
                            },
                        },
                    ];
                case 'interaction.status_update':
                    return [...(event.usage ? [spent(event.usage)] : []), ...status(event.status)];
                case 'interaction.requires_reconnection':
                    return [{ type: 'lost' }];
                default:
                    return [];
            }
        },
        toolAnswer: ({ id, name }, output) => ({
            event_type: 'function_result',
            call_id: id,
            name,
            is_error: false,
            result: { output },
        }),
        goOn: null,
        interrupt: () => [],
    };
}
