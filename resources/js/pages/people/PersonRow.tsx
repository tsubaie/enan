import { NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import {
    CardBody,
    CardExcerpt,
    CardRow,
    CardTitle,
    CardTrail,
    CardTrailLine,
    CardWorkload,
    Chip,
    cardFact,
    cardFactIcon,
} from '@/entity/core/Card';
import { cn } from '@/lib/cn';

import type { Person } from './types';

// Ported from Enan's PersonRow (PEOPLE-B02): uniform single-row card with avatar, name, and role
// at the start and workload, notes count, tags, and kind at the trailing end.
export function PersonRow({ person }: { person: Person }) {
    const t = useTranslations('common');
    const people = useTranslations('people');

    // Notes and tags sit on their own line, under the person's work and kind.
    const hasContext = person.note_count > 0 || person.tags.length > 0;

    return (
        <CardRow>
            <span className="flex min-w-0 flex-1 items-center gap-3">
                <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="sm" />
                <CardBody>
                    <CardTitle>{person.full_name}</CardTitle>
                    {person.role_title && <CardExcerpt>{person.role_title}</CardExcerpt>}
                </CardBody>
            </span>
            <CardTrail stacked={hasContext}>
                <CardTrailLine>
                    <CardWorkload open={person.open_tasks} late={person.late_tasks} />
                    <Chip className="@max-3xl:order-last">{t(person.kind)}</Chip>
                </CardTrailLine>
                {hasContext && (
                    <CardTrailLine>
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
                    </CardTrailLine>
                )}
            </CardTrail>
        </CardRow>
    );
}
