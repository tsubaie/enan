import type { ToolActivityStep, TurnView } from './types';

function xsrfToken(): string {
    const pair = document.cookie
        .split(';')
        .map((chunk) => chunk.trim())
        .find((chunk) => chunk.startsWith('XSRF-TOKEN='));
    return pair ? decodeURIComponent(pair.slice('XSRF-TOKEN='.length)) : '';
}

export function assistantFetchHeaders(extra?: Record<string, string>): HeadersInit {
    return {
        Accept: 'application/json',
        'Content-Type': 'application/json',
        'X-Requested-With': 'XMLHttpRequest',
        'X-XSRF-TOKEN': xsrfToken(),
        ...extra,
    };
}

export type StreamCallbacks = {
    onTurnStart?: (payload: { user_turn: TurnView; thread_title: string }) => void;
    onTextDelta?: (delta: string) => void;
    onToolActivity?: (steps: ToolActivityStep[]) => void;
    onDone?: (turn: TurnView) => void;
    onError?: (error: { code: string; message?: string }) => void;
};

export type TemporaryHistoryItem = {
    role: 'user' | 'assistant';
    content: string;
};

async function consumeAssistantStream(response: Response, callbacks: StreamCallbacks): Promise<void> {
    if (!response.ok) {
        let code = 'request_failed';
        let errorMessage: string | undefined;
        try {
            const payload = (await response.json()) as { code?: string; message?: string };
            if (payload.code) code = payload.code;
            if (payload.message) errorMessage = payload.message;
        } catch {
            // Fall through to generic status code.
        }
        callbacks.onError?.({ code, message: errorMessage });
        return;
    }

    const body = response.body;
    if (!body) {
        callbacks.onError?.({ code: 'empty_stream' });
        return;
    }

    const reader = body.getReader();
    const decoder = new TextDecoder();
    let buffer = '';

    const dispatchFrame = (rawFrame: string) => {
        const lines = rawFrame.split(/\r?\n/);
        let eventName = 'message';
        const dataLines: string[] = [];

        for (const line of lines) {
            if (line.startsWith('event:')) {
                eventName = line.slice(6).trim();
            } else if (line.startsWith('data:')) {
                dataLines.push(line.slice(5).trimStart());
            }
        }

        if (dataLines.length === 0) return;
        const dataText = dataLines.join('\n');
        let parsed: Record<string, unknown>;
        try {
            parsed = JSON.parse(dataText) as Record<string, unknown>;
        } catch {
            return;
        }

        switch (eventName) {
            case 'turn_start':
                callbacks.onTurnStart?.(parsed as { user_turn: TurnView; thread_title: string });
                break;
            case 'text_delta':
                if (typeof parsed.delta === 'string') {
                    callbacks.onTextDelta?.(parsed.delta);
                }
                break;
            case 'tool_activity':
                if (Array.isArray(parsed.steps)) {
                    callbacks.onToolActivity?.(parsed.steps as ToolActivityStep[]);
                }
                break;
            case 'done':
                if (parsed.turn) {
                    callbacks.onDone?.(parsed.turn as TurnView);
                }
                break;
            case 'error':
                callbacks.onError?.({
                    code: typeof parsed.code === 'string' ? parsed.code : 'stream_error',
                    message: typeof parsed.message === 'string' ? parsed.message : undefined,
                });
                break;
        }
    };

    try {
        while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            buffer += decoder.decode(value, { stream: true });

            let sepIndex = buffer.indexOf('\n\n');
            while (sepIndex !== -1) {
                const frame = buffer.slice(0, sepIndex);
                buffer = buffer.slice(sepIndex + 2);
                if (frame.trim()) {
                    dispatchFrame(frame);
                }
                sepIndex = buffer.indexOf('\n\n');
            }
        }
        if (buffer.trim()) {
            dispatchFrame(buffer);
        }
    } finally {
        reader.releaseLock();
    }
}

/** Send one message to an Assistant thread and stream SSE frames until done or aborted (`ASST-B04`). */
export async function streamAssistantMessage(
    threadId: string,
    message: string,
    callbacks: StreamCallbacks,
    signal?: AbortSignal,
): Promise<void> {
    const response = await fetch(`/api/v1/assistant/threads/${threadId}/messages`, {
        method: 'POST',
        headers: assistantFetchHeaders({ Accept: 'text/event-stream' }),
        body: JSON.stringify({ message }),
        signal,
    });

    await consumeAssistantStream(response, callbacks);
}

/** Send one ephemeral message to the temporary Assistant endpoint with zero database persistence (`ASST-B08`). */
export async function streamTemporaryAssistantMessage(
    message: string,
    history: TemporaryHistoryItem[],
    callbacks: StreamCallbacks,
    signal?: AbortSignal,
): Promise<void> {
    const response = await fetch('/api/v1/assistant/temporary/messages', {
        method: 'POST',
        headers: assistantFetchHeaders({ Accept: 'text/event-stream' }),
        body: JSON.stringify({ message, history }),
        signal,
    });

    await consumeAssistantStream(response, callbacks);
}
