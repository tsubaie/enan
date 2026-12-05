import { Link2, X } from 'lucide-react';
import { useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { SaveStatus } from '@/components/SaveStatus';
import { useNotice } from '@/components/Toast';
import { cn } from '@/lib/cn';

import type { SaveState } from './types';

type Props = {
    /** The record's name, shown in the bar once its heading has scrolled away. */
    name: string;
    close: () => void;
    /** EP-B10: where the record's save stands, shown beside the way out. */
    saving?: SaveState;
    children: ReactNode;
};

// Ported from Enan's EntityPanel: the bar with the save state and the one way out (EP-B38), then
// the record. EP-B50: the bar also copies the record's link.
export function EntityPanel({ name, close, saving = 'idle', children }: Props) {
    const t = useTranslations('common');
    const notice = useNotice();
    // The address already names the open record (EP-B01), so the link is the address.
    const copyLink = () =>
        void Promise.resolve()
            .then(() => navigator.clipboard.writeText(window.location.href))
            .then(
                () => notice(t('linkCopied')),
                () => notice(t('error')),
            );
    const root = useRef<HTMLDivElement>(null);
    const scrolled = useHeadingGone(root);

    useHeadingFocus(root);

    return (
        <>
            <div
                className={cn(
                    'panel-bar sticky top-0 z-20 flex min-h-12 items-center gap-1 px-3 py-2 max-lg:pt-4',
                    scrolled && 'panel-bar-scrolled',
                )}
            >
                <span
                    aria-hidden={true}
                    className="absolute inset-x-0 top-1.5 mx-auto h-1 w-9 rounded-full bg-text-muted/40 lg:hidden"
                />
                <div className="flex min-w-0 flex-1 items-center gap-2 ps-1 text-xs text-text-muted">
                    {scrolled && <bdi className="min-w-0 truncate text-sm font-medium text-text">{name}</bdi>}
                </div>
                {saving !== 'idle' && <SaveStatus state={saving} />}
                <Button
                    variant="ghost"
                    size="icon-sm"
                    className="rounded-full"
                    aria-label={t('copyLink')}
                    title={t('copyLink')}
                    onClick={copyLink}
                >
                    <Link2 className="size-4" />
                </Button>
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
            <div
                ref={root}
                tabIndex={-1}
                className="flex flex-[1_0_auto] flex-col p-4 outline-none lg:px-8 lg:pt-7 lg:pb-5"
            >
                {children}
            </div>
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

        const observer = new IntersectionObserver(([entry]) => setGone(entry ? !entry.isIntersecting : false), {
            threshold: 1,
        });

        observer.observe(heading);

        return () => observer.disconnect();
    }, [root]);

    return gone;
}
