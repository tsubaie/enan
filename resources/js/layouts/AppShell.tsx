import { Tooltip } from '@base-ui/react/tooltip';
import { Link, router, usePage, usePoll } from '@inertiajs/react';
import {
    ArrowRight,
    PanelLeftClose,
    PanelLeftOpen,
    Bell,
    ChevronDown,
    Ellipsis,
    House,
    Landmark,
    ListTodo,
    LogOut,
    type LucideIcon,
    Mic,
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
import { ToastHost, useNotice } from '@/components/Toast';
import { LanguageToggle } from '@/components/LanguageToggle';
import { Logo } from '@/components/Logo';
import { NotificationList, type Notice } from '@/components/NotificationList';
import { Skeleton, SkeletonRows } from '@/components/Skeleton';
import { cn } from '@/lib/cn';
import { intlLocale, useCount } from '@/lib/format';
import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import { useLanguageChoice } from '@/lib/useLanguageChoice';
import { useTokenExpired } from '@/lib/useTokenExpired';
import type { SharedProps } from '@/types/shared';

import { PageSkeleton, useArriving } from './PageSkeleton';
import { SearchPaletteProvider, useGlobalSearch } from './search-palette';
import { VoiceCaptureProvider, useVoiceCapture } from './voice-capture';

type Destination = {
    href: string;
    key: 'home' | 'tasks' | 'people' | 'notes' | 'committees' | 'kpis' | 'kpisShort' | 'voiceInbox';
    icon: LucideIcon;
};

const primary: Destination[] = [
    { href: '/', key: 'home', icon: House },
    { href: '/tasks', key: 'tasks', icon: ListTodo },
    { href: '/notes', key: 'notes', icon: NotebookPen },
    { href: '/kpis', key: 'kpisShort', icon: Target },
];

const secondary: Destination[] = [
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
                  <h1 className={cn('min-w-0 truncate text-nav font-semibold lg:text-lg', after && 'max-sm:sr-only')}>
                      {children}
                  </h1>
                  {after}
              </>,
              slot,
          )
        : null;
}

export function AppShell({ children }: { children: ReactNode }) {
    const { locale, dir, messages, numerals, user, ai_enabled, semantic_search_enabled } = usePage<SharedProps>().props;

    const [title, setTitle] = useState<HTMLElement | null>(null);
    const pagePoll = useRef<PollExtras | null>(null);

    useDocumentLanguage(locale, dir);
    useFreshCounts(pagePoll);

    return (
        <IntlProvider locale={intlLocale(locale, numerals)} messages={messages} timeZone="UTC">
            <SearchPaletteProvider
                enabled={user !== null}
                semanticEnabled={ai_enabled === true && semantic_search_enabled === true}
                userKey={user?.email ?? null}
            >
                <VoiceCaptureProvider
                    enabled={user !== null && ai_enabled === true}
                    userKey={user?.id ?? user?.email ?? null}
                >
                    <div className="flex h-dvh flex-col overflow-hidden bg-bg lg:flex-row">
                        <DesktopNavigation />
                        <div className="app-canvas flex min-h-0 min-w-0 flex-1 flex-col bg-surface overflow-hidden">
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
                </VoiceCaptureProvider>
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
            <SessionNotice />
            {children}
        </ToastHost>
    );
}

function SessionNotice() {
    const message = useTranslations('errors')('expired');
    const notice = useNotice();

    useTokenExpired(() => notice(message));

    return null;
}

function DesktopNavigation() {
    const t = useTranslations('common');
    const { url, props } = usePage<SharedProps>();
    const count = useCount();
    const path = url.split('?')[0] ?? '/';
    const [collapsed, setCollapsed] = useState(false);
    const Toggle = collapsed ? PanelLeftOpen : PanelLeftClose;
    const tasks = props.nav?.tasks ?? 0;
    const voicePending = props.nav?.voice ?? 0;
    const destinations: Destination[] = props.ai_enabled
        ? [...primary, ...secondary, { href: '/voice', key: 'voiceInbox', icon: Mic }]
        : [...primary, ...secondary];
    const label = t(collapsed ? 'expandNav' : 'collapseNav');

    return (
        <aside
            className={cn(
                'app-sidebar hidden shrink-0 flex-col gap-5 overflow-x-hidden overflow-y-auto border-e bg-bg p-3 motion-safe:transition-[width] motion-safe:duration-200 motion-safe:ease-out lg:flex',
                collapsed ? 'w-20' : 'w-56',
            )}
        >
            <div className={cn('flex items-center justify-between gap-2', collapsed && 'flex-col')}>
                <Link
                    href="/"
                    aria-label={t('brand')}
                    className="flex min-h-11 shrink-0 items-center gap-3 px-2 text-2xl font-semibold"
                >
                    <Logo className="size-8 text-accent" />
                    {!collapsed && t('brand')}
                </Link>
                <button
                    type="button"
                    aria-label={label}
                    title={label}
                    aria-expanded={!collapsed}
                    aria-controls="desktop-links"
                    onClick={() => setCollapsed(!collapsed)}
                    className="grid size-11 shrink-0 place-items-center rounded-xl text-text-muted transition-colors duration-150 hover:bg-surface-raised hover:text-text focus-visible:outline-accent"
                >
                    <Toggle className="size-5 rtl:rotate-180" aria-hidden />
                </button>
            </div>
            <nav id="desktop-links" className="grid grid-cols-1 gap-1.5">
                {destinations.map(({ href, key, icon: Icon }) => {
                    const current = isPathActive(path, href);
                    const name = t(key === 'kpisShort' ? 'kpis' : key);
                    const badge = key === 'tasks' ? tasks : key === 'voiceInbox' ? voicePending : 0;
                    const link = (
                        <Link
                            key={href}
                            href={href}
                            aria-current={current ? 'page' : undefined}
                            className={cn(
                                'group/nav relative flex min-h-12 items-center gap-3.5 rounded-xl px-3.5 text-nav font-medium text-text-muted transition-colors duration-150 hover:bg-[var(--nav-hover)] hover:text-text aria-[current=page]:bg-accent/10 aria-[current=page]:font-semibold aria-[current=page]:text-accent rtl:text-base',
                                collapsed && 'justify-center',
                            )}
                        >
                            <Icon
                                className="size-[21px] shrink-0 motion-safe:transition-transform motion-safe:duration-150 motion-safe:group-hover/nav:scale-105"
                                strokeWidth={1.8}
                                aria-hidden
                            />
                            <span className={collapsed ? 'sr-only' : 'min-w-0 flex-1 truncate'}>{name}</span>
                            {badge > 0 && (
                                <span className={collapsed ? 'absolute -end-1 -top-1 flex' : undefined}>
                                    <CountCircle
                                        current={current}
                                        className={cn(
                                            !current && 'bg-surface-raised',
                                            collapsed &&
                                                'h-4 min-w-4 bg-elevated px-1 text-[10px] leading-4 ring-1 ring-bg',
                                        )}
                                    >
                                        {count(badge)}
                                    </CountCircle>
                                </span>
                            )}
                        </Link>
                    );
                    if (!collapsed) return link;

                    return (
                        <Tooltip.Root key={href}>
                            <Tooltip.Trigger render={link} delay={250} />
                            <Tooltip.Portal>
                                <Tooltip.Positioner
                                    side={props.dir === 'rtl' ? 'left' : 'right'}
                                    sideOffset={10}
                                    className="z-50"
                                >
                                    <Tooltip.Popup
                                        role="tooltip"
                                        className="rounded-lg border bg-elevated px-3 py-1.5 text-sm font-medium text-text"
                                    >
                                        {name}
                                    </Tooltip.Popup>
                                </Tooltip.Positioner>
                            </Tooltip.Portal>
                        </Tooltip.Root>
                    );
                })}
            </nav>
        </aside>
    );
}

function MobileNav() {
    const t = useTranslations('common');
    const { url, props } = usePage<SharedProps>();
    const { locale, user } = props;
    const { pending, choose } = useLanguageChoice();
    const [moreOpen, setMoreOpen] = useState(false);
    const count = useCount();
    const unread = props.nav?.notifications ?? 0;
    const voicePending = props.nav?.voice ?? 0;
    const path = url.split('?')[0] ?? '/';
    const inOverflow =
        secondary.some(({ href }) => isPathActive(path, href)) ||
        (props.ai_enabled === true && isPathActive(path, '/voice')) ||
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
                {primary.map(({ href, key, icon: Icon }) => (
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
                        {user?.update_available && (
                            <span className="absolute -end-1 -top-0.5 size-2 rounded-full bg-accent">
                                <span className="sr-only">{t('updateAvailable')}</span>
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
                        {secondary.map(({ href, key, icon: Icon }) => (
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
                        {props.ai_enabled && (
                            <Link
                                href="/voice"
                                aria-current={isPathActive(path, '/voice') ? 'page' : undefined}
                                className={sheetLinkClass}
                                onClick={() => setMoreOpen(false)}
                            >
                                <Mic
                                    className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                                    strokeWidth={1.75}
                                    aria-hidden={true}
                                />
                                <span className="min-w-0 flex-1 truncate">{t('voiceInbox')}</span>
                                {voicePending > 0 && (
                                    <CountCircle key={voicePending}>{count(voicePending)}</CountCircle>
                                )}
                            </Link>
                        )}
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
    const { user } = usePage<SharedProps>().props;
    return (
        <header className="flex min-h-[calc(3.5rem+env(safe-area-inset-top))] shrink-0 items-center gap-1 border-b bg-surface/50 px-2 pt-[env(safe-area-inset-top)] sm:gap-3 sm:px-5 lg:min-h-15 lg:px-8">
            <Link
                href="/"
                aria-label={t('home')}
                className="grid size-11 shrink-0 place-items-center text-accent lg:hidden"
            >
                <Logo className="size-7" />
            </Link>
            <div ref={title} className="flex min-w-0 items-center gap-2 empty:hidden lg:me-5" />
            {user && (
                <>
                    <div className="ms-auto flex shrink-0 items-center gap-1 sm:gap-2">
                        <VoiceCaptureLauncher />
                        <SearchLauncher />
                        <NotificationBell />
                        <span aria-hidden className="mx-1 h-5 w-px bg-border" />
                        <AccountMenu user={user} />
                    </div>
                </>
            )}
        </header>
    );
}

function isMacPlatform() {
    return typeof navigator !== 'undefined' && /Mac|iPhone|iPad|iPod/i.test(navigator.platform);
}

// VOICE-B01, AI-B01: header microphone trigger shown only while workspace AI is enabled.
function VoiceCaptureLauncher() {
    const t = useTranslations('common');
    const voice = useVoiceCapture();

    if (!voice?.enabled) {
        return null;
    }

    return (
        <button
            type="button"
            aria-label={t('voiceCapture')}
            title={t('voiceCapture')}
            className="inline-flex size-11 shrink-0 items-center justify-center rounded-xl text-text-muted transition-colors duration-150 outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            onClick={() => voice.open()}
        >
            <Mic aria-hidden={true} className="size-[21px]" strokeWidth={1.8} />
        </button>
    );
}

// SEARCH-B11: a compact pill beside the bell (icon + label + shortcut hint on desktop, icon alone on
// mobile) — never a second text field above the entity list's own search bar.
function SearchLauncher() {
    const t = useTranslations('common');
    const search = useGlobalSearch();
    const shortcut = isMacPlatform() ? '⌘\u2060K' : 'Ctrl\u00a0K';

    return (
        <button
            type="button"
            aria-label={t('search')}
            aria-keyshortcuts="Meta+K Control+K"
            title={t('search')}
            className="press flex size-11 shrink-0 items-center justify-center gap-2.5 rounded-xl text-sm text-text-muted transition-colors duration-150 outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 lg:w-60 lg:border lg:border-border lg:bg-surface-raised/40 lg:ps-3.5 lg:pe-2.5 lg:hover:border-accent/30 lg:hover:bg-surface-raised"
            onClick={() => search?.open()}
        >
            <Search aria-hidden={true} className="size-5 shrink-0 lg:size-[17px]" strokeWidth={1.9} />
            <span className="hidden flex-1 text-start lg:inline">{t('search')}</span>
            <kbd
                translate="no"
                className="hidden rounded-md border border-border bg-surface/60 px-1.5 py-1 font-sans text-[11px] leading-none text-text-muted lg:inline"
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
                className="relative inline-flex size-11 shrink-0 items-center justify-center rounded-xl text-text-muted transition-colors duration-150 aria-expanded:bg-muted outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Bell aria-hidden={true} className="size-[22px]" strokeWidth={1.75} />
                {unread > 0 && (
                    <span
                        key={unread}
                        aria-hidden={true}
                        className="count-tick absolute end-0 top-0 inline-flex h-5 min-w-5 items-center justify-center rounded-full bg-accent px-1 text-xs leading-4 font-medium text-on-accent tabular-nums"
                    >
                        {unread > 99 ? `${count(99)}+` : count(unread)}
                    </span>
                )}
            </PopoverTrigger>
            <PopoverContent align="end" surface="elevated" className="header-popover w-96 rounded-2xl border p-2">
                <div className="flex items-center justify-between gap-2 border-b px-3 py-2.5">
                    <p className="text-base font-semibold">{t('title')}</p>
                    {unread > 0 && (
                        <Link
                            href="/notifications/read-all"
                            method="post"
                            as="button"
                            only={['notices', 'nav']}
                            preserveScroll={true}
                            className="min-h-9 rounded-lg px-2 text-sm text-accent transition-colors outline-none hover:bg-accent-soft focus-visible:ring-2 focus-visible:ring-accent"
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
                        className="flex h-11 items-center justify-center gap-1.5 rounded-lg text-sm font-medium text-accent transition-colors outline-none hover:bg-accent-soft focus-visible:ring-3 focus-visible:ring-ring/50"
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
    'flex min-h-11 w-full items-center justify-start gap-3 rounded-xl px-3 text-sm rtl:text-base text-text transition-colors outline-none hover:bg-accent-soft hover:text-accent focus-visible:bg-accent-soft focus-visible:text-accent focus-visible:ring-1 focus-visible:ring-inset focus-visible:ring-accent';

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
                aria-label={`${t('account')}, ${user.name}${user.update_available ? ', ' + t('updateAvailable') : ''}`}
                className="relative inline-flex min-h-11 min-w-11 shrink-0 items-center justify-center gap-2.5 rounded-xl sm:px-2.5 transition-colors duration-150 aria-expanded:bg-muted outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Avatar name={user.name} size="sm" />
                <bdi className="hidden max-w-44 truncate text-sm font-medium sm:block rtl:text-nav">{user.name}</bdi>
                <ChevronDown aria-hidden className="hidden size-4 text-text-muted sm:block" />
                {/* ADMIN-B58: a new release waits for Install now. */}
                {user.update_available && (
                    <span className="absolute end-0.5 top-0.5 size-2.5 rounded-full bg-accent ring-2 ring-bg" />
                )}
            </PopoverTrigger>
            <PopoverContent align="end" surface="elevated" className="header-popover w-72 rounded-2xl border p-2">
                <div className="flex items-center gap-3 border-b px-3 py-3 text-start">
                    <Avatar name={user.name} size="sm" />
                    <div className="grid min-w-0 gap-0.5">
                        <p className="truncate text-base font-semibold">
                            <bdi>{user.name}</bdi>
                        </p>
                        <p className="truncate text-xs text-text-muted" translate="no">
                            <bdi dir="ltr">{user.email}</bdi>
                        </p>
                    </div>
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
                    <span className="text-sm text-text-muted">{t('language')}</span>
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
