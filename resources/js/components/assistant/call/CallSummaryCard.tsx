import { AudioLines, ChevronDown } from 'lucide-react';
import { useState, type ComponentProps } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { AssistantProposalCard } from '../AssistantProposalCard';
import { CitationChip } from '../CitationChip';
import type { TurnView } from '../types';
import { CallClock } from './CallClock';

type CardProps = ComponentProps<typeof AssistantProposalCard>;

type Props = Pick<CardProps, 'assignees' | 'today' | 'busyAll' | 'onOpenCitation'> & {
    turn: TurnView;
    assistantName?: string | null | undefined;
    busyProposalIds?: CardProps['busyIds'];
    onApplyProposal?: CardProps['onApply'] | undefined;
    onDiscardProposal?: CardProps['onDiscard'] | undefined;
    onApplyAllProposals?: CardProps['onApplyAll'] | undefined;
};

/** ASST-C06: what a call leaves behind in its chat. */
export function CallSummaryCard({
    turn,
    assistantName,
    assignees,
    today,
    busyProposalIds,
    busyAll,
    onApplyProposal,
    onDiscardProposal,
    onApplyAllProposals,
    onOpenCitation,
}: Props) {
    const t = useTranslations('assistant');
    const [transcriptOpen, setTranscriptOpen] = useState(false);
    const { call, citations, proposals = [] } = turn;
    if (!call) return null;

    return (
        <section
            aria-label={t('callSummary')}
            className="grid gap-5 rounded-2xl border border-border/75 bg-surface/60 p-4 text-[15px] leading-7 shadow-xs"
        >
            <header className="flex items-center justify-between gap-3">
                <h3 className="flex min-w-0 items-center gap-2 font-semibold">
                    <AudioLines className="size-4.5 shrink-0 text-accent" aria-hidden={true} />
                    {t('callSummary')}
                </h3>
                <CallClock seconds={call.seconds} className="rounded-full bg-text/[0.07] px-3 text-sm" />
            </header>

            {call.takeaways.length > 0 && (
                <div>
                    <Heading>{t('callTakeaways')}</Heading>
                    <ul className="grid list-disc gap-1 ps-5 marker:text-accent">
                        {call.takeaways.map((takeaway) => (
                            <li key={takeaway} dir="auto">
                                {takeaway}
                            </li>
                        ))}
                    </ul>
                </div>
            )}

            {citations.length > 0 && (
                <div>
                    <Heading>{t('callSources')}</Heading>
                    <div className="@container flex flex-wrap gap-1.5">
                        {citations.map((citation) => (
                            <CitationChip
                                key={`${citation.entity_type}:${citation.id}`}
                                citation={citation}
                                onOpen={onOpenCitation}
                            />
                        ))}
                    </div>
                </div>
            )}

            {proposals.length > 0 && onApplyProposal && onDiscardProposal && onApplyAllProposals && (
                <div className="-mb-1">
                    <Heading>{t('callActions')}</Heading>
                    <div className="-mt-3.5">
                        <AssistantProposalCard
                            turnId={turn.id}
                            proposals={proposals}
                            assignees={assignees}
                            today={today}
                            busyIds={busyProposalIds}
                            busyAll={busyAll}
                            onApply={onApplyProposal}
                            onDiscard={onDiscardProposal}
                            onApplyAll={onApplyAllProposals}
                            onOpenCitation={onOpenCitation}
                        />
                    </div>
                </div>
            )}

            {call.transcript.length > 0 && (
                <div className="border-t border-border/50 pt-2">
                    <button
                        type="button"
                        aria-expanded={transcriptOpen}
                        onClick={() => setTranscriptOpen((open) => !open)}
                        className="flex min-h-11 w-full cursor-pointer items-center justify-between gap-2 rounded-lg text-sm text-text-muted outline-none hover:text-text focus-visible:ring-2 focus-visible:ring-accent"
                    >
                        {t(transcriptOpen ? 'callTranscriptHide' : 'callTranscript')}
                        <ChevronDown
                            className={cn('size-4 transition-transform', transcriptOpen && 'rotate-180')}
                            aria-hidden={true}
                        />
                    </button>
                    {transcriptOpen && (
                        <dl className="grid gap-3 pt-2 pb-1">
                            {call.transcript.map((line, index) => (
                                <div key={index}>
                                    <dt className="text-xs font-medium text-text-muted">
                                        {line.who === 'user' ? t('callYou') : assistantName || t('title')}
                                    </dt>
                                    <dd dir="auto">{line.text}</dd>
                                </div>
                            ))}
                        </dl>
                    )}
                </div>
            )}
        </section>
    );
}

function Heading({ children }: { children: string }) {
    return <h4 className="mb-1.5 text-xs font-medium text-text-muted">{children}</h4>;
}
