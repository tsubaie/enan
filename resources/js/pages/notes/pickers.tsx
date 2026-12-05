import { useTranslations } from 'use-intl';

import { ChoiceSelect, type Choice } from '@/components/ChoiceSelect';

import { noteTypes, type NoteType } from './types';
import { typeIcons } from './views';

type Props = {
    value: NoteType | '';
    onChange: (value: NoteType | '') => void;
    name?: string;
    size?: 'sm' | 'default';
};

// NOTES-I02: a note has one of the six types, or none.
export function TypeSelect({ value, onChange, name, size }: Props) {
    const t = useTranslations('notes');
    const items: Choice<NoteType | ''>[] = [
        { value: '', text: t('noType'), label: t('noType') },
        ...noteTypes.map((type) => {
            const Icon = typeIcons[type];

            return {
                value: type,
                text: t(type),
                label: (
                    <span className="flex min-w-0 items-center gap-2">
                        <Icon className="size-4 shrink-0 text-text-muted" aria-hidden={true} />
                        <span className="truncate">{t(type)}</span>
                    </span>
                ),
            };
        }),
    ];

    return <ChoiceSelect items={items} value={value} label={t('type')} name={name} size={size} onChange={onChange} />;
}

type TemplateProps = { value: string; onChange: (value: string) => void; label: string; size?: 'sm' | 'default' };

// NOTES-B27: the templates a note can start from, with "No template" first.
export function TemplateSelect({ value, onChange, label, size }: TemplateProps) {
    const t = useTranslations('notes');
    const items: Choice<string>[] = [
        { value: '', text: t('noTemplate'), label: t('noTemplate') },
        { value: 'meeting', text: t('templateMeeting'), label: t('templateMeeting') },
        { value: 'one_on_one', text: t('templateOneOnOne'), label: t('templateOneOnOne') },
    ];

    return <ChoiceSelect items={items} value={value} label={label} size={size} onChange={onChange} />;
}
