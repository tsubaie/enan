import { Link, usePage } from '@inertiajs/react';
import { ChevronLeft, LayoutGrid, type LucideIcon } from 'lucide-react';
import type { ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { adminPageOf, adminSections, type AdminPage } from './admin-sections';
import { AppShell } from './AppShell';

// ADMIN-B40, ported from Enan's AdminLayout: from lg the grouped list stands beside the page as the
// same glass rail a list page uses; below lg there is no list, only one link back to the overview.
export function AdminLayout({ children }: { children: ReactNode }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const current = adminPageOf(usePage().url);

    return (
        <div className="admin-page px-5 py-8 lg:flex lg:h-full lg:min-h-0 lg:gap-6 lg:p-0 lg:ps-6">
            <AdminNav current={current} />
            {/* The page scrolls on its own from lg, so it is a named region that takes focus. */}
            <section
                tabIndex={0}
                aria-label={current ? t(current) : c('admin')}
                className="min-w-0 rounded-2xl outline-none focus-visible:ring-3 focus-visible:ring-ring/50 lg:flex-1 lg:overflow-y-auto lg:py-8 lg:pe-8"
            >
                {current && (
                    <Link
                        href="/admin"
                        className="-ms-2 mb-2 inline-flex min-h-11 items-center gap-1 rounded-lg px-2 text-sm text-text-muted hover:text-text lg:hidden"
                    >
                        <ChevronLeft className="size-4 rtl:rotate-180" aria-hidden={true} />
                        {c('admin')}
                    </Link>
                )}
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

function AdminNav({ current }: { current: AdminPage | null }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');

    return (
        <nav
            aria-label={c('admin')}
            className="entity-rail my-4 hidden w-[216px] shrink-0 overflow-y-auto rounded-2xl border border-border/60 bg-bg/50 p-2 lg:block"
        >
            <div className="grid">
                <NavLink href="/admin" active={current === null} icon={LayoutGrid}>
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
                                    <NavLink href={`/admin/${page}`} active={current === page} icon={icon}>
                                        {t(page)}
                                    </NavLink>
                                </li>
                            ))}
                        </ul>
                    </div>
                ))}
            </div>
        </nav>
    );
}

function NavLink({
    href,
    active,
    icon: Icon,
    children,
}: {
    href: string;
    active: boolean;
    icon: LucideIcon;
    children: ReactNode;
}) {
    return (
        <Link
            href={href}
            aria-current={active ? 'page' : undefined}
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
