import { Check, RotateCcw } from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { ErrorPanel } from '@/components/ErrorPanel';
import { Input } from '@/components/Input';
import { Property } from '@/components/Property';

import type { Setting } from './types';
import { useWrite } from './write';

export type Save = (change: { key: string; value: unknown }) => void;

/** ADMIN-B07: one setting is saved at a time, and the page shows why the server refused one. */
export function useSaveSetting() {
    const errors = useTranslations('errors');
    const { send, pending, errors: failed } = useWrite();
    const save: Save = (change) => send({ url: '/admin/settings', method: 'patch', data: change });
    const refusal = Object.keys(failed).length > 0 && <ErrorPanel>{errors('validation_failed')}</ErrorPanel>;

    return { save, pending, refusal };
}

// Ported from Enan's SettingControls: a setting's row, with Reset to default once it differs.
export function SettingRowFrame({
    label,
    setting,
    save,
    hint,
    hintId,
    children,
}: {
    label: string;
    setting: Setting;
    save: Save;
    hint?: ReactNode;
    hintId?: string;
    children: ReactNode;
}) {
    const t = useTranslations('admin');
    const changed = JSON.stringify(setting.value) !== JSON.stringify(setting.default);
    const reset = changed && (
        <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t('resetNamed', { name: label })}
            title={t('reset')}
            className="shrink-0 text-text-faint hover:text-text"
            onClick={() => save({ key: setting.key, value: setting.default })}
        >
            <RotateCcw className="size-4" aria-hidden={true} />
        </Button>
    );

    if (hint) {
        return (
            <div className="grid items-center gap-3 px-3 py-4 @lg:grid-cols-[minmax(0,1fr)_auto] @lg:gap-6">
                <div className="grid gap-1">
                    <label htmlFor={hintId + '-input'} className="text-nav font-medium text-text">
                        {label}
                    </label>
                    <span id={hintId} className="text-sm leading-relaxed text-text-muted">
                        {hint}
                    </span>
                </div>
                <div className="flex items-center gap-2 @lg:flex-row-reverse">
                    {children}
                    {reset}
                </div>
            </div>
        );
    }

    return (
        <Property label={label} quiet>
            <span className="flex min-w-0 items-center gap-2">
                <span className="min-w-0 flex-1">{children}</span>
                {reset}
            </span>
        </Property>
    );
}

export function TextSetting({ setting, save, label }: { setting: Setting; save: Save; label: string }) {
    const value = typeof setting.value === 'string' ? setting.value : '';

    return (
        <SettingRowFrame label={label} setting={setting} save={save}>
            <Input
                key={value}
                aria-label={label}
                defaultValue={value}
                maxLength={200}
                onBlur={(event) => {
                    const next = event.target.value.trim();

                    if (next && next !== value) {
                        save({ key: setting.key, value: next });
                    }
                }}
            />
        </SettingRowFrame>
    );
}

/** ADMIN-B48: a whole number in its range, saved when the field is left; zero is said in words. */
export function NumberSetting({
    setting,
    save,
    label,
    unit,
    zero,
    hint,
    min,
    max,
}: {
    setting: Setting;
    save: Save;
    label: string;
    unit: string;
    zero?: string;
    hint?: string;
    min: number;
    max: number;
}) {
    const hintId = useId();
    const value = typeof setting.value === 'number' ? setting.value : 0;
    const [draft, setDraft] = useState(String(value));
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setDraft(String(value));
    }

    return (
        <SettingRowFrame label={label} setting={setting} save={save} hint={hint} hintId={hintId}>
            <span className="flex items-center gap-2">
                <Input
                    aria-label={label}
                    id={hintId + '-input'}
                    aria-describedby={hint ? hintId : undefined}
                    dir="ltr"
                    type="number"
                    inputMode="numeric"
                    min={min}
                    max={max}
                    value={draft}
                    className="w-24 tabular-nums"
                    onChange={(event) => setDraft(event.target.value)}
                    onBlur={() => {
                        const next = draft.trim() === '' ? Number.NaN : Number(draft);

                        if (Number.isInteger(next) && next >= min && next <= max && next !== value) {
                            save({ key: setting.key, value: next });
                        } else {
                            setDraft(String(value));
                        }
                    }}
                />
                <span className="w-20 text-nav font-normal text-text-muted">
                    {zero !== undefined && draft.trim() !== '' && Number(draft) === 0 ? zero : unit}
                </span>
            </span>
        </SettingRowFrame>
    );
}

/** ADMIN-B80: the page itself shows the strength while the slider moves; letting go saves it. */
export function GlowSetting({ setting, save }: { setting: Setting; save: Save }) {
    const t = useTranslations('admin');
    const hintId = useId();
    const value = typeof setting.value === 'number' ? setting.value : 100;
    const [draft, setDraft] = useState(value);
    const [seen, setSeen] = useState(value);
    const shown = t('settingsGlowValue', { value: draft / 100 });

    if (seen !== value) {
        setSeen(value);
        setDraft(value);
    }

    const commit = () => {
        if (draft !== value) {
            save({ key: setting.key, value: draft });
        }
    };

    return (
        <SettingRowFrame
            label={t('settingsGlow')}
            setting={setting}
            save={save}
            hint={t('settingsGlowHint')}
            hintId={hintId}
        >
            <span className="flex items-center gap-3">
                <input
                    id={hintId + '-input'}
                    type="range"
                    min={0}
                    max={150}
                    step={10}
                    value={draft}
                    aria-describedby={hintId}
                    aria-valuetext={shown}
                    className="h-11 w-48 cursor-pointer accent-accent"
                    onChange={(event) => {
                        const next = Number(event.target.value);

                        setDraft(next);
                        document.documentElement.style.setProperty('--glow', String(next / 100));
                    }}
                    onPointerUp={commit}
                    onKeyUp={commit}
                    onBlur={commit}
                />
                <span className="w-12 text-nav text-text-muted tabular-nums">{shown}</span>
            </span>
        </SettingRowFrame>
    );
}

// As `ACCENTS` in src/support/settings.rs and `[data-accent]` in tokens.css.
const ACCENTS = ['blue', 'teal', 'green', 'gold', 'rose', 'violet', 'silver'] as const;

/** ADMIN-B80: Modern's highlight; the page takes the colour as it is chosen. */
export function AccentSetting({ setting, save }: { setting: Setting; save: Save }) {
    const t = useTranslations('admin');
    const id = useId();
    const value = ACCENTS.find((accent) => accent === setting.value) ?? 'blue';
    const [chosen, setChosen] = useState<(typeof ACCENTS)[number]>(value);
    const [seen, setSeen] = useState(value);

    if (seen !== value) {
        setSeen(value);
        setChosen(value);
    }

    return (
        <SettingRowFrame
            label={t('settingsAccent')}
            setting={setting}
            save={save}
            hint={t('settingsAccentHint')}
            hintId={id}
        >
            <div role="radiogroup" aria-label={t('settingsAccent')} aria-describedby={id} className="flex flex-wrap">
                {ACCENTS.map((accent) => (
                    <label
                        key={accent}
                        title={t(`accents.${accent}`)}
                        className="grid size-11 cursor-pointer place-items-center"
                    >
                        <input
                            type="radio"
                            id={accent === chosen ? id + '-input' : undefined}
                            name={id}
                            value={accent}
                            checked={accent === chosen}
                            aria-label={t(`accents.${accent}`)}
                            className="peer sr-only"
                            onChange={() => {
                                setChosen(accent);
                                document.documentElement.dataset.accent = accent;
                                save({ key: setting.key, value: accent });
                            }}
                        />
                        <span
                            data-accent={accent}
                            aria-hidden={true}
                            className="accent-swatch grid size-7 place-items-center rounded-full text-[#14161a] ring-offset-2 ring-offset-bg transition-shadow peer-checked:ring-2 peer-checked:ring-text peer-focus-visible:ring-3 peer-focus-visible:ring-ring"
                        >
                            {accent === chosen && <Check className="size-4" strokeWidth={3} />}
                        </span>
                    </label>
                ))}
            </div>
        </SettingRowFrame>
    );
}

/** ADMIN-B09: a ratio typed as a percentage; `onDraft` says what is being typed, before it is saved. */
export function PercentInput({
    label,
    value,
    commit,
    onDraft,
}: {
    label: string;
    value: number;
    commit: (ratio: number) => void;
    onDraft?: (ratio: number | null) => void;
}) {
    const shown = String(Math.round(value * 1000) / 10);
    const [draft, setDraft] = useState(shown);
    const [seen, setSeen] = useState(shown);

    if (seen !== shown) {
        setSeen(shown);
        setDraft(shown);
    }

    return (
        <span className="flex items-center gap-2">
            <Input
                aria-label={label}
                dir="ltr"
                type="number"
                inputMode="decimal"
                step="0.1"
                value={draft}
                className="w-24 tabular-nums"
                onChange={(event) => {
                    setDraft(event.target.value);
                    const next = Number(event.target.value);

                    onDraft?.(event.target.value && Number.isFinite(next) && next > 0 ? next / 100 : null);
                }}
                onBlur={() => {
                    const next = Number(draft);

                    if (Number.isFinite(next) && next > 0 && draft !== shown) {
                        commit(next / 100);
                    } else {
                        setDraft(shown);
                        onDraft?.(null);
                    }
                }}
            />
            <span className="w-20 text-nav font-normal text-text-muted">%</span>
        </span>
    );
}
