import { router, usePage } from '@inertiajs/react';
import { PictureInPicture2 } from 'lucide-react';
import { createContext, use, useEffect, useRef, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';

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
};

const QuickChatContext = createContext<QuickChat | null>(null);

export const useQuickChat = () => use(QuickChatContext);

export const onFullPage = (url: string) => /^\/assistant(?:[/?]|$)/.test(url);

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
    const cameFrom = useRef('/');
    const desktop = useBreakpoint();

    useEffect(() => {
        if (!onFullPage(url)) cameFrom.current = url;
    }, [url]);

    const leave = () => router.visit(cameFrom.current);
    const popOut = (id: string | null) => {
        setThreadId(id);
        // On a phone the chat is always the full page, so there is no panel to go back to.
        setOpening(desktop);
        leave();
    };

    return (
        <QuickChatContext value={{ threadId, setThreadId, opening, opened: () => setOpening(false), popOut, leave }}>
            {children}
        </QuickChatContext>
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
