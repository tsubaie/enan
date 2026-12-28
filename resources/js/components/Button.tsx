import type { ButtonHTMLAttributes } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's Button primitive. The slot name is what the entity toolbar's styles target;
// `press` (tokens.css) is how every button answers a press.
const base =
    'app-button inline-flex shrink-0 items-center justify-center gap-2 rounded-button font-semibold border border-transparent text-sm whitespace-nowrap press outline-none select-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*=size-])]:size-4';

const variants = {
    primary:
        'action-button bg-primary text-primary-foreground hover:bg-[var(--primary-hover)] active:bg-[var(--primary-active)]',
    outline:
        'border-border bg-background hover:bg-muted hover:text-foreground aria-expanded:bg-muted aria-expanded:text-foreground dark:border-input dark:bg-input/30 dark:hover:bg-input/50',
    secondary:
        'bg-secondary text-secondary-foreground hover:bg-[color-mix(in_oklch,var(--secondary),var(--foreground)_5%)] aria-expanded:bg-secondary aria-expanded:text-secondary-foreground',
    ghost: 'text-text-muted hover:bg-muted hover:text-text aria-expanded:bg-muted aria-expanded:text-text dark:hover:bg-muted/50',
};

const sizes = {
    default: 'h-10 gap-2.5 px-4',
    sm: 'h-7 gap-1 px-2.5 text-[0.8rem] [&_svg:not([class*=size-])]:size-3.5',
    icon: 'size-9 p-0',
    'icon-xs': 'size-6 [&_svg:not([class*=size-])]:size-3',
    'icon-sm': 'size-8 rounded-control p-0',
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & {
    variant?: keyof typeof variants;
    size?: keyof typeof sizes;
};

/** A button's look for what is a link, such as an Inertia `<Link>` in a page. */
export function buttonClass(variant: keyof typeof variants = 'primary', size: keyof typeof sizes = 'default') {
    return cn(base, variants[variant], sizes[size]);
}

export function Button({ variant = 'primary', size = 'default', className, type = 'button', ...props }: Props) {
    return (
        <button
            type={type}
            data-slot="button"
            data-size={size}
            className={cn(base, variants[variant], sizes[size], className)}
            {...props}
        />
    );
}
