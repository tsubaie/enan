import type { AbstractIntlMessages } from 'use-intl';

import type { Language } from '@/components/LanguageToggle';
import type { Notice } from '@/components/NotificationList';

/** AI-B21: this month's AI spending against its limit, sent to administrators while AI is on. */
export type AiBudget = {
    used_micros: number;
    limit_micros: number | null;
    approaching_limit: boolean;
    limit_reached: boolean;
};

export type AssistantAvatarVariant = 'classic' | 'visor' | 'arch' | 'bubble';

/** The props HandleInertiaRequests::share sends with every page. */
export type SharedProps = {
    name: string;
    user: { id?: string; name: string; email: string; can_administer: boolean; update_available?: boolean } | null;
    /** ACCT-B04: the member's theme, dark until they choose. */
    theme: 'dark' | 'light';
    /** ADMIN-B42: the workspace's wallpaper. */
    wallpaper: string;
    /** ADMIN-B80: the dark theme's colours, Modern's highlight, and how strong its glow is, in percent. */
    palette: 'graphite' | 'classic';
    accent: string;
    glow: number;
    /** AI-B01: workspace AI master toggle; member AI/voice UI stays hidden while false. */
    ai_enabled?: boolean;
    /** AI-B15, SEARCH-B14: true when both AI and semantic search are active for this member. */
    semantic_search_enabled?: boolean;
    /** ASST-B03: true when AI and Assistant Text Chat are active for this member. */
    assistant_chat_enabled?: boolean;
    /** ASST-B16: false once the member put the floating button away. */
    assistant_button?: boolean;
    /** ASST-C03: false once the member hid a voice call's captions. */
    assistant_captions?: boolean;
    /** Workspace-configured avatar style for the Executive Assistant. */
    assistant_avatar?: AssistantAvatarVariant;
    /** Optional workspace-configured display name for the Executive Assistant. */
    assistant_name?: string | null;
    /** ADMIN-B07 / ACCT-B04: whether numbers render as Western (123) or Arabic-Indic (١٢٣). */
    numerals?: 'western' | 'arabic';
    locale: Language;
    dir: 'ltr' | 'rtl';
    messages: AbstractIntlMessages;
    /** TASKS-B17, KPIS-B34, VOICE-B09: what the sidebar says beside its destinations; absent for a guest. */
    nav?: {
        overdue: number;
        kpis: number;
        notifications: number;
        voice?: number;
        ai_budget?: AiBudget | null;
    } | null;
    /** NOTIF-B07: the bell's lines, sent only when the bell asks for them. */
    notices?: Notice[] | null;
};
