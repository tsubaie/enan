import type { ButtonHTMLAttributes } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's Button primitive. The slot name is what the entity toolbar's styles target.
const base =
    'inline-flex shrink-0 items-center justify-center gap-1.5 rounded-full border border-transparent text-sm whitespace-nowrap transition-colors outline-none select-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0';

const variants = {
    primary:
        'bg-primary text-primary-foreground hover:bg-[var(--primary-hover)] active:scale-[0.98] active:bg-[var(--primary-active)]',
    outline: 'border-border bg-transparent hover:bg-muted hover:text-text',
    ghost: 'text-text-muted hover:bg-muted hover:text-text',
};

const sizes = {
    default: 'h-9 px-3',
    'icon-sm': 'size-8',
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: keyof typeof variants;
    size?: keyof typeof sizes;
};

export function Button({ variant = 'primary', size = 'default', className, type = 'button', ...props }: Props) {
    return (
        <button
            type={type}
            data-slot="button"
            className={cn(base, variants[variant], sizes[size], className)}
            {...props}
        />
    );
}
