import { UserPlus } from 'lucide-react';
import type { Ref } from 'react';
import { useTranslations } from 'use-intl';

import { cn } from '@/lib/cn';

import { Avatar } from '../Avatar';
import type { Mentionable } from './mentions';

type Props = {
    id: string;
    ref?: Ref<HTMLUListElement>;
    people: Mentionable[];
    /** The typed name, when it can be added as a new person. */
    addable: string | null;
    /** Which line the keyboard is on; the add line comes after the people. */
    active: number;
    pick: (index: number) => void;
};

const option =
    'flex min-h-9 w-full cursor-default items-center gap-2 rounded-lg px-2.5 text-start text-sm outline-none select-none aria-selected:bg-muted pointer-coarse:min-h-11';

// NOTES-B08: the people a typed `@` offers, under that `@`, where the field puts it. The
// keyboard stays in the text, which is what moves through the list, so a press here must not take
// focus: leaving the text would save it and close the list.
export function MentionMenu({ id, ref, people, addable, active, pick }: Props) {
    const t = useTranslations('common');

    return (
        <ul
            id={id}
            ref={ref}
            // Over dense text, so the solid popup surface and not the glass.
            data-slot="popover-content"
            data-surface="elevated"
            role="listbox"
            aria-label={t('mentionPeople')}
            className="absolute z-20 grid w-72 max-w-full scroll-m-2 rounded-xl bg-popover p-1 text-popover-foreground shadow-lg ring-1 ring-foreground/10"
        >
            {people.map((person, index) => (
                <li
                    key={person.id}
                    id={`${id}-${index}`}
                    role="option"
                    aria-selected={index === active}
                    className={option}
                    onPointerDown={(event) => {
                        event.preventDefault();
                        pick(index);
                    }}
                >
                    <Avatar name={person.full_name} hue={person.color_hue} letters={person.initials} size="xs" />
                    <bdi className="truncate">{person.full_name}</bdi>
                </li>
            ))}
            {addable && (
                <li
                    id={`${id}-${people.length}`}
                    role="option"
                    aria-selected={active === people.length}
                    className={cn(option, 'text-text-muted')}
                    onPointerDown={(event) => {
                        event.preventDefault();
                        pick(people.length);
                    }}
                >
                    <UserPlus aria-hidden={true} className="size-4 shrink-0" />
                    <span className="truncate">{t('mentionCreate', { name: addable })}</span>
                </li>
            )}
        </ul>
    );
}
