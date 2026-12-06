import { Head, Link } from '@inertiajs/react';
import { CirclePlus } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useFormatter, useLocale, useTranslations } from 'use-intl';

import { buttonClass } from '@/components/Button';
import { AppShell } from '@/layouts/AppShell';
import { cn } from '@/lib/cn';
import { atUtc } from '@/lib/days';

import { Actions, itemsOf, Stream, Week, type StreamKey } from './home/Tiles';
import { links, type HomeSummary } from './home/types';

// Ported from Enan's HomePage: the day and what needs the principal, the week ahead, the Actions
// tile and the sections in the order the principal asks; an empty section joins one quiet line.
type Props = {
    /** The workspace's calendar day, `YYYY-MM-DD`. */
    today: string;
    home: HomeSummary;
};

const page = 'home-page mx-auto max-w-[1280px] px-4 pt-8 pb-10 sm:px-6 lg:px-10 lg:pt-8 lg:pb-5';

// HOME-B07: who to chase, what moved, the bodies carrying work, then their own recent writing.
const gridOrder: StreamKey[] = ['waiting', 'kpis', 'committees', 'notes'];

export default function Home({ today, home }: Props) {
    const t = useTranslations('home');
    const common = useTranslations('common');
    const format = useFormatter();
    // The workspace's day, the one the week and the counts below are reckoned in...
    const date = format.dateTime(atUtc(today), {
        timeZone: 'UTC',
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
                            <Headline home={home} />
                        </h1>
                    </div>
                    {/* HOME-B16: one quick capture, the task list's own create sheet. */}
                    <Link href={links.addTask} className={buttonClass()}>
                        <CirclePlus className="size-4" aria-hidden={true} />
                        {t('addTask')}
                    </Link>
                </header>
                <Board home={home} today={today} />
            </div>
        </>
    );
}

Home.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;

// HOME-B07: every number in the headline is one the reader finds below it, each a link into that work.
const parts = [
    { key: 'today', label: 'headline_today', href: links.today },
    { key: 'overdue', label: 'headline_overdue', href: links.overdue },
    { key: 'kpis', label: 'headline_kpis', href: links.kpis },
] as const;

function Headline({ home }: { home: HomeSummary }) {
    const t = useTranslations('home');
    const locale = useLocale();
    const counted = parts.filter(({ key }) => home[key].count > 0);

    if (counted.length === 0) {
        return t('headline_clear');
    }

    const total = counted.reduce((sum, { key }) => sum + home[key].count, 0);
    // Joined the way the reader's language joins a list; placeholders are swapped back for links.
    const joined = new Intl.ListFormat(locale, { type: 'conjunction' }).formatToParts(
        counted.map((_, index) => String(index)),
    );

    return (
        <>
            {joined.map((part, index) => {
                const entry = part.type === 'element' ? counted[Number(part.value)] : undefined;

                return entry ? (
                    <Link
                        key={entry.key}
                        href={entry.href}
                        className="underline-offset-4 transition-colors duration-150 hover:underline"
                    >
                        {t.rich(entry.label, {
                            count: home[entry.key].count,
                            n: (chunks) => <span className="font-normal text-accent tabular-nums">{chunks}</span>,
                        })}
                    </Link>
                ) : (
                    <Fragment key={`sep-${index}`}>{part.value}</Fragment>
                );
            })}{' '}
            {t('headline_tail', { count: total })}
        </>
    );
}

// HOME-B07, B15: one grid of three columns from 1024 px; Actions runs down the first column beside
// every row, the week across the other two, the remaining tiles two to a row under it. An odd last
// tile takes the whole row.
const actionSpan: Record<number, string> = {
    1: 'lg:row-span-1',
    2: 'lg:row-span-2',
    3: 'lg:row-span-3',
    4: 'lg:row-span-4',
};
const lgSpan: Record<number, string> = { 1: 'lg:col-span-1', 2: 'lg:col-span-2', 3: 'lg:col-span-3' };

function tileSpan(index: number, count: number, perRow: number) {
    const spare = count % perRow;
    const last = index === count - 1;
    let lg = 1;

    if (spare === 1 && last) {
        lg = perRow;
    } else if (spare === 2 && perRow === 3 && index === count - 2) {
        lg = 2;
    }

    return cn(last && count % 2 === 1 && 'md:col-span-2', lgSpan[lg]);
}

function Board({ home, today }: { home: HomeSummary; today: string }) {
    const working = home.overdue.count + home.today.count > 0;
    const tiles = gridOrder.filter((section) => itemsOf(home, section) > 0);
    const quiet = [
        ...(working ? [] : ['quiet_actions' as const]),
        ...gridOrder.filter((section) => itemsOf(home, section) === 0).map((section) => `quiet_${section}` as const),
    ];
    const perRow = working ? 2 : 3;
    const rows = 1 + Math.ceil(tiles.length / perRow);

    return (
        <>
            <div className="home-column mt-10 grid grid-cols-[minmax(0,1fr)] gap-5 md:grid-cols-[repeat(2,minmax(0,1fr))] lg:mt-8 lg:auto-rows-fr lg:grid-cols-[repeat(3,minmax(0,1fr))] lg:grid-rows-[auto]">
                {working && (
                    <Actions
                        home={home}
                        today={today}
                        className={cn('md:col-span-2 lg:col-span-1', actionSpan[rows])}
                    />
                )}
                <Week
                    home={home}
                    today={today}
                    className={cn('self-start md:col-span-2', !working && 'lg:col-span-3')}
                />
                {tiles.map((section, index) => (
                    <Stream
                        key={section}
                        section={section}
                        home={home}
                        today={today}
                        className={tileSpan(index, tiles.length, perRow)}
                    />
                ))}
            </div>
            <QuietLine keys={quiet} />
        </>
    );
}

// HOME-B02: the sections with nothing in them, said once, as one sentence.
function QuietLine({ keys }: { keys: `quiet_${'actions' | StreamKey}`[] }) {
    const t = useTranslations('home');
    const locale = useLocale();

    if (keys.length === 0) {
        return null;
    }

    const text = new Intl.ListFormat(locale, { type: 'conjunction' }).format(keys.map((key) => t(key)));

    return <p className="home-quiet mt-6 text-sm font-light text-text-muted first-letter:uppercase">{text}.</p>;
}
