import { NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import {
    CardBody,
    CardExcerpt,
    CardRow,
    CardTitle,
    CardTrail,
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

    return (
        <CardRow>
            <span className="flex min-w-0 flex-1 items-center gap-3">
                <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="sm" />
                <CardBody>
                    <CardTitle>{person.full_name}</CardTitle>
                    {person.role_title && <CardExcerpt>{person.role_title}</CardExcerpt>}
                </CardBody>
            </span>
            <CardTrail>
                <CardWorkload open={person.open_tasks} late={person.late_tasks} />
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
                <Chip>{t(person.kind)}</Chip>
            </CardTrail>
        </CardRow>
    );
}
