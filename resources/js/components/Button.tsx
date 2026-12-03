import type { ButtonHTMLAttributes } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's Button primitive (the two variants the sign-in pages use).
const base =
    'inline-flex h-9 shrink-0 items-center justify-center gap-1.5 rounded-full border border-transparent px-3 text-sm whitespace-nowrap transition-colors outline-none select-none focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-50 [&_svg]:size-4 [&_svg]:shrink-0';

const variants = {
    primary:
        'bg-primary text-primary-foreground hover:bg-[var(--primary-hover)] active:scale-[0.98] active:bg-[var(--primary-active)]',
    ghost: 'text-text-muted hover:bg-muted hover:text-text',
};

type Props = ButtonHTMLAttributes<HTMLButtonElement> & { variant?: keyof typeof variants };

export function Button({ variant = 'primary', className, type = 'button', ...props }: Props) {
    return <button type={type} className={cn(base, variants[variant], className)} {...props} />;
}
