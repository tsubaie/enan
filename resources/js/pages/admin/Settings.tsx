import { Head, Link } from '@inertiajs/react';
import { ArrowUpRight } from 'lucide-react';
import { useId, useMemo } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { Segmented } from '@/components/Segmented';
import { adminLayout } from '@/layouts/AdminLayout';

import {
    AccentSetting,
    GlowSetting,
    NumberSetting,
    SettingRowFrame,
    TextSetting,
    useSaveSetting,
    type Save,
} from './setting-controls';
import { chipLink, settingOf, type Setting } from './types';

type Person = { id: string; full_name: string };
type Props = { settings: Setting[]; people: Person[] };

const NONE = 'none';

export default function Settings({ settings, people }: Props) {
    const t = useTranslations('admin');
    const { save, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('settings')} />
            <div className="grid w-full gap-2">
                <p className="text-nav font-normal text-text-muted">{t('settingsDescription')}</p>
                {refusal}
                <WorkspaceSection settings={settings} people={people} save={save} />
                <AppearanceSection settings={settings} save={save} />
                <RetentionSection settings={settings} save={save} />
                <p className="mt-8 flex flex-wrap items-center gap-x-2.5 gap-y-2 text-sm text-text-muted">
                    {t('settingsElsewhere')}
                    {(['tasks', 'objectives', 'notes'] as const).map((page) => (
                        <Link key={page} href={`/admin/${page}`} className={chipLink}>
                            {t(page)}
                            <ArrowUpRight aria-hidden={true} className="size-4 rtl:-scale-x-100" />
                        </Link>
                    ))}
                </p>
            </div>
        </>
    );
}

Settings.layout = adminLayout;

type Section = { settings: Setting[]; save: Save };

function timezoneOffset(zone: string, now: Date): string {
    if (zone === 'UTC') {
        return 'UTC+0';
    }

    try {
        const parts = new Intl.DateTimeFormat('en-US', {
            timeZone: zone,
            timeZoneName: 'shortOffset',
        }).formatToParts(now);
        const raw = parts.find((part) => part.type === 'timeZoneName')?.value ?? 'GMT';
        const match = /^GMT([+-]\d{1,2}(?::\d{2})?)$/.exec(raw);

        return match ? `UTC${match[1]}` : 'UTC+0';
    } catch {
        return 'UTC+0';
    }
}

function WorkspaceSection({ settings, people, save }: Section & { people: Person[] }) {
    const t = useTranslations('admin');
    const timezone = settingOf(settings, 'workspace.timezone');
    const principal = settingOf(settings, 'workspace.principal_person_id');
    const language = settingOf(settings, 'workspace.default_locale');
    const numerals = settingOf(settings, 'workspace.arabic_numerals');
    const timezoneItems = useMemo(() => {
        const now = new Date();

        return [...new Set(['UTC', ...Intl.supportedValuesOf('timeZone')])].map((zone) => {
            const offset = timezoneOffset(zone, now);
            const display = zone.replaceAll('_', ' ');

            return {
                value: zone,
                text: `${display} ${zone} ${offset} ${offset.replace('UTC', '')}`,
                label: (
                    <span className="flex w-full min-w-0 items-center justify-between gap-3" dir="ltr">
                        <span className="truncate">{display}</span>
                        <span className="shrink-0 font-mono text-sm text-text-muted tabular-nums">{offset}</span>
                    </span>
                ),
            };
        });
    }, []);

    return (
        <RecordSection title={t('settingsWorkspace')}>
            <PropertySheet>
                <TextSetting setting={settingOf(settings, 'workspace.name')} save={save} label={t('settingsName')} />
                <SettingRowFrame label={t('settingsPrincipal')} setting={principal} save={save}>
                    <ChoiceSelect
                        label={t('settingsPrincipal')}
                        value={typeof principal.value === 'string' ? principal.value : NONE}
                        items={[
                            { value: NONE, text: t('settingsPrincipalNone'), label: t('settingsPrincipalNone') },
                            ...people.map((person) => ({
                                value: person.id,
                                text: person.full_name,
                                label: <bdi>{person.full_name}</bdi>,
                            })),
                        ]}
                        onChange={(next) => save({ key: principal.key, value: next === NONE ? null : next })}
                    />
                </SettingRowFrame>
                <SettingRowFrame label={t('settingsLanguage')} setting={language} save={save}>
                    <Segmented
                        label={t('settingsLanguage')}
                        value={language.value === 'ar' ? 'ar' : 'en'}
                        options={[
                            { value: 'ar', label: t('languageArabic') },
                            { value: 'en', label: t('languageEnglish') },
                        ]}
                        onChange={(value) => save({ key: language.key, value })}
                    />
                </SettingRowFrame>
                <SettingRowFrame label={t('settingsTimezone')} setting={timezone} save={save}>
                    <ChoiceSelect
                        label={t('settingsTimezone')}
                        value={String(timezone.value)}
                        items={timezoneItems}
                        onChange={(value) => save({ key: timezone.key, value })}
                    />
                </SettingRowFrame>
                <SettingRowFrame label={t('settingsNumerals')} setting={numerals} save={save}>
                    <Segmented
                        label={t('settingsNumerals')}
                        value={numerals.value === true ? 'arabic' : 'western'}
                        options={[
                            { value: 'western', label: '123' },
                            { value: 'arabic', label: '١٢٣' },
                        ]}
                        onChange={(value) => save({ key: numerals.key, value: value === 'arabic' })}
                    />
                </SettingRowFrame>
            </PropertySheet>
        </RecordSection>
    );
}

/** ADMIN-B80: the dark theme's colours for everyone, and Modern's highlight and glow. */
function AppearanceSection({ settings, save }: Section) {
    const t = useTranslations('admin');
    const hintId = useId();
    const palette = settingOf(settings, 'workspace.palette');
    const chosen = palette.value === 'classic' ? 'classic' : 'graphite';

    return (
        <RecordSection title={t('settingsAppearance')}>
            <PropertySheet className="@container divide-y divide-border">
                <SettingRowFrame
                    label={t('settingsPalette')}
                    setting={palette}
                    save={save}
                    hint={t('settingsPaletteHint')}
                    hintId={hintId}
                >
                    <Segmented
                        label={t('settingsPalette')}
                        value={chosen}
                        options={[
                            { value: 'graphite', label: t('paletteGraphite') },
                            { value: 'classic', label: t('paletteClassic') },
                        ]}
                        onChange={(value) => save({ key: palette.key, value })}
                    />
                </SettingRowFrame>
                {chosen === 'graphite' && (
                    <AccentSetting setting={settingOf(settings, 'workspace.accent')} save={save} />
                )}
                {chosen === 'graphite' && <GlowSetting setting={settingOf(settings, 'workspace.glow')} save={save} />}
            </PropertySheet>
        </RecordSection>
    );
}

function RetentionSection({ settings, save }: Section) {
    const t = useTranslations('admin');

    return (
        <RecordSection title={t('settingsRetention')}>
            <PropertySheet className="@container divide-y divide-border">
                <NumberSetting
                    setting={settingOf(settings, 'retention.trash_days')}
                    save={save}
                    label={t('settingsTrashDays')}
                    unit={t('unitDays')}
                    zero={t('settingsTrashNever')}
                    hint={t('settingsTrashHint', { zero: 0 })}
                    min={0}
                    max={3650}
                />
                <NumberSetting
                    setting={settingOf(settings, 'retention.backup_count')}
                    save={save}
                    label={t('settingsBackupCount')}
                    unit={t('unitBackups')}
                    zero={t('settingsBackupsNever')}
                    hint={t('settingsBackupsHint', { zero: 0 })}
                    min={0}
                    max={100}
                />
            </PropertySheet>
        </RecordSection>
    );
}
