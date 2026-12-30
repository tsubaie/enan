import { useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Field } from '@/components/Field';
import { Input } from '@/components/Input';
import { RecordSection } from '@/components/RecordSection';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/Select';

import { panelCard, SwitchRow } from './ai-parts';
import type { Save } from './setting-controls';
import { panel, settingOf, type Setting } from './types';

const RETENTION_MODES = ['review_or_days', 'after_transcription', 'days', 'indefinite'] as const;

/** AI-B03: whether anything may leave the building, and how long recordings are kept. */
export function AiPrivacy({ settings, save, disabled }: { settings: Setting[]; save: Save; disabled: boolean }) {
    const t = useTranslations('admin');
    const c = useTranslations('common');
    const localOnly = settingOf(settings, 'ai.local_only').value === true;
    const modeRaw = settingOf(settings, 'ai.voice_retention_mode').value;
    const mode = typeof modeRaw === 'string' ? modeRaw : 'review_or_days';
    const audioDaysRaw = settingOf(settings, 'ai.voice_retention_days').value;
    const transcriptDaysRaw = settingOf(settings, 'ai.transcript_retention_days').value;
    const [audioDays, setAudioDays] = useState(typeof audioDaysRaw === 'number' ? String(audioDaysRaw) : '7');
    const [transcriptDays, setTranscriptDays] = useState(
        typeof transcriptDaysRaw === 'number' ? String(transcriptDaysRaw) : '7',
    );
    const [audioDaysError, setAudioDaysError] = useState<string | undefined>();
    const [transcriptDaysError, setTranscriptDaysError] = useState<string | undefined>();

    const saveDays = (
        key: 'ai.voice_retention_days' | 'ai.transcript_retention_days',
        raw: string,
        setError: (error: string | undefined) => void,
    ) => {
        const parsed = Number(raw);
        if (!Number.isInteger(parsed) || parsed < 1 || parsed > 3650) {
            setError(t('aiRetentionDaysInvalid'));
            return;
        }
        setError(undefined);
        save({ key, value: parsed });
    };

    return (
        <div className="grid gap-4">
            <div className={panel}>
                <SwitchRow
                    label={t('aiLocalOnly')}
                    hint={t('aiLocalOnlyHelp')}
                    checked={localOnly}
                    disabled={disabled}
                    onChange={(value) => save({ key: 'ai.local_only', value })}
                />
            </div>
            <RecordSection title={t('aiRetentionTitle')}>
                <div className={panelCard}>
                    <Field label={t('aiVoiceRetentionMode')}>
                        {(control) => (
                            <Select
                                value={mode}
                                disabled={disabled}
                                onValueChange={(next) => next && save({ key: 'ai.voice_retention_mode', value: next })}
                            >
                                <SelectTrigger id={control.id}>
                                    <SelectValue>{t(`aiRetentionMode_${mode}` as never)}</SelectValue>
                                </SelectTrigger>
                                <SelectContent>
                                    {RETENTION_MODES.map((candidate) => (
                                        <SelectItem key={candidate} value={candidate}>
                                            {t(`aiRetentionMode_${candidate}` as never)}
                                        </SelectItem>
                                    ))}
                                </SelectContent>
                            </Select>
                        )}
                    </Field>

                    <div className="grid items-end gap-4 sm:grid-cols-2">
                        {(mode === 'review_or_days' || mode === 'days') && (
                            <div className="flex items-end gap-2">
                                <div className="min-w-0 flex-1">
                                    <Field label={t('aiVoiceRetentionDays')} error={audioDaysError}>
                                        {(control) => (
                                            <Input
                                                dir="ltr"
                                                type="number"
                                                min="1"
                                                max="3650"
                                                value={audioDays}
                                                onChange={(e) => {
                                                    setAudioDays(e.target.value);
                                                    setAudioDaysError(undefined);
                                                }}
                                                {...control}
                                            />
                                        )}
                                    </Field>
                                </div>
                                <Button
                                    type="button"
                                    variant="outline"
                                    size="sm"
                                    className="h-9 px-3 text-xs"
                                    disabled={disabled}
                                    onClick={() => saveDays('ai.voice_retention_days', audioDays, setAudioDaysError)}
                                >
                                    {c('save')}
                                </Button>
                            </div>
                        )}

                        <div className="flex items-end gap-2">
                            <div className="min-w-0 flex-1">
                                <Field label={t('aiTranscriptRetentionDays')} error={transcriptDaysError}>
                                    {(control) => (
                                        <Input
                                            dir="ltr"
                                            type="number"
                                            min="1"
                                            max="3650"
                                            value={transcriptDays}
                                            onChange={(e) => {
                                                setTranscriptDays(e.target.value);
                                                setTranscriptDaysError(undefined);
                                            }}
                                            {...control}
                                        />
                                    )}
                                </Field>
                            </div>
                            <Button
                                type="button"
                                variant="outline"
                                size="sm"
                                className="h-9 px-3 text-xs"
                                disabled={disabled}
                                onClick={() =>
                                    saveDays('ai.transcript_retention_days', transcriptDays, setTranscriptDaysError)
                                }
                            >
                                {c('save')}
                            </Button>
                        </div>
                    </div>
                </div>
            </RecordSection>
        </div>
    );
}
