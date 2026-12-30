import {
    Bell,
    Bot,
    DatabaseBackup,
    History,
    KeyRound,
    ListChecks,
    ListTodo,
    Mail,
    RefreshCw,
    NotebookTabs,
    Plug,
    SlidersHorizontal,
    Sparkles,
    Target,
    Users,
    type LucideIcon,
} from 'lucide-react';

export type AdminPage =
    | 'settings'
    | 'users'
    | 'signin'
    | 'mail'
    | 'notifications'
    | 'connector'
    | 'ai'
    | 'assistant'
    | 'tasks'
    | 'notes'
    | 'objectives'
    | 'backups'
    | 'jobs'
    | 'updates'
    | 'audit';
export type AdminGroup = 'groupWorkspace' | 'groupContent' | 'groupMaintenance';

// ADMIN-B40, ported from Enan's admin-sections: the one definition of Administration's pages and
// their groups.
export const adminSections: { group: AdminGroup; pages: { page: AdminPage; icon: LucideIcon }[] }[] = [
    {
        group: 'groupWorkspace',
        pages: [
            { page: 'settings', icon: SlidersHorizontal },
            { page: 'users', icon: Users },
            { page: 'signin', icon: KeyRound },
            { page: 'mail', icon: Mail },
            { page: 'notifications', icon: Bell },
            { page: 'connector', icon: Plug },
            { page: 'ai', icon: Sparkles },
            { page: 'assistant', icon: Bot },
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
            { page: 'updates', icon: RefreshCw },
            { page: 'jobs', icon: ListChecks },
            { page: 'audit', icon: History },
        ],
    },
];

const adminPages = adminSections.flatMap((section) => section.pages.map((entry) => entry.page));

/** The Administration page a path shows, or `null` for the overview. */
export function adminPageOf(path: string): AdminPage | null {
    const segment = path.split(/[?#]/)[0]?.split('/').filter(Boolean)[1];

    return adminPages.find((page) => page === segment) ?? null;
}
