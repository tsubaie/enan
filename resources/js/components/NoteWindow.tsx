import { Dialog as DialogPrimitive } from '@base-ui/react/dialog';
import { useEffect, useRef, useState, type ReactNode, type Ref } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { Dialog, DialogContent } from './Dialog';

type Props = {
    /** What the window is showing, named in its bar: the note's title. */
    title: string;
    /** NOTES-B28: whether the window fills the screen. The address keeps this, so the page owns it. */
    maximized: boolean;
    onMaximizedChange: (maximized: boolean) => void;
    /** The content, told which size it is drawn at. */
    children: (maximized: boolean) => ReactNode;
};

// The frame a note's content is read and written in: a window inside the record, under a slim bar
// with a desktop window's three lights, lit only when they do something: green maximizes, and red or yellow brings the window back. The same window fills the screen when it is maximized (NOTES-B28, EP-B44); in the record
// it keeps a fixed height, scrolls inside, and fades its last lines while there is more below.
export function NoteWindow({ title, maximized, onMaximizedChange, children }: Props) {
    const t = useTranslations('common');
    // The keyboard rests on the window itself when it opens and when it closes, never on a light:
    // a light that was not pressed should not look pressed.
    const inRecord = useRef<HTMLDivElement>(null);
    const onScreen = useRef<HTMLDivElement>(null);

    return (
        <>
            {maximized ? (
                <p className="rounded-2xl border border-dashed border-border px-4 py-6 text-center text-sm text-text-muted">
                    {t('inExpandedView')}
                </p>
            ) : (
                <Frame
                    title={<bdi className="truncate">{title}</bdi>}
                    maximized={false}
                    toggle={onMaximizedChange}
                    ref={inRecord}
                >
                    {children(false)}
                </Frame>
            )}
            <Dialog open={maximized} onOpenChange={onMaximizedChange}>
                <DialogContent
                    // The window's own button is the way out.
                    closeLabel={null}
                    initialFocus={onScreen}
                    finalFocus={inRecord}
                    className="note-window-sheet flex h-[94dvh] w-[min(1240px,calc(100%-2rem))] flex-col gap-0 overflow-hidden p-0 sm:max-w-none"
                >
                    <Frame
                        title={<DialogPrimitive.Title className="truncate">{title}</DialogPrimitive.Title>}
                        maximized={true}
                        toggle={onMaximizedChange}
                        ref={onScreen}
                    >
                        {children(true)}
                    </Frame>
                </DialogContent>
            </Dialog>
        </>
    );
}

type FrameProps = {
    title: ReactNode;
    maximized: boolean;
    toggle: (maximized: boolean) => void;
    ref: Ref<HTMLDivElement>;
    children: ReactNode;
};

function Frame({ title, maximized, toggle, ref, children }: FrameProps) {
    const t = useTranslations('common');
    const body = useRef<HTMLDivElement>(null);
    const more = useMoreBelow(body);
    const leave = maximized ? () => toggle(false) : undefined;

    return (
        <div
            ref={ref}
            tabIndex={-1}
            className={cn('note-window flex min-h-0 min-w-0 flex-col outline-none', maximized && 'flex-1')}
            data-maximized={maximized || undefined}
        >
            {/* The bar reads as a desktop window's wherever the page runs: the lights sit at the left. */}
            <div dir="ltr" className="flex h-10 shrink-0 items-center border-b border-border/50 px-2">
                <span className="flex w-24 shrink-0 items-center">
                    {/* Only a light that does something is lit. Red and yellow both bring a maximized
                        window back; red is the pointer's second way, so it is not announced twice. */}
                    <Light tone="bg-danger" label={t('collapseContent')} press={leave} hidden={true} />
                    <Light tone="bg-warning" label={t('collapseContent')} press={leave} />
                    <Light
                        tone="bg-success"
                        label={t('expandContent')}
                        press={maximized ? undefined : () => toggle(true)}
                    />
                </span>
                <span dir="auto" className="flex min-w-0 flex-1 justify-center text-xs font-medium text-text-muted">
                    {title}
                </span>
                <span className="w-24 shrink-0" />
            </div>
            <div
                ref={body}
                data-more={more || undefined}
                className={cn(
                    // The content fills the window, so a press anywhere in it lands on the text.
                    'note-window-body flex min-h-0 flex-col overflow-x-hidden overflow-y-auto overscroll-contain',
                    // Maximized, the content sets its own margin, so what it pins can span the window.
                    maximized ? 'flex-1' : 'min-h-56 max-h-104 p-4 max-lg:max-h-[55dvh]',
                )}
            >
                <div className={cn('flex min-w-0 grow flex-col', maximized && 'text-base leading-7')}>{children}</div>
            </div>
        </div>
    );
}

type LightProps = {
    tone: string;
    label: string;
    /** Without it the light is off: a grey dot, for the look alone. */
    press: (() => void) | undefined;
    hidden?: boolean;
};

const lightBox = 'flex size-6 items-center justify-center pointer-coarse:size-9';

// One of the bar's lights. The dot is small, so the button around it is the target.
function Light({ tone, label, press, hidden = false }: LightProps) {
    if (!press) {
        return (
            <span aria-hidden={true} className={lightBox}>
                <i className="size-3 rounded-full bg-text/15" />
            </span>
        );
    }

    return (
        <button
            type="button"
            aria-label={label}
            aria-hidden={hidden || undefined}
            tabIndex={hidden ? -1 : undefined}
            title={label}
            className={cn(
                lightBox,
                'press group rounded-full outline-none focus-visible:ring-3 focus-visible:ring-ring/50',
            )}
            onClick={press}
        >
            <i className={cn('size-3 rounded-full transition-transform group-hover:scale-125', tone)} />
        </button>
    );
}

/** Whether the box holds more than it shows below what is in view, so the fade says only what is true. */
function useMoreBelow(box: { current: HTMLDivElement | null }) {
    const [more, setMore] = useState(false);

    useEffect(() => {
        const element = box.current;

        if (!element) {
            return;
        }

        const measure = () => setMore(element.scrollHeight - element.scrollTop - element.clientHeight > 8);
        const watch = new ResizeObserver(measure);

        watch.observe(element);

        if (element.firstElementChild) {
            watch.observe(element.firstElementChild);
        }

        element.addEventListener('scroll', measure, { passive: true });
        measure();

        return () => {
            watch.disconnect();
            element.removeEventListener('scroll', measure);
        };
    }, [box]);

    return more;
}
