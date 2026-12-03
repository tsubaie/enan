import type { TextareaHTMLAttributes } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's Textarea primitive: it grows with its content.
export function Textarea({ className, ...props }: TextareaHTMLAttributes<HTMLTextAreaElement>) {
    return (
        <textarea
            data-slot="textarea"
            className={cn(
                'block field-sizing-content min-h-16 w-full rounded-lg border border-input bg-transparent px-2.5 py-2 text-base transition-colors outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 md:text-sm dark:bg-input/30',
                className,
            )}
            {...props}
        />
    );
}
