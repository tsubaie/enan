import { Head, Link } from '@inertiajs/react';
import { MessageSquareText, Phone } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { AssistantAvatar } from '@/components/assistant/AssistantAvatar';
import { Tabs, TabsList, TabsPanel, TabsTab } from '@/components/Tabs';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { AboutMe } from './AboutMe';
import { AssistantCapability, type FeatureBudgetUsage } from './AssistantCapability';
import { AssistantIdentity, faceOf, nameOf } from './AssistantIdentity';
import { CallModel, type CallVoice } from './CallModel';
import { useSaveSetting } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

type AssistantUsage = {
    assistant_chat: FeatureBudgetUsage;
    assistant_call: FeatureBudgetUsage;
};

type Props = {
    settings: Setting[];
    /** The signed-in administrator's own, unlike everything else here. */
    about_me?: string | null;
    my_name?: string;
    /** The most one reply can cost, set aside before it starts. */
    reply_cost_micros?: number | null;
    /** ASST-C01: whether the chosen model's service can be called, and which services can. */
    calls_ready?: boolean;
    call_providers?: string[];
    /** ASST-C11: the voices of the chosen model. */
    call_voices?: CallVoice[];
    ai: {
        usage: AssistantUsage;
    };
};

/** ASST-B03: what the Assistant can do and what that may cost, who it is, and who is asking. */
export default function Assistant({
    settings,
    about_me,
    my_name = '',
    reply_cost_micros,
    calls_ready = false,
    call_providers = [],
    call_voices = [],
    ai,
}: Props) {
    const t = useTranslations('admin');
    const a = useTranslations('assistant');
    const c = useTranslations('common');
    const { save, pending, refusal } = useSaveSetting();

    const isOn = (key: string) => settingOf(settings, key).value === true;
    const aiEnabled = isOn('ai.enabled');
    const chatEnabled = isOn('ai.assistant_chat_enabled');
    const callEnabled = isOn('ai.assistant_call_enabled');
    const localOnly = isOn('ai.local_only');

    const connect = (
        <Link href="/admin/ai" className="font-medium text-accent underline underline-offset-4">
            {t('aiAssistantCallConnect')}
        </Link>
    );
    const callNotice = localOnly ? (
        t('aiAssistantCallLocalOnly')
    ) : !calls_ready ? (
        <>
            {t(call_providers.length > 0 ? 'aiAssistantCallNeedsModel' : 'aiAssistantCallNeedsVoice')} {connect}
        </>
    ) : callEnabled && !chatEnabled ? (
        t('aiAssistantCallNeedsChat')
    ) : null;

    return (
        <>
            <Head title={t('assistant')} />
            <div className="grid w-full max-w-3xl gap-5">
                {refusal}

                {!aiEnabled && (
                    <div
                        role="status"
                        className="flex flex-wrap items-center justify-between gap-3 rounded-2xl border border-warning/35 bg-warning/10 px-4 py-3 text-sm text-text"
                    >
                        <span>{t('aiAssistantRequiresAi')}</span>
                        <Link href="/admin/ai" className="font-medium text-accent underline-offset-4 hover:underline">
                            {t('assistantOpenAiSettings')}
                        </Link>
                    </div>
                )}

                <div className="flex items-center gap-4 px-1">
                    <AssistantAvatar variant={faceOf(settings)} size="lg" />
                    <div className="grid min-w-0 gap-1">
                        <p className="truncate text-lg font-semibold">
                            <bdi>{nameOf(settings) || c('assistant')}</bdi>
                        </p>
                        <ul className="flex flex-wrap gap-x-4 gap-y-1 text-sm text-text-muted">
                            <Status on={aiEnabled && chatEnabled} label={t('aiAssistantChatToggle')} />
                            <Status
                                on={aiEnabled && callEnabled}
                                blocked={callNotice !== null}
                                label={t('aiAssistantCallToggle')}
                            />
                        </ul>
                    </div>
                </div>

                <Tabs defaultValue="abilities">
                    <TabsList aria-label={t('assistant')}>
                        <TabsTab value="abilities">{t('assistantTabAbilities')}</TabsTab>
                        <TabsTab value="identity">{t('assistantTabIdentity')}</TabsTab>
                        <TabsTab value="me">{a('aboutMe')}</TabsTab>
                    </TabsList>

                    <TabsPanel value="abilities" className="grid gap-4">
                        <AssistantCapability
                            feature="chat"
                            icon={<MessageSquareText />}
                            label={t('aiAssistantChatToggle')}
                            hint={t('aiAssistantChatHelp')}
                            checked={chatEnabled}
                            capLabel={t('aiAssistantChatCapLabel')}
                            usage={ai.usage.assistant_chat}
                            replyCost={reply_cost_micros ?? 0}
                            save={save}
                            disabled={pending}
                        />
                        <AssistantCapability
                            feature="call"
                            icon={<Phone />}
                            label={t('aiAssistantCallToggle')}
                            hint={t('aiAssistantCallHelp')}
                            notice={callNotice}
                            checked={callEnabled}
                            // One that is on can always be switched off.
                            locked={!calls_ready && !callEnabled}
                            capLabel={t('aiAssistantCallCapLabel')}
                            usage={ai.usage.assistant_call}
                            save={save}
                            disabled={pending}
                        >
                            {/* Another model may be what lets them be switched on. */}
                            {(callEnabled || !calls_ready) && call_providers.length > 0 && !localOnly && (
                                <CallModel
                                    // Another model has other voices.
                                    key={String(settingOf(settings, 'ai.assistant_call_model').value)}
                                    settings={settings}
                                    connected={call_providers}
                                    voices={call_voices}
                                    save={save}
                                    disabled={pending}
                                />
                            )}
                        </AssistantCapability>
                    </TabsPanel>

                    <TabsPanel value="identity">
                        <AssistantIdentity settings={settings} save={save} disabled={pending} />
                    </TabsPanel>

                    <TabsPanel value="me">
                        <div className={panel}>
                            <div className="grid gap-3 p-4">
                                <p className="text-sm text-text-muted">{a('aboutMeOwn')}</p>
                                <AboutMe saved={about_me ?? ''} name={my_name} />
                            </div>
                        </div>
                    </TabsPanel>
                </Tabs>
            </div>
        </>
    );
}

function Status({ on, blocked = false, label }: { on: boolean; blocked?: boolean; label: string }) {
    const t = useTranslations('admin');
    const state = !on ? 'Off' : blocked ? 'Blocked' : 'On';

    return (
        <li className="flex items-center gap-1.5">
            <span
                aria-hidden={true}
                className={cn(
                    'size-2 rounded-full',
                    { On: 'bg-chart-good', Off: 'bg-text/25', Blocked: 'bg-warning' }[state],
                )}
            />
            {t(`assistantStatus${state}`, { feature: label })}
        </li>
    );
}

Assistant.layout = adminLayout;
