import {
    Archive,
    ArchiveRestore,
    ChevronDown,
    ChevronLeft,
    History,
    Pencil,
    RotateCcw,
    SquarePen,
    Trash2,
    type LucideIcon,
} from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Menu, MenuContent, MenuItem, MenuTrigger } from '@/components/Menu';
import type { ThreadDetail } from '@/components/assistant/types';

type Props = {
    title: string;
    /** The stored chat on screen; a new or a temporary one has no actions. */
    thread: ThreadDetail | null;
    /** Something was asked, so there is a chat to leave for a new one. */
    started: boolean;
    onBack: () => void;
    onConversations: () => void;
    onNew: () => void;
    onRename: (thread: ThreadDetail) => void;
    onToggleArchive: (thread: ThreadDetail) => void;
    onTrash: (thread: ThreadDetail) => void;
    onRestore: (thread: ThreadDetail) => void;
    onForceDelete: (thread: ThreadDetail) => void;
};

/** ASST-B20: a phone's chat fills the screen, and this bar is all that stands over it. */
export function PhoneHeader({
    title,
    thread,
    started,
    onBack,
    onConversations,
    onNew,
    onRename,
    onToggleArchive,
    onTrash,
    onRestore,
    onForceDelete,
}: Props) {
    const t = useTranslations('assistant');
    const c = useTranslations('common');
    const badge = thread?.deleted_at ? t('trashedBadge') : thread?.archived_at ? t('archivedBadge') : null;
    const heading = <bdi className="min-w-0 truncate">{title}</bdi>;

    return (
        <header className="grid shrink-0 grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-1 px-4 pt-[calc(env(safe-area-inset-top,0px)+0.5rem)] pb-2 lg:hidden">
            <RoundButton icon={ChevronLeft} label={c('back')} onClick={onBack} turns={true} />
            <div className="grid min-w-0 justify-items-center">
                <h1 className="flex max-w-full min-w-0 text-base font-semibold">
                    {thread ? (
                        <Menu>
                            <MenuTrigger
                                aria-label={t('conversationOptions', { title })}
                                className="flex min-h-11 max-w-full min-w-0 cursor-pointer items-center gap-1 rounded-xl px-2 outline-none focus-visible:ring-2 focus-visible:ring-accent"
                            >
                                {heading}
                                <ChevronDown className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
                            </MenuTrigger>
                            <MenuContent align="center">
                                {thread.deleted_at ? (
                                    <>
                                        <MenuItem onClick={() => onRestore(thread)}>
                                            <RotateCcw aria-hidden={true} />
                                            {t('restore')}
                                        </MenuItem>
                                        <MenuItem tone="danger" onClick={() => onForceDelete(thread)}>
                                            <Trash2 aria-hidden={true} />
                                            {t('deleteForever')}
                                        </MenuItem>
                                    </>
                                ) : (
                                    <>
                                        <MenuItem onClick={() => onRename(thread)}>
                                            <Pencil aria-hidden={true} />
                                            {t('rename')}
                                        </MenuItem>
                                        <MenuItem onClick={() => onToggleArchive(thread)}>
                                            {thread.archived_at ? (
                                                <ArchiveRestore aria-hidden={true} />
                                            ) : (
                                                <Archive aria-hidden={true} />
                                            )}
                                            {t(thread.archived_at ? 'unarchive' : 'archive')}
                                        </MenuItem>
                                        <MenuItem tone="danger" onClick={() => onTrash(thread)}>
                                            <Trash2 aria-hidden={true} />
                                            {t('moveToTrash')}
                                        </MenuItem>
                                    </>
                                )}
                            </MenuContent>
                        </Menu>
                    ) : (
                        heading
                    )}
                </h1>
                {badge && <span className="-mt-2 text-xs text-text-muted">{badge}</span>}
            </div>
            <div className="flex justify-end gap-1">
                {started && <RoundButton icon={SquarePen} label={t('newConversation')} onClick={onNew} />}
                <RoundButton icon={History} label={t('conversations')} onClick={onConversations} />
            </div>
        </header>
    );
}

function RoundButton({
    icon: Icon,
    label,
    onClick,
    turns = false,
}: {
    icon: LucideIcon;
    label: string;
    onClick: () => void;
    /** It points somewhere, so it turns with the reading direction. */
    turns?: boolean;
}) {
    return (
        <button
            type="button"
            aria-label={label}
            onClick={onClick}
            className="press-wash grid size-11 shrink-0 cursor-pointer place-items-center rounded-full border border-border/60 bg-text/[0.05] text-text outline-none focus-visible:ring-2 focus-visible:ring-accent"
        >
            <Icon className={turns ? 'size-5 text-accent rtl:rotate-180' : 'size-5'} strokeWidth={1.75} aria-hidden />
        </button>
    );
}
