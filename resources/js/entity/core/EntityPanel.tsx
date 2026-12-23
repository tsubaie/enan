import { ArrowLeft, Ellipsis, Link2, Trash2, X } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import { SaveStatus } from '@/components/SaveStatus';
import { useNotice } from '@/components/Toast';

import type { SaveState } from './types';
import { withoutReturn } from './url-state';

type Props = {
    /** The record's name, shown in the bar once its heading has scrolled away. */
    name: string;
    close: () => void;
    /** EP-B10: where the record's save stands, shown beside the way out. */
    saving?: SaveState;
    /** EP-B37: moves a live record to the trash, from the bar's menu. */
    remove?: (() => void) | undefined;
    pending?: boolean;
    /** The module's own quick controls in the bar, beside the menu. */
    actions?: ReactNode;
    /** The module's own entries in the menu, between the link and the trash. */
    menu?: ReactNode;
    /** EP-B57: the record this one was opened from, to go back to. */
    back?: Back | undefined;
    /** Optional action bar anchored to the bottom of the drawer. */
    footer?: ReactNode;
    children: ReactNode;
};

export type Back = { label: string; go: () => void };

/** EP-B57: the way back to the record a panel or a list was opened from. */
export function BackPill({ label, go }: Back) {
    const t = useTranslations('common');

    return (
        <Button
            variant="ghost"
            size="sm"
            onClick={go}
            title={t('backTo', { name: label })}
            aria-label={t('backTo', { name: label })}
            className="max-w-[45%] min-w-0 shrink gap-1.5 rounded-full bg-accent/12 ps-2 font-medium text-accent hover:bg-accent/20 hover:text-accent"
        >
            <ArrowLeft aria-hidden={true} className="size-3.5 shrink-0 rtl:rotate-180" />
            <bdi className="truncate">{label}</bdi>
        </Button>
    );
}

// Ported from Enan's EntityPanel: the bar with the save state and the one way out (EP-B38), then
// the record. EP-B50: beside it sits one menu for what is done to the record as a whole: copy its link, move it
// to the trash.
export function EntityPanel({
    name,
    close,
    saving = 'idle',
    remove,
    pending = false,
    actions,
    menu,
    back,
    footer,
    children,
}: Props) {
    const t = useTranslations('common');
    const notice = useNotice();
    // The address already names the open record (EP-B01), so the link is the address, less the
    // way back that belongs to this reader's path (EP-B57).
    const copyLink = () =>
        void Promise.resolve()
            .then(() => navigator.clipboard.writeText(withoutReturn(window.location.href)))
            .then(
                () => notice(t('linkCopied')),
                () => notice(t('error')),
            );
    const root = useRef<HTMLDivElement>(null);
    const scrolled = useHeadingGone(root);

    useHeadingFocus(root);

    return (
        <>
            <div className="panel-bar relative z-20 flex min-h-12 items-center gap-1 px-3 py-2 max-lg:pt-4">
                <span
                    aria-hidden={true}
                    className="absolute inset-x-0 top-1.5 mx-auto h-1 w-9 rounded-full bg-text-muted/40 lg:hidden"
                />
                {back && <BackPill {...back} />}
                <div className="flex min-w-0 flex-1 items-center gap-2 ps-1 text-xs text-text-muted">
                    {scrolled && <bdi className="min-w-0 truncate text-sm font-medium text-text">{name}</bdi>}
                </div>
                {saving !== 'idle' && <SaveStatus state={saving} />}
                {actions}
                <Menu>
                    <MenuTrigger
                        render={
                            <Button
                                variant="ghost"
                                size="icon-sm"
                                className="rounded-full max-lg:size-9"
                                aria-label={t('moreActions')}
                            />
                        }
                    >
                        <Ellipsis className="size-4" />
                    </MenuTrigger>
                    <MenuContent>
                        <MenuItem onClick={copyLink}>
                            <Link2 aria-hidden={true} />
                            {t('copyLink')}
                        </MenuItem>
                        {menu}
                        {remove && (
                            <MenuItem tone="danger" disabled={pending} onClick={remove}>
                                <Trash2 aria-hidden={true} />
                                {t('delete')}
                            </MenuItem>
                        )}
                    </MenuContent>
                </Menu>
                <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={t('close')}
                    onClick={close}
                    className="rounded-full max-lg:size-9 max-lg:bg-surface-raised"
                >
                    <X className="size-4" />
                </Button>
            </div>
            {/* The record scrolls under the bar, not behind it: its top edge dissolves into the glass,
                so the bar needs no backing of its own. */}
            <div
                data-panel-scroll={true}
                className="panel-scroll flex min-h-0 flex-1 shrink! flex-col overflow-x-hidden overflow-y-auto overscroll-contain"
            >
                <div
                    ref={root}
                    tabIndex={-1}
                    className="flex flex-[1_0_auto] flex-col p-4 outline-none lg:px-8 lg:pt-7 lg:pb-5"
                >
                    {children}
                </div>
            </div>
            {footer && (
                <div className="relative z-20 shrink-0 border-t border-border/70 bg-surface/95 px-4 py-3 backdrop-blur-md lg:px-8">
                    {footer}
                </div>
            )}
        </>
    );
}

// EP-B17: focus enters the panel on the record's heading, so the record is announced.
function useHeadingFocus(root: RefObject<HTMLElement | null>) {
    useEffect(() => {
        root.current?.querySelector<HTMLElement>('h2')?.focus({ preventScroll: true });
    }, [root]);
}

// An observer rather than a scroll listener: it reports the crossing, not every frame of the journey.
function useHeadingGone(root: RefObject<HTMLElement | null>) {
    const [gone, setGone] = useState(false);

    useEffect(() => {
        const heading = root.current?.querySelector('h2');

        if (!heading || typeof IntersectionObserver === 'undefined') {
            return;
        }

        // Measured against the record's own scroller, so the panel sliding in does not count as
        // the heading leaving.
        const observer = new IntersectionObserver(([entry]) => setGone(entry ? !entry.isIntersecting : false), {
            root: heading.closest('[data-panel-scroll]'),
            threshold: 1,
        });

        observer.observe(heading);

        return () => observer.disconnect();
    }, [root]);

    return gone;
}
