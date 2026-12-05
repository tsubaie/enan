import { Clock, ListTodo, NotebookPen } from 'lucide-react';
import { useTranslations } from 'use-intl';

import { Avatar } from '@/components/Avatar';
import { CardBody, CardExcerpt, CardFacts, CardTitle, Chip, cardFact, cardFactIcon } from '@/entity/core/Card';
import { cn } from '@/lib/cn';

import type { Person } from './types';

// Ported from Enan's PersonRow (PEOPLE-B02): a person's card answers what the directory is opened
// for, which is what this person is carrying. Under the name and the role sit the open tasks they
// own and how many of those are late; the first two tags and the kind close the card. Contact
// details live in the record and the table.
export function PersonRow({ person }: { person: Person }) {
    const t = useTranslations('common');
    const people = useTranslations('people');

    return (
        <span className="flex min-w-0 flex-1 items-center gap-3">
            <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} />
            <CardBody>
                <CardTitle>{person.full_name}</CardTitle>
                {person.role_title && <CardExcerpt>{person.role_title}</CardExcerpt>}
                <CardFacts>
                    <span className={cn(cardFact, 'tabular-nums')}>
                        <ListTodo className={cardFactIcon} aria-hidden={true} />
                        {t('openTasksCount', { count: person.open_tasks })}
                    </span>
                    {person.late_tasks > 0 && (
                        <span className={cn(cardFact, 'font-medium text-danger tabular-nums')}>
                            <Clock className={cardFactIcon} aria-hidden={true} />
                            {t('lateTasksCount', { count: person.late_tasks })}
                        </span>
                    )}
                    {person.note_count > 0 && (
                        <span className={cn(cardFact, 'tabular-nums')}>
                            <NotebookPen className={cardFactIcon} aria-hidden={true} />
                            {people('cardNotes', { count: person.note_count })}
                        </span>
                    )}
                </CardFacts>
            </CardBody>
            <span className="flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                {person.tags.slice(0, 2).map((tag) => (
                    <span key={tag} className="contents max-sm:hidden">
                        <Chip>{tag}</Chip>
                    </span>
                ))}
                <Chip>{t(person.kind)}</Chip>
            </span>
        </span>
    );
}
