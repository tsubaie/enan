import { AlertTriangle, BookOpen, Pencil, RotateCcw, Sparkles, X } from 'lucide-react';
import { useEffect, useMemo, useState } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '../Button';
import { Checkbox } from '../Checkbox';
import { Segmented } from '../Segmented';
import { Textarea } from '../Textarea';
import { diffText } from './diff';
import { MarkdownView } from './MarkdownView';

export type ImproveApplyMode = 'replace' | 'append';

export type ParticipantSummary = {
    id: string;
    full_name: string;
};

export type ParticipantDiff = {
    added: ParticipantSummary[];
    removed: ParticipantSummary[];
    can_change_participants: boolean;
};

export type ImproveDestination = {
    kind: 'local' | 'external';
    label: string;
    model: string;
};

type Tab = 'proposed' | 'changes' | 'original';

type Props = {
    presetLabel: string;
    destination: ImproveDestination | null;
    original: string;
    originalHtml: string | null;
    proposed: string;
    proposedHtml: string | null;
    onProposedChange: (value: string) => void;
    streaming: boolean;
    complete: boolean;
    stale: boolean;
    error: string | null;
    applying: boolean;
    mode: ImproveApplyMode;
    onModeChange: (mode: ImproveApplyMode) => void;
    participants: ParticipantDiff | null;
    participantsChecking: boolean;
    confirmedParticipants: boolean;
    onConfirmedParticipantsChange: (confirmed: boolean) => void;
    onApply: () => void;
    onRegenerate: () => void;
    onDiscard: () => void;
};

// Pure preview and review surface for AI note improvements (AI-B05, AI-B06, ADR 0085).
// Never mutates the note directly: reports edits, confirmation, and explicit apply/discard callbacks.
export function NoteImprovePanel({
    presetLabel,
    destination,
    original,
    originalHtml,
    proposed,
    proposedHtml,
    onProposedChange,
    streaming,
    complete,
    stale,
    error,
    applying,
    mode,
    onModeChange,
    participants,
    participantsChecking,
    confirmedParticipants,
    onConfirmedParticipantsChange,
    onApply,
    onRegenerate,
    onDiscard,
}: Props) {
    const t = useTranslations('notes');
    const [tab, setTab] = useState<Tab>('proposed');
    // Show the finished enhancement in reading mode by default; writing mode opens on demand.
    const [editing, setEditing] = useState(false);

    useEffect(() => {
        if (streaming) {
            setEditing(false);
        }
    }, [streaming]);

    const diffParts = useMemo(() => (tab === 'changes' ? diffText(original, proposed) : []), [tab, original, proposed]);

    const hasParticipantChanges = Boolean(
        participants && (participants.added.length > 0 || participants.removed.length > 0),
    );
    const participantBlocked = Boolean(hasParticipantChanges && participants && !participants.can_change_participants);
    const needsParticipantConfirm = Boolean(
        hasParticipantChanges && participants?.can_change_participants && !confirmedParticipants,
    );

    const canApply =
        !streaming &&
        complete &&
        !stale &&
        !applying &&
        !participantsChecking &&
        proposed.trim().length > 0 &&
        !participantBlocked &&
        !needsParticipantConfirm;

    return (
        <section
            aria-label={t('aiPreviewTitle')}
            className="grid gap-3 rounded-2xl border border-accent/30 bg-surface-raised/60 p-4"
        >
            <header className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex min-w-0 flex-wrap items-center gap-2">
                    <span className="inline-flex items-center gap-1.5 text-sm font-semibold text-text">
                        <Sparkles className="size-4 shrink-0 text-accent" aria-hidden={true} />
                        {presetLabel}
                    </span>
                    {destination && (
                        <span className="rounded-full bg-text/[0.06] px-2.5 py-0.5 text-xs text-text-muted">
                            {destination.kind === 'local' ? t('aiDestinationLocal') : t('aiDestinationExternal')}{' '}
                            <bdi dir="ltr">{destination.label}</bdi>
                        </span>
                    )}
                    {streaming && (
                        <span role="status" className="text-xs text-accent">
                            {t('aiGenerating')}
                        </span>
                    )}
                </div>
                <Button type="button" variant="ghost" size="sm" onClick={onDiscard} aria-label={t('aiDiscard')}>
                    <X className="size-4" aria-hidden={true} />
                    {t('aiDiscard')}
                </Button>
            </header>

            {stale && (
                <div
                    role="alert"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-warning/35 bg-warning/10 px-3 py-2.5 text-xs text-warning"
                >
                    <span className="flex items-center gap-2">
                        <AlertTriangle className="size-4 shrink-0" aria-hidden={true} />
                        {t('aiStaleNote')}
                    </span>
                    <Button type="button" variant="outline" size="sm" disabled={streaming} onClick={onRegenerate}>
                        <RotateCcw className="size-3.5" aria-hidden={true} />
                        {t('aiRegenerateLatest')}
                    </Button>
                </div>
            )}

            {error && (
                <div
                    role="alert"
                    className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-danger/35 bg-danger/10 px-3 py-2.5 text-xs text-danger"
                >
                    <span>{error}</span>
                    <Button type="button" variant="outline" size="sm" disabled={streaming} onClick={onRegenerate}>
                        {t('aiTryAgain')}
                    </Button>
                </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                    <Segmented
                        label={t('aiPreviewView')}
                        value={tab}
                        onChange={(next) => {
                            setTab(next);
                            if (next !== 'proposed') setEditing(false);
                        }}
                        options={[
                            { value: 'proposed', label: t('aiTabProposed') },
                            { value: 'changes', label: t('aiTabChanges') },
                            { value: 'original', label: t('aiTabOriginal') },
                        ]}
                    />
                    {tab === 'proposed' && complete && !streaming && (
                        <Button
                            type="button"
                            variant="ghost"
                            size="sm"
                            onClick={() => setEditing((current) => !current)}
                        >
                            {editing ? (
                                <>
                                    <BookOpen className="size-3.5" aria-hidden={true} />
                                    {t('aiPreviewProposed')}
                                </>
                            ) : (
                                <>
                                    <Pencil className="size-3.5" aria-hidden={true} />
                                    {t('aiEditProposed')}
                                </>
                            )}
                        </Button>
                    )}
                </div>
                <Segmented
                    label={t('aiApplyMode')}
                    value={mode}
                    onChange={onModeChange}
                    options={[
                        { value: 'replace', label: t('aiModeReplace') },
                        { value: 'append', label: t('aiModeAppend') },
                    ]}
                />
            </div>

            {tab === 'proposed' &&
                (editing && complete && !streaming ? (
                    <Textarea
                        dir="auto"
                        rows={10}
                        maxLength={50000}
                        aria-label={t('aiTabProposed')}
                        value={proposed}
                        onChange={(event) => onProposedChange(event.target.value)}
                        className="min-h-44 max-h-96 resize-y bg-bg/70 text-sm leading-relaxed"
                    />
                ) : (
                    <div
                        role="region"
                        aria-label={t('aiTabProposed')}
                        className="min-h-44 max-h-96 overflow-y-auto rounded-xl border border-border/60 bg-bg/70 p-4 text-sm leading-relaxed"
                    >
                        {complete && !streaming && proposedHtml ? (
                            <MarkdownView
                                source={proposed}
                                html={proposedHtml}
                                className="cursor-text"
                                onEdit={() => setEditing(true)}
                            />
                        ) : (
                            <div dir="auto" className="plaintext whitespace-pre-wrap">
                                {proposed || (streaming ? t('aiGenerating') : '')}
                            </div>
                        )}
                    </div>
                ))}

            {tab === 'changes' && (
                <div
                    role="region"
                    dir="auto"
                    aria-label={t('aiTabChanges')}
                    className="min-h-44 max-h-96 overflow-y-auto rounded-xl border border-border/60 bg-bg/70 p-3 text-sm leading-relaxed whitespace-pre-wrap"
                >
                    {diffParts.length === 0 ? (
                        <span className="text-text-muted">{t('aiNoChanges')}</span>
                    ) : (
                        diffParts.map((part, index) => {
                            if (part.kind === 'removed') {
                                return (
                                    <del
                                        key={index}
                                        className="rounded bg-danger/10 px-0.5 text-danger/85 line-through"
                                    >
                                        <bdi dir="auto">{part.text}</bdi>
                                    </del>
                                );
                            }
                            if (part.kind === 'added') {
                                return (
                                    <ins
                                        key={index}
                                        className="rounded bg-success/10 px-0.5 font-medium text-success no-underline"
                                    >
                                        <bdi dir="auto">{part.text}</bdi>
                                    </ins>
                                );
                            }
                            return <span key={index}>{part.text}</span>;
                        })
                    )}
                </div>
            )}

            {tab === 'original' && (
                <div
                    role="region"
                    dir="auto"
                    aria-label={t('aiTabOriginal')}
                    className="min-h-44 max-h-96 overflow-y-auto rounded-xl border border-border/60 bg-bg/50 p-4 text-sm leading-relaxed text-text-muted"
                >
                    {originalHtml ? (
                        <MarkdownView source={original} html={originalHtml} />
                    ) : (
                        <div className="whitespace-pre-wrap">{original}</div>
                    )}
                </div>
            )}

            {hasParticipantChanges && participants && (
                <div
                    role="alert"
                    className="grid gap-2.5 rounded-xl border border-warning/35 bg-warning/10 p-3 text-xs"
                >
                    <p className="font-medium text-text">{t('aiParticipantChangesTitle')}</p>
                    <div className="flex flex-wrap gap-1.5">
                        {participants.added.map((person) => (
                            <span
                                key={`add-${person.id}`}
                                className="inline-flex items-center gap-1 rounded-md bg-success/10 px-2 py-0.5 font-medium text-success"
                            >
                                <span aria-hidden={true}>+</span>
                                <bdi dir="auto">{person.full_name}</bdi>
                                <span className="text-[11px] font-normal text-text-muted">
                                    ({t('aiParticipantGainsAccess')})
                                </span>
                            </span>
                        ))}
                        {participants.removed.map((person) => (
                            <span
                                key={`rem-${person.id}`}
                                className="inline-flex items-center gap-1 rounded-md bg-danger/10 px-2 py-0.5 text-danger/85"
                            >
                                <span aria-hidden={true}>−</span>
                                <bdi dir="auto" className="line-through">
                                    {person.full_name}
                                </bdi>
                                <span className="text-[11px] text-text-muted">({t('aiParticipantLosesAccess')})</span>
                            </span>
                        ))}
                    </div>
                    {participants.can_change_participants ? (
                        <label className="flex cursor-pointer items-center gap-2 text-text">
                            <Checkbox
                                checked={confirmedParticipants}
                                onCheckedChange={(checked) => onConfirmedParticipantsChange(Boolean(checked))}
                            />
                            <span>{t('aiParticipantConfirm')}</span>
                        </label>
                    ) : (
                        <p className="text-danger">{t('aiParticipantForbidden')}</p>
                    )}
                </div>
            )}

            <footer className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 pt-3">
                <Button type="button" variant="ghost" size="sm" disabled={streaming || applying} onClick={onRegenerate}>
                    <RotateCcw className="size-3.5" aria-hidden={true} />
                    {t('aiRegenerate')}
                </Button>
                <div className="flex items-center gap-2">
                    <Button type="button" variant="ghost" size="sm" disabled={applying} onClick={onDiscard}>
                        {t('aiDiscard')}
                    </Button>
                    <Button type="button" size="sm" disabled={!canApply} onClick={onApply}>
                        {applying ? t('aiApplying') : mode === 'append' ? t('aiApplyAppend') : t('aiApplyReplace')}
                    </Button>
                </div>
            </footer>
        </section>
    );
}
