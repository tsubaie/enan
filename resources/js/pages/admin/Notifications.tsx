import { Head, Link } from '@inertiajs/react';
import { useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';

import { useSaveSetting } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

type Channel = 'in_app' | 'email';
export type Channels = Record<string, Record<Channel, boolean>>;

// NOTIF-B30: the kinds in the order the page lists them, as `notifications.channels` names them,
// each with the name of its label (a message key may not hold a dot).
export const kinds = {
    'task.assigned': 'taskAssigned',
    'task.due_today': 'taskDueToday',
    'task.overdue': 'taskOverdue',
    'task.snooze_ended': 'taskSnoozeEnded',
    'note.mentioned': 'noteMentioned',
    'comment.mentioned': 'commentMentioned',
    'kpi.off_target': 'kpiOffTarget',
    'kpi.reading_due': 'kpiReadingDue',
    'ai.model_retiring': 'aiModelRetiring',
    'ai.budget_warning': 'aiBudgetWarning',
    'ai.budget_reached': 'aiBudgetReached',
    'voice.ready': 'voiceReady',
} as const;

// A kind nobody has chosen for shows in the app and is not emailed.
const UNSAVED = { in_app: true, email: false };

// NOTIF-B31: for each kind, whether it shows in the app and whether it is emailed.
export default function Notifications({ settings, mail_ready }: { settings: Setting[]; mail_ready: boolean }) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();
    const setting = settingOf(settings, 'notifications.channels');
    const channels = setting.value as Channels;

    return (
        <>
            <Head title={t('notifications')} />
            <div className="grid max-w-3xl gap-2">
                {refusal}
                <RecordSection title={t('notificationChannels')}>
                    <p className="px-1 text-xs leading-relaxed text-text-muted">{t('notificationChannelsHelp')}</p>
                    {!mail_ready && (
                        <Link className="px-1 text-xs text-text-muted underline" href="/admin/mail">
                            {t('notificationsNeedMail')}
                        </Link>
                    )}
                    <ChannelTable
                        channels={channels}
                        disabled={pending}
                        onChange={(value) => save({ key: setting.key, value })}
                    />
                </RecordSection>
            </div>
        </>
    );
}

Notifications.layout = adminLayout;

export function ChannelTable({
    channels,
    disabled,
    onChange,
}: {
    channels: Channels;
    disabled: boolean;
    onChange: (channels: Channels) => void;
}) {
    const t = useTranslations('admin');
    const toggle = (kind: string, channel: Channel, on: boolean) =>
        // Every kind is sent: a choice saved before a kind existed does not name it, and would be refused.
        onChange({
            ...Object.fromEntries(Object.keys(kinds).map((each) => [each, channels[each] ?? UNSAVED])),
            [kind]: { ...(channels[kind] ?? UNSAVED), [channel]: on },
        });

    return (
        <table className={`${panel} w-full text-sm`}>
            <thead>
                <tr className="text-xs text-text-muted">
                    <th scope="col" className="px-4 py-2.5 text-start font-medium">
                        {t('notificationKind')}
                    </th>
                    <th scope="col" className="w-24 px-2 py-2.5 text-center font-medium">
                        {t('notificationInApp')}
                    </th>
                    <th scope="col" className="w-24 px-2 py-2.5 text-center font-medium">
                        {t('notificationEmail')}
                    </th>
                </tr>
            </thead>
            <tbody className="divide-y divide-text/[0.06]">
                {Object.entries(kinds).map(([kind, name]) => {
                    const label = t(`notificationKind_${name}`);

                    return (
                        <tr key={kind} className="transition-colors hover:bg-text/[0.02]">
                            <th scope="row" className="px-4 py-3 text-start font-medium text-text">
                                {label}
                            </th>
                            {(['in_app', 'email'] as const).map((channel) => (
                                <td key={channel} className="px-2 py-3">
                                    <span className="flex justify-center">
                                        <Checkbox
                                            aria-label={`${label}: ${t(channel === 'in_app' ? 'notificationInApp' : 'notificationEmail')}`}
                                            checked={(channels[kind] ?? UNSAVED)[channel]}
                                            disabled={disabled}
                                            onCheckedChange={(checked) => toggle(kind, channel, checked)}
                                        />
                                    </span>
                                </td>
                            ))}
                        </tr>
                    );
                })}
            </tbody>
        </table>
    );
}
