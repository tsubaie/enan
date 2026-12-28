import { router } from '@inertiajs/react';
import { useEffect, useState, type ReactNode } from 'react';

import { Bar, Skeleton, SkeletonRows } from '@/components/Skeleton';

export type PageShape = 'home' | 'list' | 'feed' | 'admin' | 'cards';

const lists = ['tasks', 'notes', 'kpis', 'people', 'committees'];

/** EP-B56: the shape of the page an address leads to, or none for a page drawn without the shell. */
export function shapeOf(pathname: string): PageShape | null {
    const first = pathname.split('/')[1] ?? '';

    if (first === '') {
        return 'home';
    }

    if (first === 'notifications') {
        return 'feed';
    }

    if (first === 'admin') {
        return 'admin';
    }

    return lists.includes(first) ? 'list' : first === 'account' ? 'cards' : null;
}

// How long a page may take before its placeholder replaces the old one: a quick answer never flashes.
const PATIENCE = 150;

// EP-B56: a click to another page of the shell shows that page's shape until it arrives, instead of
// leaving the old page on screen. Only a visit to another address counts: a filter, a reload of a
// few props or a write keeps its own page and its own pending state.
export function useArriving(): PageShape | null {
    const [arriving, setArriving] = useState<{ href: string; shape: PageShape } | null>(null);

    useEffect(() => {
        let timer: ReturnType<typeof setTimeout> | undefined;
        let pending: string | null = null;

        const stopStart = router.on('start', (event) => {
            const { visit } = event.detail;
            const shape = shapeOf(visit.url.pathname);

            if (
                visit.method !== 'get' ||
                visit.only.length > 0 ||
                visit.url.pathname === window.location.pathname ||
                !shape
            ) {
                return;
            }

            pending = visit.url.href;
            clearTimeout(timer);
            timer = setTimeout(() => setArriving({ href: visit.url.href, shape }), PATIENCE);
        });
        // Polls and reloads finish beside the visit; only the visit's own end takes the placeholder away.
        const stopFinish = router.on('finish', (event) => {
            if (event.detail.visit.url.href !== pending) {
                return;
            }

            pending = null;
            clearTimeout(timer);
            setArriving(null);
        });

        return () => {
            stopStart();
            stopFinish();
            clearTimeout(timer);
        };
    }, []);

    return arriving?.shape ?? null;
}

export function PageSkeleton({ shape, label }: { shape: PageShape; label: string }) {
    if (shape === 'home') {
        return (
            <Skeleton label={label} className="mx-auto max-w-[92rem] px-4 pt-5 pb-10 sm:px-6 sm:pt-7 xl:px-10">
                <Bar className="h-4 w-40" />
                <Bar className="mt-4 h-10 w-[28rem] max-w-full" />
                <Bar className="mt-3 h-4 w-80 max-w-full" />
                <div className="mt-6 grid grid-cols-2 gap-3 lg:grid-cols-4 lg:gap-4">
                    {Array.from({ length: 4 }, (_, tile) => (
                        <Tile key={tile} className="h-28" />
                    ))}
                </div>
                <div className="mt-4 grid gap-4 lg:grid-cols-[1.55fr_1fr]">
                    <Tile className="h-96" />
                    <Tile className="h-96" />
                </div>
            </Skeleton>
        );
    }

    if (shape === 'list') {
        return (
            <Skeleton label={label} className="flex gap-6 p-3 pb-24 lg:p-6">
                <Rail />
                <div className="grid min-w-0 flex-1 content-start gap-2">
                    <Bar className="mb-2 h-10 w-full rounded-full" />
                    {Array.from({ length: 6 }, (_, row) => (
                        <div
                            key={row}
                            className="grid min-h-14 content-center gap-2 rounded-2xl border border-border/60 bg-bg/50 px-3 py-3.5"
                        >
                            <Bar className="h-3.5 w-2/5" />
                            <Bar className="h-3 w-1/4" />
                        </div>
                    ))}
                </div>
            </Skeleton>
        );
    }

    if (shape === 'feed') {
        return (
            <Skeleton label={label} className="px-5 py-8 lg:px-8">
                <div className="mb-4 flex max-w-3xl gap-2">
                    <Bar className="h-9 w-44 rounded-full" />
                    <Bar className="h-9 w-40 rounded-full" />
                </div>
                <Tile className="max-w-3xl">
                    <SkeletonRows count={6} mark={true} />
                </Tile>
            </Skeleton>
        );
    }

    if (shape === 'admin') {
        return (
            <Skeleton label={label} className="flex gap-6 px-5 py-6 lg:p-6">
                <Rail />
                <div className="min-w-0 flex-1 lg:py-2">
                    <Cards />
                </div>
            </Skeleton>
        );
    }

    return (
        <Skeleton label={label} className="max-w-3xl px-5 py-8 lg:px-8">
            <Cards />
        </Skeleton>
    );
}

function Rail() {
    return (
        <div className="hidden w-[216px] shrink-0 gap-2 rounded-2xl border border-border/60 p-3 lg:grid lg:content-start">
            {Array.from({ length: 7 }, (_, row) => (
                <Bar key={row} className="h-8 w-full rounded-xl" />
            ))}
        </div>
    );
}

function Cards() {
    return (
        <>
            <Bar className="mb-6 h-7 w-48" />
            <div className="grid max-w-3xl gap-8">
                <Tile className="h-24" />
                <Tile className="h-56">
                    <SkeletonRows count={3} />
                </Tile>
                <Tile className="h-40" />
            </div>
        </>
    );
}

function Tile({ className, children }: { className: string; children?: ReactNode }) {
    return <div className={`rounded-2xl border border-border/60 bg-bg/50 p-3 ${className}`}>{children}</div>;
}
