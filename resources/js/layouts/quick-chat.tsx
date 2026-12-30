import { router, usePage } from '@inertiajs/react';
import { PictureInPicture2, Sparkles } from 'lucide-react';
import { createContext, use, useCallback, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { MenuItem } from '@/components/Menu';
import type { ContextPillView } from '@/components/assistant/types';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';
import { readPanel } from '@/entity/core/url-state';
import type { SharedProps } from '@/types/shared';

type QuickChat = {
    /** The chat the panel shows, or a new one. */
    threadId: string | null;
    setThreadId: (id: string | null) => void;
    /** The next page opens with the panel on it. */
    opening: boolean;
    opened: () => void;
    /** Goes back to the page the reader came from, with this chat in the panel over it. */
    popOut: (threadId: string | null) => void;
    /** Goes back to the page the reader came from. */
    leave: () => void;
    /** Opens the chat about this record: over the page, or on a phone in the full page. */
    ask: (record: ContextPillView) => void;
    /** Counts what was asked, so a record taken off the chat is offered again. */
    asked: number;
    /** The record a chat on the full page was opened to ask about. */
    about: ContextPillView | null;
    dropAbout: () => void;
};

const QuickChatContext = createContext<QuickChat | null>(null);

export const useQuickChat = () => use(QuickChatContext);

export const onFullPage = (url: string) => /^\/assistant(?:[/?]|$)/.test(url);

const KINDS: Record<string, string> = {
    tasks: 'task',
    notes: 'note',
    kpis: 'kpi',
    committees: 'committee',
    people: 'person',
};

/** The record open on the page, which a question from here is about. */
export function openRecord(url: string, detail: unknown): ContextPillView | null {
    const kind = KINDS[url.split(/[/?]/)[1] ?? ''];
    const { panel } = readPanel(url);
    if (!kind || !panel || !detail || typeof detail !== 'object') return null;
    const record = detail as Record<string, unknown>;
    const title = record.title ?? record.full_name ?? record.name;
    if (record.id !== panel || record.deleted_at || typeof title !== 'string') return null;

    return { entity_type: kind, id: panel, title };
}

/** ⌘J / Ctrl+J, by the key's place too, so it works on an Arabic keyboard. */
export const isChatShortcut = (event: KeyboardEvent) =>
    (event.metaKey || event.ctrlKey) &&
    !event.altKey &&
    !event.shiftKey &&
    (event.code === 'KeyJ' || event.key.toLowerCase() === 'j');

export const dialogOpen = () => document.querySelector('[role=dialog], [role=alertdialog]') !== null;

/** ASST-B16: what the chat panel and the full page hand each other. */
export function QuickChatProvider({ children }: { children: ReactNode }) {
    const { url } = usePage();
    const [threadId, setThreadId] = useState<string | null>(null);
    const [opening, setOpening] = useState(false);
    const [asked, setAsked] = useState(0);
    const [about, setAbout] = useState<ContextPillView | null>(null);
    const cameFrom = useRef('/');
    const desktop = useBreakpoint();

    useEffect(() => {
        if (!onFullPage(url)) cameFrom.current = url;
        // It was asked for a new chat: another page, or another chat, is not about it.
        if (!/^\/assistant(?:\?|$)/.test(url)) setAbout(null);
    }, [url]);

    const leave = () => router.visit(cameFrom.current);
    const popOut = (id: string | null) => {
        setThreadId(id);
        // On a phone the chat is always the full page, so there is no panel to go back to.
        setOpening(desktop);
        leave();
    };

    const dropAbout = useCallback(() => setAbout(null), []);
    const ask = (record: ContextPillView) => {
        if (desktop) {
            setAsked((count) => count + 1);
            setOpening(true);
            return;
        }
        setAbout(record);
        router.visit('/assistant');
    };

    return (
        <QuickChatContext
            value={{
                threadId,
                setThreadId,
                opening,
                opened: () => setOpening(false),
                popOut,
                leave,
                ask,
                asked,
                about,
                dropAbout,
            }}
        >
            {children}
        </QuickChatContext>
    );
}

/** ASST-B21: in a record's menu, a chat about that record. `leave` saves what was edited before a phone goes to the chat. */
export function AskAssistant({ leave }: { leave: (then: () => void) => void }) {
    const t = useTranslations('common');
    const { url, props } = usePage<SharedProps & { detail?: unknown }>();
    const chat = useQuickChat();
    const desktop = useBreakpoint();
    const record = openRecord(url, props.detail);

    if (!chat || !record || !props.assistant_chat_enabled) return null;

    const ask = () => chat.ask(record);

    return (
        <MenuItem onClick={() => (desktop ? ask() : leave(ask))}>
            <Sparkles aria-hidden={true} />
            {t('askAssistant')}
        </MenuItem>
    );
}

/** On the full page: the chat in the panel, over the page the reader came from. The shortcut that opens the panel does the same. */
export function PopOutChat({ threadId }: { threadId: string | null }) {
    const t = useTranslations('common');
    const label = t('assistantPopOut');
    const chat = useQuickChat();

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (!chat || !isChatShortcut(event)) return;
            event.preventDefault();
            if (!event.repeat && !dialogOpen()) chat.popOut(threadId);
        };
        window.addEventListener('keydown', onKeyDown);

        return () => window.removeEventListener('keydown', onKeyDown);
    });

    return (
        chat && (
            <Button
                variant="ghost"
                size="icon-sm"
                aria-label={label}
                aria-keyshortcuts="Control+J Meta+J"
                title={`${label} (Ctrl+J)`}
                className="rounded-full pointer-coarse:size-11"
                onClick={() => chat.popOut(threadId)}
            >
                <PictureInPicture2 className="size-4" aria-hidden={true} />
            </Button>
        )
    );
}
