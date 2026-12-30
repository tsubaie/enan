import { Head, router, usePage } from '@inertiajs/react';
import { useEffect, useId, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Checkbox } from '@/components/Checkbox';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';
import { Tabs, TabsList, TabsPanel, TabsTab } from '@/components/Tabs';
import { adminLayout } from '@/layouts/AdminLayout';

import { SwitchRow } from './ai-parts';
import type { AiOverview } from './ai-types';
import { Job, Providers } from './AiModels';
import { AiPrivacy } from './AiPrivacy';
import { AiSearch } from './AiSearch';
import { AiSpending } from './AiSpending';
import { useSaveSetting, type Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

type Props = { settings: Setting[]; ai: AiOverview };

const ACCESS_MODES = ['everyone', 'admins', 'selected'] as const;
/** Each is the hash of its own link: the side menu's spending opens `#budget` (AI-B21). */
const TABS = ['models', 'search', 'budget', 'privacy'] as const;
type Tab = (typeof TABS)[number];

// AI-B01..B04: Administration -> AI control plane. Always reachable by admins even while AI is off.
export default function Ai({ settings, ai }: Props) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('ai')} />
            <div className="grid max-w-3xl gap-3">
                {refusal}
                <AiControlPlane settings={settings} ai={ai} save={save} disabled={pending} />
            </div>
        </>
    );
}

Ai.layout = adminLayout;

export function AiControlPlane({ settings, ai, save, disabled }: Props & { save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const { url } = usePage();
    const enabled = settingOf(settings, 'ai.enabled').value === true;
    const localOnly = settingOf(settings, 'ai.local_only').value === true;
    const failover = settingOf(settings, 'ai.failover_enabled').value === true;
    const [adding, setAdding] = useState(ai.connections.length === 0);
    const [tab, setTab] = useState<Tab>('models');

    useEffect(() => {
        const linked = TABS.find((each) => window.location.hash === `#${each}`);
        if (linked) setTab(linked);
    }, [url]);

    const show = (next: Tab) => {
        setTab(next);
        router.replace({ url: `/admin/ai#${next}`, preserveState: true, preserveScroll: true });
    };
    const job = (modality: 'text' | 'speech' | 'embedding') => (
        <Job
            modality={modality}
            ai={ai}
            localOnly={localOnly}
            failover={failover}
            addProvider={() => {
                setAdding(true);
                show('models');
            }}
        />
    );

    return (
        <div className="grid gap-5">
            <div className={panel}>
                <SwitchRow
                    label={t('aiEnabled')}
                    hint={t('aiEnabledHelp')}
                    checked={enabled}
                    disabled={disabled}
                    onChange={(value) => save({ key: 'ai.enabled', value })}
                />
                <Access settings={settings} members={ai.members} save={save} disabled={disabled} />
            </div>

            <Tabs value={tab} onValueChange={(next) => show(next as Tab)}>
                <TabsList aria-label={t('ai')}>
                    {TABS.map((each) => (
                        <TabsTab key={each} value={each}>
                            {t(`aiTab_${each}`)}
                        </TabsTab>
                    ))}
                </TabsList>

                <TabsPanel value="models" className="grid gap-5">
                    {ai.connections.length > 0 && (
                        <div className={panel}>
                            {job('text')}
                            {job('speech')}
                        </div>
                    )}
                    <Providers ai={ai} adding={adding} setAdding={setAdding} />
                </TabsPanel>

                <TabsPanel value="search">
                    <AiSearch settings={settings} ai={ai} save={save} disabled={disabled}>
                        {job('embedding')}
                    </AiSearch>
                </TabsPanel>

                <TabsPanel value="budget">
                    <AiSpending settings={settings} usage={ai.usage} save={save} disabled={disabled} />
                </TabsPanel>

                <TabsPanel value="privacy">
                    <AiPrivacy settings={settings} save={save} disabled={disabled} />
                </TabsPanel>
            </Tabs>
        </div>
    );
}

// AI-B14: who may use AI while it is on.
function Access({
    settings,
    members,
    save,
    disabled,
}: {
    settings: Setting[];
    members: AiOverview['members'];
    save: Save;
    disabled: boolean;
}) {
    const t = useTranslations('admin');
    const id = useId();
    const raw = settingOf(settings, 'ai.access').value;
    const mode = ACCESS_MODES.find((each) => each === raw) ?? 'everyone';
    const stored = settingOf(settings, 'ai.access_members').value;
    const chosen = members.filter((member) => Array.isArray(stored) && stored.includes(member.id)).map((m) => m.id);

    return (
        <div className="grid gap-3 px-4 py-4">
            <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
                <div className="grid gap-1">
                    <label htmlFor={id} className="text-nav font-medium text-text">
                        {t('aiAccess')}
                    </label>
                    <span className="text-sm text-text-muted">{t('aiAccessHint')}</span>
                </div>
                <div className="w-full sm:w-56">
                    <Select
                        value={mode}
                        disabled={disabled}
                        onValueChange={(value) => value && save({ key: 'ai.access', value })}
                    >
                        <SelectTrigger id={id}>
                            <SelectValue>{t(`aiAccess_${mode}`)}</SelectValue>
                        </SelectTrigger>
                        <SelectContent>
                            {ACCESS_MODES.map((each) => (
                                <SelectItem key={each} value={each}>
                                    {t(`aiAccess_${each}`)}
                                </SelectItem>
                            ))}
                        </SelectContent>
                    </Select>
                </div>
            </div>
            {mode === 'selected' && (
                <div role="group" aria-label={t('aiAccess_selected')} className="grid max-h-64 overflow-y-auto">
                    {members.length === 0 && <p className="text-sm text-text-muted">{t('aiAccessNoMembers')}</p>}
                    {members.map((member) => (
                        <label key={member.id} className="flex min-h-11 cursor-pointer items-center gap-3 text-sm">
                            <Checkbox
                                checked={chosen.includes(member.id)}
                                disabled={disabled}
                                onCheckedChange={(checked) =>
                                    save({
                                        key: 'ai.access_members',
                                        value: checked
                                            ? [...chosen, member.id]
                                            : chosen.filter((id) => id !== member.id),
                                    })
                                }
                            />
                            <span className="text-text">{member.name}</span>
                        </label>
                    ))}
                </div>
            )}
        </div>
    );
}
