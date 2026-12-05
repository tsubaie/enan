import { Head, Link, router } from '@inertiajs/react';
import { ArrowUpRight, Check } from 'lucide-react';
import { useEffect } from 'react';
import { useTranslations } from 'use-intl';

import { ChoiceSelect } from '@/components/ChoiceSelect';
import { PropertySheet } from '@/components/Property';
import { RecordSection } from '@/components/RecordSection';
import { Segmented } from '@/components/Segmented';
import { adminLayout } from '@/layouts/AdminLayout';
import { cn } from '@/lib/cn';

import { NumberSetting, SettingRowFrame, TextSetting, useSaveSetting, type Save } from './setting-controls';
import { settingOf, type Setting } from './types';

type Person = { id: string; full_name: string };
type Props = { settings: Setting[]; people?: Person[] };

const NONE = 'none';
// ADMIN-B42: the built-in wallpapers. Uploading one's own (ADMIN-B47) is not ported.
const wallpapers = ['ribbon', 'copper', 'jade', 'neon', 'folds', 'stone', 'arc', 'sky'] as const;

// ADMIN-B07, ported from Enan's SettingsPage: the workspace itself, the wallpaper and data
// retention. Each control saves on its own; the settings of one feature sit on that feature's page.
export default function Settings({ settings, people }: Props) {
    const t = useTranslations('admin');
    const { save, pending, refusal } = useSaveSetting();

    // The directory is asked for once the page is up: only the principal's row needs it.
    useEffect(() => router.reload({ only: ['people'] }), []);

    return (
        <>
            <Head title={t('settings')} />
            <div className="grid gap-2">
                <p className="text-sm font-light text-text-muted">{t('settingsDescription')}</p>
                {refusal}
                <WorkspaceSection settings={settings} people={people ?? []} save={save} />
                <div className="mt-8">
                    <WallpaperPicker
                        value={String(settingOf(settings, 'workspace.wallpaper').value)}
                        busy={pending}
                        save={save}
                    />
                </div>
                <RetentionSection settings={settings} save={save} />
                <p className="mt-8 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm font-light text-text-muted">
                    {t('settingsElsewhere')}
                    {(['tasks', 'objectives', 'ai', 'notes'] as const).map((page) => (
                        <Link
                            key={page}
                            href={`/admin/${page}`}
                            className="inline-flex h-7 items-center gap-1.5 rounded-full bg-secondary px-2.5 text-xs font-light text-secondary-foreground transition-colors hover:bg-secondary/80 focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:outline-none"
                        >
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

function WorkspaceSection({ settings, people, save }: Section & { people: Person[] }) {
    const t = useTranslations('admin');
    const timezone = settingOf(settings, 'workspace.timezone');
    const principal = settingOf(settings, 'workspace.principal_person_id');
    const language = settingOf(settings, 'workspace.default_locale');
    const numerals = settingOf(settings, 'workspace.arabic_numerals');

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
                        items={['UTC', ...Intl.supportedValuesOf('timeZone')].map((zone) => ({
                            value: zone,
                            text: zone,
                            label: <bdi dir="ltr">{zone.replaceAll('_', ' ')}</bdi>,
                        }))}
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
        <section className="grid gap-2">
            <div className="grid gap-1">
                <h3 className="text-sm font-medium">{t('wallpaper')}</h3>
                <p className="text-sm font-light text-text-muted">{t('wallpaperDescription')}</p>
            </div>
            <div role="radiogroup" aria-label={t('wallpaper')} className="grid grid-cols-2 gap-3 sm:grid-cols-4">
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
