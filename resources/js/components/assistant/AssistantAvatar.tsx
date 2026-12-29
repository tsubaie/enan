import { Bot } from 'lucide-react';

import { cn } from '@/lib/cn';

export type AssistantAvatarStyle = 'neutral' | 'male' | 'female';

const containerSizes = {
    sm: 'size-8',
    md: 'size-10',
    lg: 'size-12',
} as const;

const iconSizes = {
    sm: 'size-4',
    md: 'size-5',
    lg: 'size-6',
} as const;

const radiusBySize = {
    sm: 'rounded-full',
    md: 'rounded-full',
    lg: 'rounded-2xl',
} as const;

type Props = {
    variant?: AssistantAvatarStyle | undefined;
    size?: keyof typeof containerSizes;
    className?: string;
};

/**
 * Pure Executive Assistant avatar supporting three workspace-selectable styles:
 * `neutral` (Robot emblem), `male` (executive portrait), and `female` (executive portrait).
 */
export function AssistantAvatar({ variant = 'neutral', size = 'sm', className }: Props) {
    const base = cn(
        'relative flex shrink-0 items-center justify-center overflow-hidden ring-1 ring-inset',
        containerSizes[size],
        radiusBySize[size],
        className,
    );

    if (variant === 'male') {
        return (
            <span
                aria-hidden={true}
                data-avatar-variant="male"
                className={cn(
                    base,
                    'bg-gradient-to-br from-sky-500/20 via-indigo-500/25 to-slate-700/30 ring-sky-400/35',
                )}
            >
                <svg viewBox="0 0 40 40" className="size-full" fill="none" aria-hidden={true}>
                    {/* Suit shoulders */}
                    <path
                        d="M7 40C7.8 31.8 13.1 27.5 20 27.5C26.9 27.5 32.2 31.8 33 40H7Z"
                        fill="currentColor"
                        className="text-slate-600 dark:text-slate-300/90"
                    />
                    {/* Crisp shirt V + tie accent */}
                    <path d="M16.5 27.8L20 34.5L23.5 27.8H16.5Z" fill="#E2E8F0" fillOpacity="0.92" />
                    <path d="M19.1 29.2L20 35.8L20.9 29.2L20 28.2L19.1 29.2Z" fill="#38BDF8" />
                    {/* Neck */}
                    <rect x="17.5" y="23.5" width="5" height="5" rx="2" fill="#E2B99B" />
                    {/* Head */}
                    <circle cx="20" cy="17.5" r="7.2" fill="#F1C9AB" />
                    {/* Short executive hair */}
                    <path
                        d="M12.6 16.5C12.6 11.8 15.8 8.8 20.1 8.8C24.5 8.8 27.5 11.6 27.5 16.3C26.5 14 24.4 12.7 20.5 12.7C16.8 12.7 14.3 14.1 12.6 16.5Z"
                        fill="#1E293B"
                    />
                    {/* Subtle eyes */}
                    <circle cx="17.5" cy="17.8" r="0.9" fill="#1E293B" />
                    <circle cx="22.5" cy="17.8" r="0.9" fill="#1E293B" />
                    {/* Warm composed smile */}
                    <path
                        d="M17.8 21.1C18.5 21.8 21.5 21.8 22.2 21.1"
                        stroke="#8C5A3C"
                        strokeWidth="1.15"
                        strokeLinecap="round"
                    />
                </svg>
            </span>
        );
    }

    if (variant === 'female') {
        return (
            <span
                aria-hidden={true}
                data-avatar-variant="female"
                className={cn(
                    base,
                    'bg-gradient-to-br from-violet-500/20 via-indigo-500/20 to-rose-400/25 ring-violet-400/35',
                )}
            >
                <svg viewBox="0 0 40 40" className="size-full" fill="none" aria-hidden={true}>
                    {/* Back hair silhouette */}
                    <path
                        d="M11 18.5C11 11.8 14.7 8.4 20 8.4C25.3 8.4 29 11.8 29 18.5V27.5C29 29.5 27.4 31 25.5 31H14.5C12.6 31 11 29.5 11 27.5V18.5Z"
                        fill="#1E1B4B"
                    />
                    {/* Blazer shoulders */}
                    <path
                        d="M7.5 40C8.4 32 13.4 27.8 20 27.8C26.6 27.8 31.6 32 32.5 40H7.5Z"
                        fill="currentColor"
                        className="text-indigo-500/85 dark:text-violet-300/90"
                    />
                    {/* Inner blouse */}
                    <path d="M16.6 28.2L20 34.5L23.4 28.2H16.6Z" fill="#F8FAFC" fillOpacity="0.92" />
                    {/* Neck */}
                    <rect x="17.7" y="23.5" width="4.6" height="5" rx="2" fill="#E6BE9F" />
                    {/* Face */}
                    <circle cx="20" cy="17.8" r="6.8" fill="#F4CEB2" />
                    {/* Side-swept fringe */}
                    <path
                        d="M13 17C13.3 12.2 16.3 9.2 20 9.2C23.9 9.2 26.8 12.2 27 17C25.3 14.6 23 13.3 19.6 13.2C16.8 13.1 14.6 14.5 13 17Z"
                        fill="#1E1B4B"
                    />
                    {/* Subtle eyes */}
                    <circle cx="17.6" cy="18.1" r="0.9" fill="#1E1B4B" />
                    <circle cx="22.4" cy="18.1" r="0.9" fill="#1E1B4B" />
                    {/* Warm composed smile */}
                    <path
                        d="M17.8 21.3C18.6 22 21.4 22 22.2 21.3"
                        stroke="#9A5B47"
                        strokeWidth="1.15"
                        strokeLinecap="round"
                    />
                </svg>
            </span>
        );
    }

    return (
        <span
            aria-hidden={true}
            data-avatar-variant="neutral"
            className={cn(
                base,
                'bg-gradient-to-br from-indigo-500/25 via-sky-500/20 to-cyan-400/25 ring-indigo-400/35',
            )}
        >
            <Bot className={cn(iconSizes[size], 'text-sky-300')} strokeWidth={1.8} aria-hidden={true} />
        </span>
    );
}
