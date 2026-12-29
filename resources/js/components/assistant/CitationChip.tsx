import { useTranslations } from 'use-intl';

import type { CitationRef } from './types';

type Props = {
    citation: CitationRef;
    onOpen: (citation: CitationRef, trigger: HTMLElement) => void;
};

/**
 * ASST-B07: subtle inline record pill matching Enan's mention chips; opens the record's native
 * slide-over without leaving the chat.
 */
export function CitationChip({ citation, onOpen }: Props) {
    const t = useTranslations('assistant');

    return (
        <button
            type="button"
            aria-label={t('openCitation', { title: citation.title })}
            onClick={(event) => onOpen(citation, event.currentTarget)}
            className="mx-0.5 inline-flex max-w-[20rem] @max-xl:max-w-[calc(100%-0.25rem)] cursor-pointer items-center rounded-full bg-text/[0.08] px-2 py-0.5 align-baseline text-[0.8125rem] leading-snug font-medium text-text/90 transition-colors hover:bg-accent/18 hover:text-accent focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent"
        >
            <span className="truncate">{citation.title}</span>
        </button>
    );
}
