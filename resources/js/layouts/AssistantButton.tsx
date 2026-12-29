import { router, usePage } from '@inertiajs/react';
import { ArrowDown, ArrowLeftRight, ArrowUp, EyeOff, Maximize2 } from 'lucide-react';
import {
    lazy,
    Suspense,
    useEffect,
    useLayoutEffect,
    useRef,
    useState,
    type PointerEvent as ReactPointerEvent,
} from 'react';
import { useTranslations } from 'use-intl';

import { Menu, MenuContent, MenuItem } from '@/components/Menu';
import { useNotice } from '@/components/Toast';
import { AssistantAvatar } from '@/components/assistant/AssistantAvatar';
import type { ContextPillView } from '@/components/assistant/types';
import { useBreakpoint } from '@/entity/adapter/useBreakpoint';
import { readPanel } from '@/entity/core/url-state';
import { still } from '@/entity/core/use-slide';
import { cn } from '@/lib/cn';
import { useWrite } from '@/pages/admin/write';
import type { SharedProps } from '@/types/shared';

import { cornerByKey, nearestCorner, readCorner, rememberCorner, type Corner } from './corner';
import { dialogOpen, isChatShortcut, onFullPage, useQuickChat } from './quick-chat';

const AssistantPanel = lazy(() => import('./AssistantPanel'));

const DRAG_PX = 8;
const HOLD_MS = 500;
const SCROLL_REST_MS = 500;

const KINDS: Record<string, string> = {
    tasks: 'task',
    notes: 'note',
    kpis: 'kpi',
    committees: 'committee',
    people: 'person',
};

/** The record open on the page, which a question from here is about. */
function openRecord(url: string, detail: unknown): ContextPillView | null {
    const kind = KINDS[url.split(/[/?]/)[1] ?? ''];
    const { panel } = readPanel(url);
    if (!kind || !panel || !detail || typeof detail !== 'object') return null;
    const record = detail as Record<string, unknown>;
    const title = record.title ?? record.full_name ?? record.name;
    if (record.id !== panel || record.deleted_at || typeof title !== 'string') return null;

    return { entity_type: kind, id: panel, title };
}

/** ASST-B16: the Assistant from any page: a button that rests in a corner, and the chat it opens there. */
export function AssistantButton() {
    const { url, props } = usePage<SharedProps & { detail?: unknown }>();
    const chat = useQuickChat();

    // The full page is the same chat with more room, so it takes the panel's place.
    if (!props.user || !props.assistant_chat_enabled || !chat || onFullPage(url)) {
        return null;
    }

    return (
        <QuickChat
            about={openRecord(url, props.detail)}
            threadId={chat.threadId}
            onThread={chat.setThreadId}
            opening={chat.opening}
            onOpened={chat.opened}
        />
    );
}

type Props = {
    about: ContextPillView | null;
    threadId: string | null;
    onThread: (id: string | null) => void;
    opening: boolean;
    onOpened: () => void;
};

function QuickChat({ about, threadId, onThread, opening, onOpened }: Props) {
    const t = useTranslations('common');
    const { dir, assistant_avatar, assistant_button } = usePage<SharedProps>().props;
    const rtl = dir === 'rtl';
    const desktop = useBreakpoint();
    const notice = useNotice();
    const { send } = useWrite();
    const [corner, setCorner] = useState(readCorner);
    const [open, setOpen] = useState(opening);
    // The panel stays once opened, so closing it keeps the draft and the answer being written.
    const [used, setUsed] = useState(opening);
    const [menu, setMenu] = useState(false);
    // Let go of near its own corner it still has to glide back, so every drop draws again.
    const [, setDrops] = useState(0);
    const button = useRef<HTMLButtonElement | null>(null);
    const droppedAt = useRef<DOMRect | null>(null);
    const pressed = useRef(false);

    useEffect(() => {
        if (opening) onOpened();
    }, [opening, onOpened]);

    const fullPage = () => router.visit(threadId ? `/assistant/${threadId}` : '/assistant');
    const show = () => {
        // ASST-B20: on a phone the chat is a screen of its own.
        if (!desktop) {
            fullPage();
            return;
        }
        setUsed(true);
        setOpen(true);
    };
    const close = () => {
        setOpen(false);
        requestAnimationFrame(() => button.current?.focus());
    };
    const move = (next: Corner) => {
        droppedAt.current = button.current?.getBoundingClientRect() ?? null;
        setCorner(next);
        rememberCorner(next);
    };

    // From where it was let go of, or stood, it glides to its new corner.
    useLayoutEffect(() => {
        const element = button.current;
        const from = droppedAt.current;
        droppedAt.current = null;
        if (!element || !from || still() || typeof element.animate !== 'function') return;
        const to = element.getBoundingClientRect();
        element.animate(
            [{ transform: `translate(${from.left - to.left}px, ${from.top - to.top}px)` }, { transform: 'none' }],
            { duration: 320, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
        );
    });

    useEffect(() => {
        const onKeyDown = (event: KeyboardEvent) => {
            if (!isChatShortcut(event)) return;
            event.preventDefault();
            if (event.repeat) return;
            if (open) close();
            else if (!dialogOpen()) show();
        };
        window.addEventListener('keydown', onKeyDown);

        return () => window.removeEventListener('keydown', onKeyDown);
    });

    // Scrolling anything on the page fades the button; pages scroll in different places, so it listens for them all.
    useEffect(() => {
        let rest: ReturnType<typeof setTimeout> | undefined;
        const onScroll = () => {
            button.current?.setAttribute('data-quiet', '');
            clearTimeout(rest);
            rest = setTimeout(() => button.current?.removeAttribute('data-quiet'), SCROLL_REST_MS);
        };
        window.addEventListener('scroll', onScroll, { capture: true, passive: true });

        return () => {
            clearTimeout(rest);
            window.removeEventListener('scroll', onScroll, { capture: true });
        };
    }, []);

    const release = useRef<(() => void) | null>(null);
    useEffect(() => () => release.current?.(), []);

    const onPointerDown = (event: ReactPointerEvent<HTMLButtonElement>) => {
        pressed.current = false;
        if (event.button !== 0 || !event.isPrimary) return;
        release.current?.();
        const element = event.currentTarget;
        const start = { x: event.clientX, y: event.clientY };
        let dragging = false;
        const hold = setTimeout(() => {
            pressed.current = true;
            setMenu(true);
        }, HOLD_MS);

        const onMove = (at: PointerEvent) => {
            if (at.pointerId !== event.pointerId || pressed.current) return;
            const x = at.clientX - start.x;
            const y = at.clientY - start.y;
            if (!dragging && Math.hypot(x, y) < DRAG_PX) return;
            dragging = true;
            clearTimeout(hold);
            element.setAttribute('data-dragging', '');
            element.style.transform = `translate(${x}px, ${y}px)`;
        };
        const end = (at: PointerEvent) => {
            if (at.pointerId !== event.pointerId) return;
            release.current?.();
            if (!dragging) return;
            // The click that ends a drag opens nothing.
            pressed.current = true;
            const page = element.closest('.app-canvas')?.getBoundingClientRect();
            const box = element.getBoundingClientRect();
            element.style.transform = '';
            if (!page) return;
            const centre = { x: box.left + box.width / 2, y: box.top + box.height / 2 };
            const next = at.type === 'pointercancel' ? corner : nearestCorner(centre, page, rtl);
            droppedAt.current = box;
            setDrops((count) => count + 1);
            setCorner(next);
            rememberCorner(next);
        };
        window.addEventListener('pointermove', onMove);
        window.addEventListener('pointerup', end);
        window.addEventListener('pointercancel', end);
        release.current = () => {
            release.current = null;
            clearTimeout(hold);
            element.removeAttribute('data-dragging');
            window.removeEventListener('pointermove', onMove);
            window.removeEventListener('pointerup', end);
            window.removeEventListener('pointercancel', end);
        };
    };
    const [block, side] = corner.split('-') as ['top' | 'bottom', 'start' | 'end'];

    return (
        <>
            {assistant_button && (
                <>
                    <button
                        ref={button}
                        type="button"
                        hidden={open}
                        data-corner={corner}
                        aria-label={t('openAssistant')}
                        aria-keyshortcuts="Control+J Meta+J ArrowUp ArrowDown ArrowLeft ArrowRight"
                        title={menu ? undefined : `${t('openAssistant')} (Ctrl+J)`}
                        onPointerDown={onPointerDown}
                        onClick={() => {
                            if (!pressed.current) show();
                            pressed.current = false;
                        }}
                        onContextMenu={(event) => {
                            event.preventDefault();
                            release.current?.();
                            setMenu(true);
                        }}
                        onKeyDown={(event) => {
                            pressed.current = false;
                            const next = cornerByKey(corner, event.key, rtl);
                            if (!next) return;
                            event.preventDefault();
                            // The list on the page moves by the same keys.
                            event.stopPropagation();
                            move(next);
                        }}
                        className="assistant-button"
                    >
                        <AssistantAvatar variant={assistant_avatar} size="md" />
                    </button>
                    <Menu open={menu} onOpenChange={setMenu}>
                        <MenuContent
                            anchor={button}
                            side={block === 'top' ? 'bottom' : 'top'}
                            align={side}
                            sideOffset={8}
                        >
                            <MenuItem onClick={fullPage}>
                                <Maximize2 aria-hidden={true} />
                                {t('assistantFullPage')}
                            </MenuItem>
                            <MenuItem onClick={() => move(`${block}-${side === 'start' ? 'end' : 'start'}`)}>
                                <ArrowLeftRight aria-hidden={true} />
                                {t('assistantMoveSide')}
                            </MenuItem>
                            <MenuItem onClick={() => move(`${block === 'top' ? 'bottom' : 'top'}-${side}`)}>
                                {block === 'top' ? <ArrowDown aria-hidden={true} /> : <ArrowUp aria-hidden={true} />}
                                {t(block === 'top' ? 'assistantMoveDown' : 'assistantMoveUp')}
                            </MenuItem>
                            <MenuItem
                                onClick={() =>
                                    send({
                                        url: '/account/preferences',
                                        method: 'put',
                                        data: { key: 'user.assistant_button', value: 'hidden' },
                                        done: () => notice(t('assistantHidden')),
                                        fail: () => notice(t('error')),
                                    })
                                }
                            >
                                <EyeOff aria-hidden={true} />
                                {t('assistantHide')}
                            </MenuItem>
                        </MenuContent>
                    </Menu>
                </>
            )}
            {used && (
                <div data-corner={corner} className={cn('assistant-place', !open && 'invisible')}>
                    <button
                        type="button"
                        tabIndex={-1}
                        aria-hidden={true}
                        className="assistant-scrim lg:hidden"
                        onClick={close}
                    />
                    <Suspense fallback={null}>
                        <AssistantPanel
                            open={open}
                            desktop={desktop}
                            about={about}
                            threadId={threadId}
                            onThread={onThread}
                            onClose={close}
                        />
                    </Suspense>
                </div>
            )}
        </>
    );
}
