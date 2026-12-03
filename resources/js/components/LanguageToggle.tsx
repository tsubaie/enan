import { useId, type KeyboardEvent } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's LanguageToggle: a radio group of two flags, each option named in its own
// language so a reader who cannot read the current one can still find theirs. It is a leaf
// (ADR 0085): the names, the current language and what choosing does all arrive as properties.
export type Language = 'en' | 'ar';

const order: Language[] = ['en', 'ar'];
const flags = { en: UnitedKingdomFlag, ar: SaudiArabiaFlag };

type Props = {
    current: Language;
    label: string;
    names: Record<Language, string>;
    pending: boolean;
    onChoose: (language: Language) => void;
};

export function LanguageToggle({ current, label, names, pending, onChoose }: Props) {
    const choose = (language: Language) => {
        if (language === current || pending) return;
        onChoose(language);
    };

    // Selection follows focus, as in any radio group; with two options every arrow means "the other".
    const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
        if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) return;
        event.preventDefault();
        const next = (index + 1) % order.length;
        const language = order[next];
        if (!language) return;
        event.currentTarget.parentElement?.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
        choose(language);
    };

    return (
        <div
            role="radiogroup"
            aria-label={label}
            aria-busy={pending}
            className="flex items-center gap-0.5 rounded-full border bg-surface/40 p-0.5"
        >
            {order.map((language, index) => {
                const Flag = flags[language];
                const checked = language === current;

                return (
                    <button
                        key={language}
                        type="button"
                        role="radio"
                        aria-checked={checked}
                        aria-disabled={pending || undefined}
                        aria-label={names[language]}
                        lang={language}
                        tabIndex={checked ? 0 : -1}
                        onClick={() => choose(language)}
                        onKeyDown={(event) => onKeyDown(event, index)}
                        className={cn(
                            'grid size-8 place-items-center rounded-full outline-none transition-[background-color,opacity] pointer-coarse:size-11',
                            'focus-visible:ring-3 focus-visible:ring-ring/50',
                            checked ? 'bg-muted' : 'opacity-70 hover:bg-muted hover:opacity-100',
                        )}
                    >
                        <Flag />
                    </button>
                );
            })}
        </div>
    );
}

const flagClass = 'size-5 shrink-0 overflow-hidden rounded-full ring-1 ring-border';

function UnitedKingdomFlag() {
    const clip = `uk${useId().replace(/[^\w-]/gu, '')}`;

    return (
        <svg viewBox="15 0 30 30" aria-hidden={true} focusable="false" className={flagClass}>
            <clipPath id={clip}>
                <path d="M30 15h30v15zv15H0zH0V0zV0h30z" />
            </clipPath>
            <rect width="60" height="30" fill="var(--flag-uk-blue)" />
            <path d="M0 0l60 30m0-30L0 30" stroke="var(--flag-white)" strokeWidth="6" />
            <path d="M0 0l60 30m0-30L0 30" stroke="var(--flag-uk-red)" strokeWidth="4" clipPath={`url(#${clip})`} />
            <path d="M30 0v30M0 15h60" stroke="var(--flag-white)" strokeWidth="10" />
            <path d="M30 0v30M0 15h60" stroke="var(--flag-uk-red)" strokeWidth="6" />
        </svg>
    );
}

function SaudiArabiaFlag() {
    return (
        <svg viewBox="0 0 30 30" aria-hidden={true} focusable="false" className={flagClass}>
            <rect width="30" height="30" fill="var(--flag-sa-green)" />
            <g fill="none" stroke="var(--flag-white)" strokeLinecap="round" strokeWidth="1.3">
                <path d="M7 14.5c1.5 1.2 3 1.2 4 0s2.5-1.2 4 0 2.5 1.2 4 0 2.5-1.2 4 0" />
                <path d="M9 13V9.5M13 13V10.5M16.5 13V9M20.5 13V10.5" />
                <path d="M6.5 19.5c3 .9 10 .9 14.5 0" />
                <path d="M21 18v3M21 19.5h2.5" />
            </g>
        </svg>
    );
}
