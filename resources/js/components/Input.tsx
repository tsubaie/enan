import type { InputHTMLAttributes, Ref } from 'react';

import { cn } from '@/lib/cn';

import { useTypedDirection } from './typed-direction';

type Props = InputHTMLAttributes<HTMLInputElement> & { ref?: Ref<HTMLInputElement> };

// Ported from Enan's Input primitive. It runs in the direction of what is typed in it (EP-B45).
export function Input({ className, dir, ref, ...props }: Props) {
    const follow = useTypedDirection(ref, dir);

    return (
        <input
            ref={follow}
            dir={dir}
            data-slot="input"
            className={cn(
                'h-9 w-full min-w-0 rounded-control border border-input bg-transparent px-2.5 py-1 text-base transition-colors outline-none placeholder:text-text-muted focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:opacity-50 aria-invalid:border-destructive aria-invalid:ring-3 aria-invalid:ring-destructive/20 md:text-sm dark:bg-input/30',
                className,
            )}
            {...props}
        />
    );
}
