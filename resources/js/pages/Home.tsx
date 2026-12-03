import { Head } from '@inertiajs/react';
import type { ReactNode } from 'react';
import { useFormatter, useTranslations } from 'use-intl';

import { AppShell } from '@/layouts/AppShell';

// Ported from Enan's HomePage: the day, the page's headline, and the board of tiles. No module that
// feeds a tile exists yet, so the board shows Enan's own empty state.
type Props = {
    /** The request's moment, in milliseconds since the epoch. */
    now: number;
};

const page = 'home-page mx-auto max-w-[1280px] px-4 pt-8 pb-10 sm:px-6 lg:px-10 lg:pt-8 lg:pb-5';

export default function Home({ now }: Props) {
    const t = useTranslations('home');
    const common = useTranslations('common');
    const format = useFormatter();
    // The day is the reader's own, so it turns at their midnight rather than the server's...
    const date = format.dateTime(new Date(now), {
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        weekday: 'long',
        day: 'numeric',
        month: 'long',
        year: 'numeric',
        calendar: 'gregory',
    });

    return (
        <>
            <Head title={common('brand')} />
            <div className={page}>
                <header className="flex flex-wrap items-end justify-between gap-x-8 gap-y-5">
                    <div className="min-w-0 max-w-2xl">
                        <p className="text-sm text-text-muted">{date}</p>
                        <h1 className="home-headline mt-3 text-start text-title leading-snug font-light text-balance">
                            {t('title')}
                        </h1>
                    </div>
                </header>
                <div className="home-tile entity-glass glass-static mt-10 rounded-2xl border bg-bg/50 px-6 py-10 text-start">
                    <p className="text-sm">{t('empty')}</p>
                </div>
            </div>
        </>
    );
}

Home.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
