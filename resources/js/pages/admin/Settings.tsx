import { Head, Link } from '@inertiajs/react';
import { ArrowUpRight, Check } from 'lucide-react';
import { useMemo } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { Segmented } from '@/components/Segmented';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { NumberSetting, SettingRowFrame, TextSetting, useSaveSetting, type Save } from './setting-controls';
import { chipLink, settingOf, type Setting } from './types';

type Person = { id: string; full_name: string };
type Props = { settings: Setting[]; people: Person[] };

const NONE = 'none';
// ADMIN-B42: the built-in wallpapers. Uploading one's own (ADMIN-B47) is not ported.
const wallpapers = ['ribbon', 'copper', 'jade', 'neon', 'folds', 'stone', 'arc', 'sky'] as const;

// ADMIN-B07, ported from Enan's SettingsPage: the workspace itself, the wallpaper and data
// retention. Each control saves on its own; the settings of one feature sit on that feature's page.
export default function Settings({ settings, people }: Props) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();

    return (
        <>
            <Head title={t('settings')} />
            <div className="grid max-w-3xl gap-2">
                <p className="text-sm font-light text-text-muted">{t('settingsDescription')}</p>
                {refusal}
                <WorkspaceSection settings={settings} people={people} save={save} />
                <div className="mt-8">
                    <WallpaperPicker
                        value={String(settingOf(settings, 'workspace.wallpaper').value)}
                        busy={pending}
                        save={save}
                    />
                </div>
                <RetentionSection settings={settings} save={save} />
                <p className="mt-8 flex flex-wrap items-center gap-x-2.5 gap-y-2 text-xs text-text-muted">
                    {t('settingsElsewhere')}
                    {(['tasks', 'objectives', 'notes'] as const).map((page) => (
                        <Link key={page} href={`/admin/${page}`} className={chipLink}>
                            {t(page)}
                            <ArrowUpRight aria-hidden={true} className="size-3 rtl:-scale-x-100" />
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
                        <span className="shrink-0 font-mono text-xs text-text-muted tabular-nums">{offset}</span>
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

function RetentionSection({ settings, save }: Section) {
    const t = useTranslations('admin');

    return (
        <RecordSection title={t('settingsRetention')}>
            <PropertySheet>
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

// ADMIN-B42, ported from Enan's WallpaperPicker: one tile a wallpaper; choosing one shows at once.
function WallpaperPicker({ value, busy, save }: { value: string; busy: boolean; save: Save }) {
    const t = useTranslations('admin');

    return (
        <section className="grid gap-3">
            <div className="grid gap-0.5 px-1">
                <h3 className="text-sm font-medium">{t('wallpaper')}</h3>
                <p className="text-xs font-light text-text-muted">{t('wallpaperDescription')}</p>
            </div>
            <div
                role="radiogroup"
                aria-label={t('wallpaper')}
                className="entity-glass glass-static grid grid-cols-2 gap-3.5 rounded-2xl border border-border/60 bg-bg/50 p-4 sm:grid-cols-4"
            >
                {wallpapers.map((wallpaper) => {
                    const chosen = value === wallpaper;

                    return (
                        <button
                            key={wallpaper}
                            type="button"
                            role="radio"
                            aria-checked={chosen}
                            disabled={busy}
                            className="group grid min-w-0 gap-1.5 rounded-xl text-start outline-none"
                            onClick={() => {
                                // The page's own tag carries the wallpaper, and only a full load redraws it.
                                document.documentElement.dataset.wallpaper = wallpaper;
                                save({ key: 'workspace.wallpaper', value: wallpaper });
                            }}
                        >
                            <span
                                data-swatch={wallpaper}
                                className={cn(
                                    'wallpaper-swatch relative flex aspect-video items-end justify-end overflow-hidden rounded-xl border p-1.5 transition-shadow',
                                    !chosen && 'group-hover:border-text-faint',
                                )}
                            >
                                <span
                                    aria-hidden={true}
                                    className={cn(
                                        'pointer-events-none absolute inset-0 rounded-xl ring-inset group-focus-visible:ring-3 group-focus-visible:ring-ring/60',
                                        chosen && 'shadow-[inset_0_0_0_4px_var(--color-bg)] ring-2 ring-primary',
                                    )}
                                />
                                {chosen && (
                                    <span className="relative flex size-5 items-center justify-center rounded-full bg-primary text-primary-foreground">
                                        <Check className="size-3.5" aria-hidden={true} />
                                    </span>
                                )}
                            </span>
                            <span className="truncate px-0.5 text-xs font-light text-text-muted">
                                {t(`wallpaper_${wallpaper}`)}
                            </span>
                        </button>
                    );
                })}
            </div>
        </section>
    );
}
