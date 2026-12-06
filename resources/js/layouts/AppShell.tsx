import { Link, router, usePage } from '@inertiajs/react';
import {
    House,
    Landmark,
    ListTodo,
    LogOut,
    type LucideIcon,
    NotebookPen,
    Settings,
    Target,
    UserCog,
    UsersRound,
} from 'lucide-react';
import { createContext, use, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { IntlProvider, useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { CountCircle } from '@/components/CountCircle';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/Popover';
import { ToastHost } from '@/components/Toast';
import { LanguageToggle } from '@/components/LanguageToggle';
import { Logo } from '@/components/Logo';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';
import { useDocumentLanguage } from '@/lib/useDocumentLanguage';
import { useLanguageChoice } from '@/lib/useLanguageChoice';
import type { SharedProps } from '@/types/shared';

// Ported from Enan's AppShell (ADR 0086): one persistent shell around every page. From 1024 px the
// menu and the page are two panels inset from the window; below it the page fills the screen under
// a header and over a floating bottom bar. Only the destinations that exist yet are listed.
type Destination = {
    href: string;
    key: 'home' | 'tasks' | 'people' | 'notes' | 'committees' | 'kpis';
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

// EP-B07: a page's title sits in the shell's header. The header owns the place and the page fills it.
const TitleSlot = createContext<HTMLElement | null>(null);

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
    const { locale, dir, messages } = usePage<SharedProps>().props;

    const [title, setTitle] = useState<HTMLElement | null>(null);

    useDocumentLanguage(locale, dir);

    return (
        <IntlProvider locale={locale} messages={messages} timeZone="UTC">
            <div className="flex h-dvh flex-col overflow-hidden bg-bg lg:grid lg:grid-cols-[240px_minmax(0,1fr)]">
                <Sidebar />
                <div className="app-canvas flex min-h-0 min-w-0 flex-1 flex-col bg-surface lg:m-2 lg:overflow-hidden lg:rounded-2xl lg:border">
                    <Header title={setTitle} />
                    <main
                        id="content"
                        className="min-h-0 min-w-0 flex-1 overflow-y-auto pb-[var(--mobile-nav-clear)] lg:pb-0"
                    >
                        <TitleSlot value={title}>
                            <Toasts>{children}</Toasts>
                        </TitleSlot>
                    </main>
                </div>
                <nav className="mobile-navigation fixed inset-x-3 bottom-[var(--mobile-nav-bottom)] z-30 flex gap-0.5 rounded-[28px] border p-1 lg:hidden">
                    <Destinations rail={false} />
                </nav>
            </div>
        </IntlProvider>
    );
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
                aria-current={path === href ? 'page' : undefined}
                className="group/nav flex h-11 items-center gap-3.5 rounded-xl px-3 text-sm font-light text-text-muted transition-colors duration-150 hover:bg-[var(--nav-hover)] hover:text-text aria-[current=page]:bg-[var(--nav-selected)] aria-[current=page]:font-normal aria-[current=page]:text-text rtl:text-nav"
            >
                <Icon
                    className="size-[19px] shrink-0 group-aria-[current=page]/nav:text-accent"
                    strokeWidth={1.75}
                    aria-hidden={true}
                />
                <span className={cn('min-w-0 truncate', rail && 'flex-1')}>{t(key)}</span>
                {rail && waiting > 0 && (
                    <CountCircle key={waiting} current={path === href}>
                        {count(waiting)}
                    </CountCircle>
                )}
            </Link>
        );
    });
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
                <LanguageToggle
                    current={locale}
                    label={t('language')}
                    names={{ en: t('english'), ar: t('arabic') }}
                    pending={pending}
                    onChoose={choose}
                />
                {user && <AccountMenu user={user} />}
            </div>
        </header>
    );
}

const menuItem =
    'flex h-9 w-full items-center justify-start gap-2.5 rounded-full px-3 text-sm text-text-muted transition-colors outline-none hover:bg-muted hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50';

// ACCT-B08, ported from Enan's AccountMenu and AccountPanel: the reader's mark opens their name and
// email, then Account, Administration for an administrator (ADMIN-B19), and Sign out.
function AccountMenu({ user }: { user: NonNullable<SharedProps['user']> }) {
    const t = useTranslations('common');
    const [open, setOpen] = useState(false);

    return (
        <Popover open={open} onOpenChange={setOpen}>
            <PopoverTrigger
                aria-label={t('account')}
                className="inline-flex size-9 items-center justify-center rounded-full transition-colors outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/50"
            >
                <Avatar name={user.name} size="sm" />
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
                <div className="grid gap-0.5 pt-1.5">
                    <Link href="/account" className={menuItem} onClick={() => setOpen(false)}>
                        <UserCog aria-hidden={true} className="size-4" />
                        {t('account')}
                    </Link>
                    {user.is_admin && (
                        <Link href="/admin" className={menuItem} onClick={() => setOpen(false)}>
                            <Settings aria-hidden={true} className="size-4" />
                            {t('admin')}
                        </Link>
                    )}
                    <button type="button" className={menuItem} onClick={() => router.delete('/logout')}>
                        <LogOut aria-hidden={true} className="size-4 rtl:rotate-180" />
                        {t('logout')}
                    </button>
                </div>
            </PopoverContent>
        </Popover>
    );
}
