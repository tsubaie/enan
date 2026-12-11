import { Link, router, usePage, usePoll } from '@inertiajs/react';
import {
    ArrowRight,
    Bell,
    Ellipsis,
    House,
    Landmark,
    ListTodo,
    LogOut,
    type LucideIcon,
    NotebookPen,
    Search,
    Settings,
    Target,
    UserCog,
    UsersRound,
} from 'lucide-react';
import { createContext, use, useEffect, useRef, useState, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';
import { IntlProvider, useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { CountCircle } from '@/components/CountCircle';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/Dialog';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { ToastHost } from '@/components/Toast';
import { LanguageToggle } from '@/components/LanguageToggle';
import { Logo } from '@/components/Logo';
import { NotificationList, type Notice } from '@/components/NotificationList';
import { Skeleton, SkeletonRows } from '@/components/Skeleton';
import { cn } from '@/lib/cn';
import { intlLocale, useCount } from '@/lib/format';
import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import { useLanguageChoice } from '@/lib/useLanguageChoice';
import type { SharedProps } from '@/types/shared';

import { PageSkeleton, useArriving } from './PageSkeleton';
import { SearchPaletteProvider, useGlobalSearch } from './search-palette';

// Ported from Enan's AppShell (ADR 0086): one persistent shell around every page. From 1024 px the
// menu and the page are two panels inset from the window; below it the page fills the screen under
// a header and over a floating bottom bar. Only the destinations that exist yet are listed.
type Destination = {
    href: string;
    key: 'home' | 'tasks' | 'people' | 'notes' | 'committees' | 'kpis' | 'kpisShort';
    icon: LucideIcon;
};

const destinations: Destination[] = [
    { href: '/', key: 'home', icon: House },
    { href: '/tasks', key: 'tasks', icon: ListTodo },
    { href: '/notes', key: 'notes', icon: NotebookPen },
    { href: '/committees', key: 'committees', icon: Landmark },
    { href: '/kpis', key: 'kpis', icon: Target },
    { href: '/people', key: 'people', icon: UsersRound },
];

const mobilePrimary: Destination[] = [
    { href: '/', key: 'home', icon: House },
    { href: '/tasks', key: 'tasks', icon: ListTodo },
    { href: '/notes', key: 'notes', icon: NotebookPen },
    { href: '/kpis', key: 'kpisShort', icon: Target },
];

const mobileOverflow: Destination[] = [
    { href: '/committees', key: 'committees', icon: Landmark },
    { href: '/people', key: 'people', icon: UsersRound },
];

function isPathActive(path: string, href: string) {
    return href === '/' ? path === '/' : path === href || path.startsWith(`${href}/`);
}

// EP-B07: a page's title sits in the shell's header. The header owns the place and the page fills it.
const TitleSlot = createContext<HTMLElement | null>(null);

export type PollExtras = () => { only: string[]; reset?: string[] };

const PollSlot = createContext<RefObject<PollExtras | null> | null>(null);

// Lets the active page fold its own props into the shell's 60-second poll instead of firing a second one.
export function useShellPoll(contribute: PollExtras) {
    const slot = use(PollSlot);

    useEffect(() => {
        if (!slot) {
            return;
        }
        slot.current = contribute;

        return () => {
            if (slot.current === contribute) {
                slot.current = null;
            }
        };
    }, [slot, contribute]);
}

export function ShellTitle({ children, after }: { children: ReactNode; after?: ReactNode }) {
    const slot = use(TitleSlot);

    return slot
        ? createPortal(
              <>
                  {/* A phone's header has room for one of the two, and what follows says more. */}
                  <h1 className={cn('min-w-0 shrink-0 truncate text-nav font-normal', after && 'max-sm:sr-only')}>
                      {children}
                  </h1>
                  {after}
              </>,
              slot,
          )
        : null;
}

export function AppShell({ children }: { children: ReactNode }) {
    const { locale, dir, messages, numerals, user } = usePage<SharedProps>().props;

    const [title, setTitle] = useState<HTMLElement | null>(null);
    const pagePoll = useRef<PollExtras | null>(null);

    useDocumentLanguage(locale, dir);
    useFreshCounts(pagePoll);

    return (
        <IntlProvider locale={intlLocale(locale, numerals)} messages={messages} timeZone="UTC">
            <SearchPaletteProvider enabled={user !== null} userKey={user?.email ?? null}>
                <div className="flex h-dvh flex-col overflow-hidden bg-bg lg:grid lg:grid-cols-[240px_minmax(0,1fr)]">
                    <Sidebar />
                    <div className="app-canvas flex min-h-0 min-w-0 flex-1 flex-col bg-surface lg:m-2 lg:overflow-hidden lg:rounded-2xl lg:border">
                        <Header title={setTitle} />
                        <main
                            id="content"
                            className="min-h-0 min-w-0 flex-1 overflow-y-auto pb-[var(--mobile-nav-clear)] lg:pb-0"
                        >
                            <PollSlot value={pagePoll}>
                                <TitleSlot value={title}>
                                    <Toasts>
                                        <Arriving>{children}</Arriving>
                                    </Toasts>
                                </TitleSlot>
                            </PollSlot>
                        </main>
                    </div>
                    <MobileNav />
                </div>
            </SearchPaletteProvider>
        </IntlProvider>
    );
}

// EP-B56: while another page of the shell is on its way, its shape stands in for the old page.
function Arriving({ children }: { children: ReactNode }) {
    const shape = useArriving();
    const loading = useTranslations('common')('loading');

    return shape ? <PageSkeleton shape={shape} label={loading} /> : children;
}

// NOTIF-B04, TASKS-B17: the shell's numbers are asked for again every minute, and when the reader
// comes back to the window.
function useFreshCounts(pagePoll: RefObject<PollExtras | null>) {
    usePoll(60_000, () => {
        const extra = pagePoll.current?.();
        if (!extra) {
            return { only: ['nav'] };
        }

        return {
            only: ['nav', ...extra.only],
            ...(extra.reset ? { reset: extra.reset } : {}),
        };
    });

    useEffect(() => {
        const refresh = () => router.reload({ only: ['nav'], async: true });

        window.addEventListener('focus', refresh);

        return () => window.removeEventListener('focus', refresh);
    }, []);
}

// The app's receipts (Undo after a delete) stand in one place, on every page.
function Toasts({ children }: { children: ReactNode }) {
    const t = useTranslations('common');

    return (
        <ToastHost label={t('notices')} closeLabel={t('close')}>
            {children}
        </ToastHost>
    );
}

function Sidebar() {
    const t = useTranslations('common');

    return (
        <aside className="app-sidebar hidden min-h-0 flex-col overflow-y-auto px-2 py-3 lg:my-2 lg:ms-2 lg:flex lg:rounded-[20px] lg:border">
            <Link
                href="/"
                className="mb-8 flex min-w-0 items-center gap-3 rounded-lg px-2 py-1.5 font-display text-brand"
            >
                <span className="inline-flex size-9 shrink-0 items-center justify-center rounded-xl bg-accent-soft text-accent ring-1 ring-accent/25 ring-inset">
                    <Logo className="size-[22px]" />
                </span>
                <span className="min-w-0 truncate">{t('brand')}</span>
            </Link>
            <nav className="space-y-0.5">
                <Destinations rail={true} />
            </nav>
        </aside>
    );
}

function Destinations({ rail }: { rail: boolean }) {
    const t = useTranslations('common');
    const { url, props } = usePage<SharedProps>();
    const count = useCount();
    const path = url.split('?')[0] ?? '/';
    // TASKS-B17: how much is open, without opening the module. Zero is not worth a chip.
    const open: Partial<Record<string, number>> = { tasks: props.nav?.tasks ?? 0 };

    return destinations.map(({ href, key, icon: Icon }) => {
        const waiting = open[key] ?? 0;

        return (
            <Link
                key={href}
                href={href}
                aria-current={isPathActive(path, href) ? 'page' : undefined}
                className="group/nav flex h-11 items-center gap-3.5 rounded-xl px-3 text-sm font-light text-text-muted transition-colors duration-150 hover:bg-[var(--nav-hover)] hover:text-text aria-[current=page]:bg-[var(--nav-selected)] aria-[current=page]:font-normal aria-[current=page]:text-text rtl:text-nav"
            >
                <Icon
                    className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                    strokeWidth={1.75}
                    aria-hidden={true}
                />
                <span className={cn('min-w-0 truncate', rail && 'flex-1')}>{t(key)}</span>
                {rail && waiting > 0 && (
                    <CountCircle key={waiting} current={isPathActive(path, href)}>
                        {count(waiting)}
                    </CountCircle>
                )}
            </Link>
        );
    });
}

function MobileNav() {
    const t = useTranslations('common');
    const { url, props } = usePage<SharedProps>();
    const { locale, user } = props;
    const { pending, choose } = useLanguageChoice();
    const [moreOpen, setMoreOpen] = useState(false);
    const count = useCount();
    const unread = props.nav?.notifications ?? 0;
    const path = url.split('?')[0] ?? '/';
    const inOverflow =
        mobileOverflow.some(({ href }) => isPathActive(path, href)) ||
        isPathActive(path, '/notifications') ||
        isPathActive(path, '/admin') ||
        isPathActive(path, '/account');
    const tabClass =
        'group/nav flex flex-1 items-center rounded-[24px] font-light text-text-muted transition-colors duration-150 hover:bg-[var(--nav-hover)] hover:text-text aria-[current=page]:bg-[var(--nav-selected)] aria-[current=page]:font-normal aria-[current=page]:text-text';
    const sheetLinkClass =
        'group/nav flex h-11 items-center gap-3.5 rounded-xl px-3 text-sm font-light text-text-muted transition-colors hover:bg-[var(--nav-hover)] hover:text-text aria-[current=page]:bg-[var(--nav-selected)] aria-[current=page]:font-normal aria-[current=page]:text-accent';

    return (
        <>
            <nav className="mobile-navigation fixed inset-x-3 bottom-[var(--mobile-nav-bottom)] z-30 flex gap-0.5 rounded-[28px] border p-1 lg:hidden">
                {mobilePrimary.map(({ href, key, icon: Icon }) => (
                    <Link
                        key={href}
                        href={href}
                        aria-current={isPathActive(path, href) ? 'page' : undefined}
                        className={tabClass}
                    >
                        <Icon
                            className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                            strokeWidth={1.75}
                            aria-hidden={true}
                        />
                        <span className="max-w-full truncate">{t(key)}</span>
                    </Link>
                ))}
                <button
                    type="button"
                    aria-expanded={moreOpen}
                    aria-current={moreOpen || inOverflow ? 'page' : undefined}
                    className={cn('press-wash', tabClass)}
                    onClick={() => setMoreOpen(true)}
                >
                    <span className="relative">
                        <Ellipsis
                            className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                            strokeWidth={2}
                            aria-hidden={true}
                        />
                        {/* NOTIF-B04: a phone has no bell, so the way to the notifications says some are unread. */}
                        {(unread > 0 || user?.update_available) && (
                            <span className="absolute -end-1 -top-0.5 size-2 rounded-full bg-accent">
                                <span className="sr-only">
                                    {unread > 0 ? t('notifications.unread', { count: unread }) : t('updateAvailable')}
                                </span>
                            </span>
                        )}
                    </span>
                    <span className="max-w-full truncate">{t('moreNav')}</span>
                </button>
            </nav>
            <Dialog open={moreOpen} onOpenChange={setMoreOpen}>
                <DialogContent sheet={true} closeLabel={t('close')}>
                    <DialogTitle>{t('moreNav')}</DialogTitle>
                    <DialogDescription>{t('moreNavDescription')}</DialogDescription>
                    <nav className="grid gap-1">
                        {mobileOverflow.map(({ href, key, icon: Icon }) => (
                            <Link
                                key={href}
                                href={href}
                                aria-current={isPathActive(path, href) ? 'page' : undefined}
                                className={sheetLinkClass}
                                onClick={() => setMoreOpen(false)}
                            >
                                <Icon
                                    className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                                <span className="min-w-0 truncate">{t(key)}</span>
                            </Link>
                        ))}
                        <Link
                            href="/notifications"
                            aria-current={isPathActive(path, '/notifications') ? 'page' : undefined}
                            className={sheetLinkClass}
                            onClick={() => setMoreOpen(false)}
                        >
                            <Bell
                                className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                                strokeWidth={1.75}
                                aria-hidden={true}
                            />
                            <span className="min-w-0 flex-1 truncate">{t('notifications.title')}</span>
                            {unread > 0 && <CountCircle key={unread}>{count(unread)}</CountCircle>}
                        </Link>
                        {user?.can_administer && (
                            <Link
                                href="/admin"
                                aria-current={isPathActive(path, '/admin') ? 'page' : undefined}
                                className={sheetLinkClass}
                                onClick={() => setMoreOpen(false)}
                            >
                                <Settings
                                    className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                                <span className="min-w-0 flex-1 truncate">{t('admin')}</span>
                                {user.update_available && (
                                    <span
                                        className="size-2 shrink-0 rounded-full bg-accent"
                                        title={t('updateAvailable')}
                                    />
                                )}
                            </Link>
                        )}
                    </nav>
                    {user && (
                        <div className="grid gap-1 border-t pt-3">
                            <Link
                                href="/account"
                                aria-current={isPathActive(path, '/account') ? 'page' : undefined}
                                className="group/nav flex items-center gap-3 rounded-xl px-3 py-2 text-start transition-colors hover:bg-[var(--nav-hover)] aria-[current=page]:bg-[var(--nav-selected)]"
                                onClick={() => setMoreOpen(false)}
                            >
                                <Avatar name={user.name} size="sm" />
                                <span className="grid min-w-0 flex-1 gap-0.5">
                                    <span className="truncate text-sm font-medium text-text">
                                        <bdi>{user.name}</bdi>
                                    </span>
                                    <span className="truncate text-xs font-light text-text-muted" translate="no">
                                        <bdi dir="ltr">{user.email}</bdi>
                                    </span>
                                </span>
                            </Link>
                            <Link
                                href="/logout"
                                method="delete"
                                as="button"
                                className={sheetLinkClass}
                                onClick={() => setMoreOpen(false)}
                            >
                                <LogOut
                                    className="size-[19px] shrink-0 rtl:rotate-180"
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                                <span className="min-w-0 truncate">{t('logout')}</span>
                            </Link>
                        </div>
                    )}
                    <div className="flex items-center justify-between gap-3 border-t pt-3">
                        <span className="text-sm font-light text-text-muted">{t('language')}</span>
                        <LanguageToggle
                            current={locale}
                            label={t('language')}
                            names={{ en: t('english'), ar: t('arabic') }}
                            pending={pending}
                            onChoose={choose}
                        />
                    </div>
                </DialogContent>
            </Dialog>
        </>
    );
}

function Header({ title }: { title: (slot: HTMLElement | null) => void }) {
    const t = useTranslations('common');
    const { locale, user } = usePage<SharedProps>().props;
    const { pending, choose } = useLanguageChoice();

    return (
        <header className="flex min-h-[calc(3.5rem+env(safe-area-inset-top))] shrink-0 items-center gap-2 border-b px-4 pt-[env(safe-area-inset-top)] lg:px-6">
            <Link
                href="/"
                aria-label={t('home')}
                className="me-1 inline-flex size-8 shrink-0 items-center justify-center rounded-lg bg-accent-soft text-accent ring-1 ring-accent/25 ring-inset lg:hidden"
            >
                <Logo className="size-5" />
            </Link>
            <div ref={title} className="flex min-w-0 items-center gap-2 empty:hidden" />
            <div className="ms-auto flex shrink-0 items-center gap-1">
                {user && <SearchLauncher />}
                <div className="hidden items-center gap-1 lg:flex">
                    {user ? (
                        <>
                            <NotificationBell />
                            <AccountMenu user={user} />
                        </>
                    ) : (
                        <LanguageToggle
                            current={locale}
                            label={t('language')}
                            names={{ en: t('english'), ar: t('arabic') }}
                            pending={pending}
                            onChoose={choose}
                        />
                    )}
                </div>
            </div>
        </header>
    );
}

function isMacPlatform() {
    return typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/i.test(navigator.platform);
}

// SEARCH-B11: a compact ghost button (icon + label + shortcut hint on desktop, icon alone on mobile) —
// never a second text field above the entity list's own search bar.
function SearchLauncher() {
    const t = useTranslations('common');
    const search = useGlobalSearch();
    const shortcut = isMacPlatform() ? '⌘\u2060K' : 'Ctrl\u00a0K';

    return (
        <button
            type="button"
            aria-label={t('search')}
            aria-keyshortcuts="Meta+K Control+K"
            className="press inline-flex size-9 items-center justify-center gap-2 rounded-full text-sm font-light text-text-muted transition-colors outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 lg:h-9 lg:w-auto lg:border lg:border-border/50 lg:bg-surface-raised/40 lg:ps-3 lg:pe-2 lg:hover:border-border/80 lg:hover:bg-surface-raised/75"
            onClick={() => search?.open()}
        >
            <Search aria-hidden={true} className="size-[16px] shrink-0 lg:size-[15px]" strokeWidth={1.9} />
            <span className="hidden lg:inline">{t('search')}</span>
            <kbd
                translate="no"
                className="hidden rounded-md border border-border/60 bg-surface/60 px-1.5 py-0.5 font-sans text-[11px] leading-none text-text-muted lg:inline"
            >
                {shortcut}
            </kbd>
        </button>
    );
}

// NOTIF-B04, B07, ported from Enan's NotificationBell: how many lines are unread, and under it the
// newest of them, read from the server each time the bell is opened.
function NotificationBell() {
    const t = useTranslations('common.notifications');
    const loading = useTranslations('common')('loading');
    const { nav, notices } = usePage<SharedProps>().props;
    const count = useCount();
    const [open, setOpen] = useState(false);
    const unread = nav?.notifications ?? 0;

    function toggle(next: boolean) {
        setOpen(next);
        if (next) {
            router.reload({ only: ['notices', 'nav'] });
        }
    }

    function openNotice(notice: Notice) {
        setOpen(false);
        router.post(`/notifications/${notice.id}/read`);
    }

    return (
        <Popover open={open} onOpenChange={toggle}>
            <PopoverTrigger
                aria-label={t('unread', { count: unread })}
                className="relative inline-flex size-9 items-center justify-center rounded-full text-text-muted transition-colors outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Bell aria-hidden={true} className="size-[19px]" strokeWidth={1.75} />
                {unread > 0 && (
                    <span
                        key={unread}
                        aria-hidden={true}
                        className="count-tick absolute -end-0.5 -top-0.5 inline-flex h-4 min-w-4 items-center justify-center rounded-full bg-accent px-1 text-[10px] leading-4 font-medium text-on-accent tabular-nums"
                    >
                        {unread > 99 ? `${count(99)}+` : count(unread)}
                    </span>
                )}
            </PopoverTrigger>
            <PopoverContent align="end" className="w-96 p-1.5">
                <div className="flex items-center justify-between gap-2 px-2.5 pt-1 pb-1.5">
                    <p className="font-medium">{t('title')}</p>
                    {unread > 0 && (
                        <Link
                            href="/notifications/read-all"
                            method="post"
                            as="button"
                            only={['notices', 'nav']}
                            preserveScroll={true}
                            className="rounded-full px-2 py-1 text-xs text-text-muted transition-colors outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
                        >
                            {t('markAllRead')}
                        </Link>
                    )}
                </div>
                {!notices ? (
                    // NOTIF-B20: the newest lines' shape while they are read.
                    <Skeleton label={loading}>
                        <SkeletonRows count={3} mark={true} />
                    </Skeleton>
                ) : notices.length === 0 ? (
                    <div className="grid justify-items-center gap-2 px-4 py-8 text-center">
                        <span className="inline-flex size-10 items-center justify-center rounded-full bg-accent-soft text-accent">
                            <Bell aria-hidden={true} className="size-5" strokeWidth={1.75} />
                        </span>
                        <p className="text-sm text-text-muted">{t('empty')}</p>
                    </div>
                ) : (
                    <NotificationList notices={notices} className="max-h-[60vh] overflow-y-auto" onOpen={openNotice} />
                )}
                <div className="mt-1.5 border-t pt-1.5">
                    <Link
                        href="/notifications"
                        className="flex h-9 items-center justify-center gap-1.5 rounded-lg text-sm font-medium text-accent transition-colors outline-none hover:bg-accent-soft focus-visible:ring-3 focus-visible:ring-ring/50"
                        onClick={() => setOpen(false)}
                    >
                        {t('seeAll')}
                        <ArrowRight aria-hidden={true} className="size-4 rtl:rotate-180" />
                    </Link>
                </div>
            </PopoverContent>
        </Popover>
    );
}

const menuItem =
    'flex h-9 w-full items-center justify-start gap-2.5 rounded-full px-3 text-sm text-text-muted transition-colors outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// ACCT-B08, ported from Enan's AccountMenu and AccountPanel: the reader's mark opens their name and
// email, then Account, Administration for an administrator (ADMIN-B19), and Sign out.
function AccountMenu({ user }: { user: NonNullable<SharedProps['user']> }) {
    const t = useTranslations('common');
    const { locale } = usePage<SharedProps>().props;
    const { pending, choose } = useLanguageChoice();
    const [open, setOpen] = useState(false);

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger
                aria-label={user.update_available ? `${t('account')}, ${t('updateAvailable')}` : t('account')}
                className="relative inline-flex size-9 items-center justify-center rounded-full transition-colors outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Avatar name={user.name} size="sm" />
                {/* ADMIN-B58: a new release waits for Install now. */}
                {user.update_available && (
                    <span className="absolute end-0.5 top-0.5 size-2.5 rounded-full bg-accent ring-2 ring-bg" />
                )}
            </PopoverTrigger>
            <PopoverContent align="end" className="w-64 p-1.5">
                <div className="grid gap-0.5 border-b px-2.5 pt-1.5 pb-2.5 text-start">
                    <p className="truncate font-medium">
                        <bdi>{user.name}</bdi>
                    </p>
                    <p className="truncate text-xs text-text-muted" translate="no">
                        <bdi dir="ltr">{user.email}</bdi>
                    </p>
                </div>
                <div className="grid gap-0.5 py-1.5">
                    <Link href="/account" className={menuItem} onClick={() => setOpen(false)}>
                        <UserCog aria-hidden={true} className="size-4" />
                        {t('account')}
                    </Link>
                    {user.can_administer && (
                        <Link
                            href={user.update_available ? '/admin/updates' : '/admin'}
                            className={menuItem}
                            onClick={() => setOpen(false)}
                        >
                            <Settings aria-hidden={true} className="size-4" />
                            <span className="flex-1">{t('admin')}</span>
                            {user.update_available && (
                                <span className="size-2 shrink-0 rounded-full bg-accent" title={t('updateAvailable')} />
                            )}
                        </Link>
                    )}
                </div>
                <div className="flex items-center justify-between gap-2 border-y px-2.5 py-2">
                    <span className="text-xs font-light text-text-muted">{t('language')}</span>
                    <LanguageToggle
                        current={locale}
                        label={t('language')}
                        names={{ en: t('english'), ar: t('arabic') }}
                        pending={pending}
                        onChoose={choose}
                    />
                </div>
                <div className="grid gap-0.5 pt-1.5">
                    <Link
                        href="/logout"
                        method="delete"
                        as="button"
                        className={menuItem}
                        onClick={() => setOpen(false)}
                    >
                        <LogOut aria-hidden={true} className="size-4 rtl:rotate-180" />
                        {t('logout')}
                    </Link>
                </div>
            </PopoverContent>
        </Popover>
    );
}
