import { Link, router, usePage } from '@inertiajs/react';
import { Maximize2, SquarePen, X } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { IntlProvider, useTranslations, type AbstractIntlMessages } from 'use-intl';

import { Button, buttonClass } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { SkeletonRows } from '@/components/Skeleton';
import { AssistantAvatar } from '@/components/assistant/AssistantAvatar';
import { AssistantThreadView } from '@/components/assistant/AssistantThreadView';
import { VoiceCall } from '@/components/assistant/call/VoiceCall';
import { assistantFetchHeaders } from '@/components/assistant/stream';
import type { CitationRef, ContextPillView, ThreadDetail } from '@/components/assistant/types';
import { useChat } from '@/components/assistant/use-chat';
import { useVisibleViewport } from '@/components/use-visible-viewport';
import { useKeepCaptions } from '@/layouts/use-keep-captions';
import { intlLocale } from '@/lib/format';
import type { Assignee } from '@/pages/tasks/types';
import type { SharedProps } from '@/types/shared';

const LISTS: Record<string, string> = {
    task: '/tasks',
    note: '/notes',
    kpi: '/kpis',
    committee: '/committees',
    person: '/people',
};

type Setup = { messages: AbstractIntlMessages; calls?: boolean; assignees: Assignee[]; today: string };

type Props = {
    open: boolean;
    desktop: boolean;
    /** The record open on the page. */
    about: ContextPillView | null;
    /** Counts the times a record's menu asked about it (ASST-B21). */
    asked: number;
    /** The chat the panel showed last, which it comes back to. */
    threadId: string | null;
    onThread: (id: string | null) => void;
    onClose: () => void;
};

/** ASST-B16: the chat, over whatever page is open. */
export default function AssistantPanel({ open, onClose, ...chat }: Props) {
    const c = useTranslations('common');
    const { locale, numerals, assistant_avatar, assistant_name } = usePage<SharedProps>().props;
    const [setup, setSetup] = useState<Setup | null>(null);
    const [failed, setFailed] = useState(false);

    useVisibleViewport(open && !chat.desktop);

    const load = useCallback(async () => {
        setFailed(false);
        try {
            const res = await fetch('/api/v1/assistant/panel', { headers: assistantFetchHeaders() });
            if (!res.ok) throw new Error('setup');
            setSetup((await res.json()) as Setup);
        } catch {
            setFailed(true);
        }
    }, []);

    // Each opening asks again, so "today" is right the morning after.
    useEffect(() => {
        if (open) void load();
    }, [open, load]);

    return (
        <section
            hidden={!open}
            role={open ? 'dialog' : undefined}
            aria-label={c('assistantChat')}
            onKeyDown={(event) => {
                // A picker inside closes itself first.
                const inside = event.target instanceof Element && event.currentTarget.contains(event.target);
                if (event.key !== 'Escape' || event.defaultPrevented || !inside) return;
                if ((event.target as Element).getAttribute('aria-expanded') === 'true') return;
                event.stopPropagation();
                onClose();
            }}
            className="assistant-panel"
        >
            <header className="flex shrink-0 items-center gap-2.5 border-b border-border/50 py-2 ps-4 pe-2">
                <AssistantAvatar variant={assistant_avatar} size="sm" alive={true} />
                <h2 className="min-w-0 flex-1 truncate text-sm font-semibold">{assistant_name || c('assistant')}</h2>
                {chat.threadId && (
                    <Button
                        variant="ghost"
                        size="icon"
                        aria-label={c('assistantNewChat')}
                        title={c('assistantNewChat')}
                        className="pointer-coarse:size-11"
                        onClick={() => chat.onThread(null)}
                    >
                        <SquarePen aria-hidden={true} />
                    </Button>
                )}
                <Link
                    href={chat.threadId ? `/assistant/${chat.threadId}` : '/assistant'}
                    aria-label={c('assistantFullPage')}
                    title={c('assistantFullPage')}
                    className={`${buttonClass('ghost', 'icon')} pointer-coarse:size-11`}
                >
                    <Maximize2 aria-hidden={true} />
                </Link>
                <Button
                    variant="ghost"
                    size="icon"
                    aria-label={c('close')}
                    title={c('close')}
                    className="pointer-coarse:size-11"
                    onClick={onClose}
                >
                    <X aria-hidden={true} />
                </Button>
            </header>
            {setup ? (
                <IntlProvider locale={intlLocale(locale, numerals)} messages={setup.messages} timeZone="UTC">
                    <Chat {...chat} open={open} setup={setup} onClose={onClose} />
                </IntlProvider>
            ) : (
                <div className="p-4">
                    {failed ? (
                        <ErrorPanel action={{ label: c('retry'), run: () => void load() }}>{c('error')}</ErrorPanel>
                    ) : (
                        <SkeletonRows count={4} />
                    )}
                </div>
            )}
        </section>
    );
}

function Chat({ open, desktop, about, asked, threadId, onThread, onClose, setup }: Props & { setup: Setup }) {
    const { dir, user, assistant_avatar, assistant_name, assistant_captions } = usePage<SharedProps>().props;
    const keepCaptions = useKeepCaptions();
    const composer = useRef<HTMLTextAreaElement | null>(null);
    // The record the reader took off the chat. Opening another one offers that one.
    const [dismissed, setDismissed] = useState<string | null>(null);
    const offered = about && about.id !== dismissed ? about : null;
    useEffect(() => setDismissed(null), [asked]);

    const showThread = useRef<(id: string) => Promise<boolean>>(async () => false);
    const opening = useRef<{ id: string; read: Promise<boolean> } | null>(null);
    /** Reads a chat once, however often it is asked for meanwhile: a late second answer would undo what was sent since. */
    const openThread = (id: string) => {
        if (opening.current?.id === id) return opening.current.read;
        const read = showThread
            .current(id)
            .catch(() => false)
            .finally(() => {
                if (opening.current?.read === read) opening.current = null;
            });
        opening.current = { id, read };
        return read;
    };
    const { activeThread, setActiveThread, resumeReply, leave, view, calling, startCall, call } = useChat({
        about: offered,
        draftsOf: user?.email,
        awaited: threadId,
        load: openThread,
        created: (thread) => onThread(thread.id),
        applied: () => router.reload(),
        undone: () => {
            router.reload();
            if (threadId) void showThread.current(threadId);
        },
    });

    const wanted = useRef(threadId);
    useEffect(() => {
        wanted.current = threadId;
        showThread.current = async (id) => {
            const res = await fetch(`/api/v1/assistant/threads/${id}`, { headers: assistantFetchHeaders() }).catch(
                () => null,
            );
            if (wanted.current !== id) return true;
            // Without a connection, or from a server in trouble, the chat may still be there; one in the trash is not carried on.
            if (!res || res.status >= 500) return false;
            const thread = res.ok ? ((await res.json()) as { thread: ThreadDetail }).thread : null;
            if (!thread || thread.deleted_at) {
                onThread(null);
                return true;
            }
            setActiveThread(thread);
            resumeReply(id);
            return true;
        };
    });

    const shown = activeThread?.id ?? null;
    useEffect(() => {
        if (threadId === shown) return;
        if (threadId) {
            void openThread(threadId);
            return;
        }
        leave();
        setActiveThread(null);
        setDismissed(null);
        composer.current?.focus();
        // Only when another chat is asked for: a chat just stored sets both.
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [threadId]);

    const closeCall = useRef(call.onClose);
    useEffect(() => {
        if (open) composer.current?.focus();
        // ASST-C10: a call is not carried on out of sight.
        else closeCall.current();
    }, [open]);

    const context = offered ?? activeThread?.context ?? null;
    const dismissContext = () => {
        setDismissed(about?.id ?? null);
        if (!activeThread?.context) return;
        setActiveThread({ ...activeThread, context: null });
        void fetch(`/api/v1/assistant/threads/${activeThread.id}`, {
            method: 'PATCH',
            headers: assistantFetchHeaders(),
            body: JSON.stringify({ clear_context: true }),
        }).catch(() => null);
    };

    const openRecord = (citation: CitationRef) => {
        const list = LISTS[citation.entity_type];
        if (!list) return;
        // On a phone the record fills the screen, and the chat would lie over it.
        if (!desktop) onClose();
        router.visit(`${list}?panel=${citation.id}`);
    };

    if (calling) {
        return (
            <VoiceCall
                {...view}
                {...call}
                dir={dir}
                assistantAvatar={assistant_avatar}
                assistantName={assistant_name}
                titled={false}
                about={context?.title}
                captions={assistant_captions ?? true}
                onCaptions={keepCaptions}
                onOpenCitation={openRecord}
                assignees={setup.assignees}
                today={setup.today}
            />
        );
    }

    return (
        <AssistantThreadView
            {...view}
            onCall={setup.calls ? startCall : undefined}
            dir={dir}
            userName={user?.name}
            assistantAvatar={assistant_avatar}
            assistantName={assistant_name}
            context={context}
            onDismissContext={dismissContext}
            onOpenCitation={openRecord}
            composerRef={composer}
            assignees={setup.assignees}
            today={setup.today}
        />
    );
}
