import type { AbstractIntlMessages } from 'use-intl';

import type { Language } from '@/components/LanguageToggle';
import type { Notice } from '@/components/NotificationList';

/** The props HandleInertiaRequests::share sends with every page. */
export type SharedProps = {
    name: string;
    status: string | null;
    user: { name: string; email: string; is_admin: boolean; update_available?: boolean } | null;
    /** ACCT-B04: the member's theme, dark until they choose. */
    theme: 'dark' | 'light';
    /** ADMIN-B42: the workspace's wallpaper. */
    wallpaper: string;
    /** ADMIN-B07 / ACCT-B04: whether numbers render as Western (123) or Arabic-Indic (١٢٣). */
    numerals?: 'western' | 'arabic';
    locale: Language;
    dir: 'ltr' | 'rtl';
    messages: AbstractIntlMessages;
    /** TASKS-B17: what the sidebar says beside its destinations; absent for a guest. */
    nav?: { tasks: number; notifications: number } | null;
    /** NOTIF-B07: the bell's lines, sent only when the bell asks for them. */
    notices?: Notice[] | null;
};
