import { ChevronDown } from 'lucide-react';
import { useId, useState, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { cn } from '@/lib/cn';

import type { AiProviderId } from './ai-types';

export const ALL_PROVIDERS: AiProviderId[] = [
    'openai',
    'gemini',
    'openrouter',
    'anthropic',
    'elevenlabs',
    'ollama',
    'openai_compatible',
];

/** Each does every job here: writing, recordings, search and voice calls. */
export const RECOMMENDED_PROVIDERS: AiProviderId[] = ['openai', 'gemini'];

export const PROVIDER_LABELS: Record<AiProviderId, string> = {
    openrouter: 'OpenRouter',
    openai: 'OpenAI',
    anthropic: 'Anthropic',
    gemini: 'Google Gemini',
    elevenlabs: 'ElevenLabs',
    ollama: 'Ollama (Local)',
    openai_compatible: 'OpenAI-compatible',
};

export const panelCard = 'entity-surface grid gap-4 rounded-2xl border border-border/60 bg-bg/50 p-5';

export function isSelfHosted(provider: AiProviderId) {
    return provider === 'ollama' || provider === 'openai_compatible';
}

export function useAiErrorLabel() {
    const t = useTranslations('admin');

    return (code: string | undefined, fallback: string) => {
        if (!code) return undefined;
        try {
            return t(`aiError_${code}` as never);
        } catch {
            return fallback;
        }
    };
}

export function TextAction({ onClick, children }: { onClick: () => void; children: ReactNode }) {
    return (
        <Button type="button" variant="ghost" size="sm" className="justify-self-start px-2" onClick={onClick}>
            {children}
        </Button>
    );
}

/** What few come for, folded away. */
export function Disclosure({
    label,
    initiallyOpen = false,
    children,
}: {
    label: string;
    initiallyOpen?: boolean;
    children: ReactNode;
}) {
    const [open, setOpen] = useState(initiallyOpen);

    return (
        <div>
            <button
                type="button"
                aria-expanded={open}
                onClick={() => setOpen(!open)}
                className="flex min-h-12 w-full cursor-pointer items-center justify-between gap-2 px-4 text-start text-sm font-medium text-text outline-none focus-visible:ring-3 focus-visible:ring-ring/50 focus-visible:ring-inset"
            >
                {label}
                <ChevronDown
                    className={cn('size-4 shrink-0 text-text-muted transition-transform', open && 'rotate-180')}
                    aria-hidden={true}
                />
            </button>
            {open && children}
        </div>
    );
}

export function SwitchRow({
    label,
    hint,
    checked,
    disabled,
    onChange,
}: {
    label: string;
    hint: string;
    checked: boolean;
    disabled: boolean;
    onChange: (checked: boolean) => void;
}) {
    const hintId = useId();

    return (
        <div className="flex items-center justify-between gap-6 px-4 py-4">
            <div className="grid gap-1">
                <span className="text-nav font-medium text-text">{label}</span>
                <span id={hintId} className="text-sm leading-relaxed text-text-muted">
                    {hint}
                </span>
            </div>
            <Checkbox
                aria-label={label}
                aria-describedby={hintId}
                checked={checked}
                disabled={disabled}
                onCheckedChange={onChange}
            />
        </div>
    );
}
