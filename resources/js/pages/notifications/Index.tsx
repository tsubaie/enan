import { Form, Head, router } from '@inertiajs/react';
import { Bell, CheckCheck, ListChecks, MessageSquare, NotebookPen, Target } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ChoiceSelect } from '@/components/ChoiceSelect';
import { EmptyState } from '@/components/EmptyState';
import { NotificationList, type Notice } from '@/components/NotificationList';
import { Segmented } from '@/components/Segmented';
import { ShowMore } from '@/components/ShowMore';
import { Skeleton, SkeletonRows } from '@/components/Skeleton';
import { AppShell, ShellTitle } from '@/layouts/AppShell';

type Kind = 'all' | 'tasks' | 'notes' | 'kpis' | 'comments';
type Props = {
    feed: { items: Notice[]; unread: number; total: number };
    filters: { unread: boolean; kind: Kind };
};

// NOTIF-B09: twenty, then Show more.
const PAGE = 20;
const kinds: Kind[] = ['all', 'tasks', 'notes', 'kpis', 'comments'];
const kindLabel = {
    all: 'kindAll',
    tasks: 'kindTasks',
    notes: 'kindNotes',
    kpis: 'kindKpis',
    comments: 'kindComments',
} as const;

/** NOTIF-B05: one request reads the line and lands on its record. */
function openNotice(notice: Notice) {
    router.post(`/notifications/${notice.id}/read`);
}

// Ported from Enan's NotificationsPage: every line kept for the member, filtered by whether it was
// read and by what it is about, with the filter in the address.
export default function Index({ feed, filters }: Props) {
    const t = useTranslations('notifications');
    const shared = useTranslations('common.notifications');
    const common = useTranslations('common');
    const [shown, setShown] = useState(PAGE);
    const [pending, setPending] = useState(false);
    const visible = feed.items.slice(0, shown);

    function show(next: Props['filters']) {
        router.get(
            '/notifications',
            { ...(next.unread && { unread: 'true' }), ...(next.kind !== 'all' && { kind: next.kind }) },
            {
                preserveState: true,
                preserveScroll: true,
                replace: true,
                onStart: () => setPending(true),
                onFinish: () => setPending(false),
            },
        );
    }

    const option = (kind: Kind) => ({ value: kind, label: t(kindLabel[kind]), text: t(kindLabel[kind]) });
    const narrowed = filters.unread || filters.kind !== 'all';

    return (
        <>
            <Head title={shared('title')} />
            <ShellTitle>{shared('title')}</ShellTitle>
            {/* The account page's canvas: the same glass tint behind a page of cards (tokens.css). */}
            <div className="account-page px-5 py-8 lg:px-8">
                <div className="mb-4 flex max-w-3xl flex-wrap items-center gap-2">
                    <Segmented
                        label={t('show')}
                        value={filters.unread ? 'unread' : 'all'}
                        options={[
                            { value: 'all', label: t('showAll') },
                            { value: 'unread', label: t('showUnread') },
                        ]}
                        onChange={(value) => show({ ...filters, unread: value === 'unread' })}
                    />
                    <div className="w-40 max-w-full">
                        <ChoiceSelect
                            label={t('kindFilter')}
                            value={filters.kind}
                            items={kinds.map(option)}
                            onChange={(kind) => show({ ...filters, kind })}
                        />
                    </div>
                    {feed.items.some((notice) => !notice.read) && (
                        <Form
                            action="/notifications/read-all"
                            method="post"
                            className="ms-auto"
                            options={{ preserveScroll: true }}
                        >
                            {({ processing }) => (
                                <>
                                    {filters.kind !== 'all' && <input type="hidden" name="kind" value={filters.kind} />}
                                    <Button type="submit" variant="outline" disabled={processing}>
                                        <CheckCheck aria-hidden={true} />
                                        {shared('markAllRead')}
                                    </Button>
                                </>
                            )}
                        </Form>
                    )}
                </div>
                {pending ? (
                    // NOTIF-B20: a changed filter shows the feed's shape until the lines arrive.
                    <Skeleton
                        label={common('loading')}
                        className="entity-glass glass-static max-w-3xl rounded-2xl border border-border/60 bg-bg/50 p-1.5"
                    >
                        <SkeletonRows count={6} mark={true} />
                    </Skeleton>
                ) : visible.length === 0 ? (
                    <EmptyState
                        icon={Bell}
                        around={[ListChecks, NotebookPen, Target, MessageSquare]}
                        tone={narrowed ? 'quiet' : 'accent'}
                        title={narrowed ? t('noneMatch') : shared('empty')}
                        description={narrowed ? t('noneMatchDescription') : t('emptyDescription')}
                    >
                        {narrowed && (
                            <Button variant="outline" onClick={() => show({ unread: false, kind: 'all' })}>
                                {common('clear')}
                            </Button>
                        )}
                    </EmptyState>
                ) : (
                    <NotificationList
                        notices={visible}
                        className="entity-glass glass-static max-w-3xl rounded-2xl border border-border/60 bg-bg/50 p-1.5"
                        onOpen={openNotice}
                    />
                )}
                {feed.items.length > shown && (
                    <ShowMore shown={shown} total={feed.total} pending={false} onMore={() => setShown(shown + PAGE)} />
                )}
            </div>
        </>
    );
}

Index.layout = (page: ReactNode) => <AppShell>{page}</AppShell>;
