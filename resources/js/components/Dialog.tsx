import { Dialog as DialogPrimitive } from '@base-ui/react/dialog';
import { X } from 'lucide-react';
import type { ComponentProps } from 'react';

import { cn } from '@/lib/cn';

import { Button } from './Button';

// Ported from Enan's dialog primitive, over Base UI. `sheet` rises from the bottom edge below
// 1024 px and is a centred dialog from there up.
export function Dialog(props: DialogPrimitive.Root.Props) {
    return <DialogPrimitive.Root data-slot="dialog" {...props} />;
}

export function DialogContent({
    className,
    children,
    sheet = false,
    closeLabel,
    ...props
}: DialogPrimitive.Popup.Props & {
    sheet?: boolean;
    /** Names the close button; `null` when what is inside has its own way out. */
    closeLabel: string | null;
}) {
    return (
        <DialogPrimitive.Portal data-slot="dialog-portal">
            <DialogPrimitive.Backdrop
                data-slot="dialog-overlay"
                className="fixed inset-0 isolate z-50 bg-scrim duration-100 data-closed:animate-out data-closed:fade-out-0 data-open:animate-in data-open:fade-in-0 supports-backdrop-filter:backdrop-blur-xs"
            />
            <DialogPrimitive.Popup
                data-slot="dialog-content"
                data-sheet={sheet || undefined}
                className={cn(
                    'fixed z-50 grid w-full max-w-[calc(100%-2rem)] gap-4 rounded-2xl bg-popover p-5 text-sm text-popover-foreground ring-1 ring-foreground/10 duration-100 outline-none data-closed:animate-out data-closed:fade-out-0 data-closed:zoom-out-95 data-open:animate-in data-open:fade-in-0 data-open:zoom-in-95 sm:max-w-sm',
                    sheet
                        ? 'start-0 end-0 bottom-0 max-w-none rounded-ee-none rounded-es-none pb-[max(16px,env(safe-area-inset-bottom))] lg:start-1/2 lg:end-auto lg:top-1/2 lg:bottom-auto lg:max-w-md lg:-translate-x-1/2 lg:-translate-y-1/2 lg:rounded-2xl lg:rtl:translate-x-1/2'
                        : 'start-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 rtl:translate-x-1/2',
                    className,
                )}
                {...props}
            >
                {children}
                {closeLabel !== null && (
                    <DialogPrimitive.Close
                        data-slot="dialog-close"
                        aria-label={closeLabel}
                        render={
                            <Button
                                variant="ghost"
                                size="icon-sm"
                                className="absolute end-3 top-3 rounded-full text-text-muted pointer-coarse:size-11"
                            />
                        }
                    >
                        <X aria-hidden={true} />
                    </DialogPrimitive.Close>
                )}
            </DialogPrimitive.Popup>
        </DialogPrimitive.Portal>
    );
}

export function DialogTitle({ className, ...props }: DialogPrimitive.Title.Props) {
    return (
        <DialogPrimitive.Title
            data-slot="dialog-title"
            className={cn('pe-8 text-base leading-snug font-semibold', className)}
            {...props}
        />
    );
}

export function DialogDescription({ className, ...props }: DialogPrimitive.Description.Props) {
    return (
        <DialogPrimitive.Description
            data-slot="dialog-description"
            className={cn('-mt-2 text-sm leading-relaxed text-muted-foreground', className)}
            {...props}
        />
    );
}

export function DialogFooter({ className, ...props }: ComponentProps<'div'>) {
    return (
        <div
            data-slot="dialog-footer"
            className={cn('flex flex-col-reverse gap-2 pt-2 sm:flex-row sm:justify-end', className)}
            {...props}
        />
    );
}
