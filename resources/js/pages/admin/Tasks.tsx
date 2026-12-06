import { Head } from '@inertiajs/react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { adminLayout } from '@/layouts/AdminLayout';

import { SettingRowFrame, useSaveSetting } from './setting-controls';
import { settingOf, type Setting } from './types';

const AUTO = 'auto';
// Every view but the trash can be the one Tasks opens on.
const views = ['all', 'today', 'overdue', 'upcoming', 'next', 'waiting', 'inbox', 'someday', 'completed'] as const;

// ADMIN-B66, ported from Enan's TaskSettings: the view Tasks opens on.
export default function Tasks({ settings }: { settings: Setting[] }) {
    const t = useTranslations('admin');
    const tasks = useTranslations('tasks');
    const { save, refusal } = useSaveSetting();
    const setting = settingOf(settings, 'tasks.default_view');

    return (
        <>
            <Head title={t('tasks')} />
            <div className="grid max-w-3xl gap-2">
                {refusal}
                <RecordSection title={t('settingsTasks')}>
                    <PropertySheet>
                        <SettingRowFrame label={t('settingsDefaultView')} setting={setting} save={save}>
                            <ChoiceSelect
                                label={t('settingsDefaultView')}
                                value={typeof setting.value === 'string' ? setting.value : AUTO}
                                items={[
                                    // None chosen: today's tasks when something is due, else the next ones.
                                    {
                                        value: AUTO,
                                        text: t('settingsDefaultViewAuto'),
                                        label: t('settingsDefaultViewAuto'),
                                    },
                                    ...views.map((view) => ({ value: view, text: tasks(view), label: tasks(view) })),
                                ]}
                                onChange={(value) => save({ key: setting.key, value: value === AUTO ? null : value })}
                            />
                        </SettingRowFrame>
                    </PropertySheet>
                </RecordSection>
            </div>
        </>
    );
}

Tasks.layout = adminLayout;
