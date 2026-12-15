import { NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { CardMetadata, CardSummary, CardRow, CardWorkload, Chip, cardFact, cardFactIcon } from '@/entity/core/Card';
import { cn } from '@/lib/cn';

import type { Person } from './types';

export function PersonRow({ person }: { person: Person }) {
    const t = useTranslations('common');
    const people = useTranslations('people');

    // Notes and tags sit on their own line, under the person's work and kind.
    const hasContext = person.note_count > 0 || person.tags.length > 0;

    return (
        <CardRow>
            <span className="flex min-w-0 flex-1 items-center gap-3">
                <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="sm" />
                <CardSummary title={person.full_name}>
                    {person.role_title && <bdi className="truncate">{person.role_title}</bdi>}
                </CardSummary>
            </span>
            <CardMetadata
                stacked={hasContext}
                state={
                    <>
                        <span className="contents [&>span]:font-normal">
                            <CardWorkload open={person.open_tasks} late={person.late_tasks} />
                        </span>
                        <Chip className="@max-3xl:order-last">{t(person.kind)}</Chip>
                    </>
                }
            >
                {person.note_count > 0 && (
                    <span className={cn(cardFact, 'tabular-nums max-md:hidden')}>
                        <NotebookPen className={cardFactIcon} aria-hidden={true} />
                        {people('cardNotes', { count: person.note_count })}
                    </span>
                )}
                {person.tags.slice(0, 2).map((tag) => (
                    <span key={tag} className="contents max-lg:hidden">
                        <Chip>{tag}</Chip>
                    </span>
                ))}
            </CardMetadata>
        </CardRow>
    );
}
