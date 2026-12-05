import {
    DatabaseBackup,
    History,
    KeyRound,
    ListChecks,
    ListTodo,
    Mail,
    NotebookTabs,
    SlidersHorizontal,
    Target,
    Users,
    WandSparkles,
    type LucideIcon,
} from 'lucide-react';

export type AdminPage =
    | 'settings'
    | 'ai'
    | 'users'
    | 'signin'
    | 'mail'
    | 'tasks'
    | 'notes'
    | 'objectives'
    | 'backups'
    | 'jobs'
    | 'audit';
export type AdminGroup = 'groupWorkspace' | 'groupContent' | 'groupMaintenance';

// ADMIN-B40, ported from Enan's admin-sections: the one definition of Administration's pages and
// their groups. Updates is not here: this server has no updater (docs/features/admin.md).
export const adminSections: { group: AdminGroup; pages: { page: AdminPage; icon: LucideIcon }[] }[] = [
    {
        group: 'groupWorkspace',
        pages: [
            { page: 'settings', icon: SlidersHorizontal },
            { page: 'ai', icon: WandSparkles },
            { page: 'users', icon: Users },
            { page: 'signin', icon: KeyRound },
            { page: 'mail', icon: Mail },
        ],
    },
    {
        group: 'groupContent',
        pages: [
            { page: 'tasks', icon: ListTodo },
            { page: 'notes', icon: NotebookTabs },
            { page: 'objectives', icon: Target },
        ],
    },
    {
        group: 'groupMaintenance',
        pages: [
            { page: 'backups', icon: DatabaseBackup },
            { page: 'jobs', icon: ListChecks },
            { page: 'audit', icon: History },
        ],
    },
];

const adminPages = adminSections.flatMap((section) => section.pages.map((entry) => entry.page));

/** The Administration page a path shows, or `null` for the overview. */
export function adminPageOf(path: string): AdminPage | null {
    const segment = path.split('?')[0]?.split('/').filter(Boolean)[1];

    return adminPages.find((page) => page === segment) ?? null;
}
