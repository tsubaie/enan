import { Link, usePage } from '@inertiajs/react';
import { ChevronDown, LayoutGrid, type LucideIcon } from 'lucide-react';
import { useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Dialog, DialogContent, DialogTitle } from '@/components/Dialog';
import { cn } from '@/lib/cn';

import { adminPageOf, adminSections, type AdminPage } from './admin-sections';
import { AppShell } from './AppShell';

// ADMIN-B40, ported from Enan's AdminLayout: from lg the grouped list stands beside the page as the
// same glass rail a list page uses; below lg a compact section picker opens the same grouped list in a sheet.
export function AdminLayout({ children }: { children: ReactNode }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const current = adminPageOf(usePage().url);

    return (
        <div className="admin-page px-5 py-6 lg:flex lg:h-full lg:min-h-0 lg:gap-6 lg:p-0 lg:ps-6">
            <AdminNav current={current} />
            {/* The page scrolls on its own from lg, so it is a named region that takes focus. */}
            <section
                tabIndex={0}
                aria-label={current ? t(current) : c('admin')}
                className="min-w-0 rounded-2xl outline-none focus-visible:ring-3 focus-visible:ring-ring/50 lg:flex-1 lg:overflow-y-auto lg:py-8 lg:pe-8"
            >
                <MobileAdminNav current={current} />
                <h1 className="mb-6 font-display text-title leading-snug font-semibold">
                    {current ? t(current) : c('admin')}
                </h1>
                {children}
            </section>
        </div>
    );
}

/** The layout of every Administration page: the shell, then the grouped list beside the page. */
export const adminLayout = (page: ReactNode) => (
    <AppShell>
        <AdminLayout>{page}</AdminLayout>
    </AppShell>
);

function MobileAdminNav({ current }: { current: AdminPage | null }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const [open, setOpen] = useState(false);
    const activeItem = current
        ? adminSections.flatMap((section) => section.pages).find((item) => item.page === current)
        : null;
    const CurrentIcon = activeItem?.icon ?? LayoutGrid;

    return (
        <div className="mb-4 lg:hidden">
            <button
                type="button"
                aria-expanded={open}
                onClick={() => setOpen(true)}
                className="press-wash entity-glass glass-static flex h-11 w-full items-center justify-between gap-2.5 rounded-2xl border border-border/60 bg-bg/50 px-3.5 text-sm font-medium text-text transition-colors hover:bg-text/[0.04]"
            >
                <span className="flex min-w-0 items-center gap-2.5">
                    <CurrentIcon className="size-4 shrink-0 text-accent" strokeWidth={1.75} aria-hidden={true} />
                    <span className="truncate">{current ? t(current) : t('overview')}</span>
                </span>
                <ChevronDown className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
            </button>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent sheet={true} closeLabel={c('close')} className="max-h-[82dvh] overflow-y-auto">
                    <DialogTitle>{c('admin')}</DialogTitle>
                    <AdminNavList current={current} onNavigate={() => setOpen(false)} />
                </DialogContent>
            </Dialog>
        </div>
    );
}

function AdminNav({ current }: { current: AdminPage | null }) {
    const c = useTranslations('common');

    return (
        <nav
            aria-label={c('admin')}
            className="entity-rail my-4 hidden w-[216px] shrink-0 overflow-y-auto rounded-2xl border border-border/60 bg-bg/50 p-2 lg:block"
        >
            <AdminNavList current={current} />
        </nav>
    );
}

function AdminNavList({ current, onNavigate }: { current: AdminPage | null; onNavigate?: () => void }) {
    const t = useTranslations('admin');

    return (
        <div>
            <div className="grid">
                <NavLink href="/admin" active={current === null} icon={LayoutGrid} onClick={onNavigate}>
                    {t('overview')}
                </NavLink>
            </div>
            <div>
                {adminSections.map((section) => (
                    <div key={section.group} className="mt-2.5 border-t border-border/50 pt-3">
                        <h2
                            id={`admin-nav-${section.group}`}
                            className="mb-1 px-3 text-[11px] font-medium text-text-muted/60"
                        >
                            {t(section.group)}
                        </h2>
                        <ul aria-labelledby={`admin-nav-${section.group}`} className="grid gap-0.5">
                            {section.pages.map(({ page, icon }) => (
                                <li key={page}>
                                    <NavLink
                                        href={`/admin/${page}`}
                                        active={current === page}
                                        icon={icon}
                                        onClick={onNavigate}
                                    >
                                        {t(page)}
                                    </NavLink>
                                </li>
                            ))}
                        </ul>
                    </div>
                ))}
            </div>
        </div>
    );
}

function NavLink({
    href,
    active,
    icon: Icon,
    children,
    onClick,
}: {
    href: string;
    active: boolean;
    icon: LucideIcon;
    children: ReactNode;
    onClick?: () => void;
}) {
    return (
        <Link
            href={href}
            aria-current={active ? 'page' : undefined}
            onClick={onClick}
            className={cn(
                'flex h-9 w-full items-center justify-start gap-2.5 rounded-lg border border-transparent px-3 text-meta font-light whitespace-nowrap text-text-muted transition-colors outline-none hover:bg-[var(--nav-hover)] hover:text-text focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 rtl:text-sm',
                active && 'bg-[var(--nav-selected)] text-text hover:bg-[var(--nav-selected)]',
            )}
        >
            <Icon className={cn('size-4 shrink-0', active && 'text-accent')} strokeWidth={1.75} aria-hidden={true} />
            <span className="min-w-0 flex-1 truncate text-start">{children}</span>
        </Link>
    );
}
