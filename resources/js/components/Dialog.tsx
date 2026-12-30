import { Dialog as DialogPrimitive } from '@base-ui/react/dialog';
import { X } from 'lucide-react';
import { createContext, use, useRef, type ComponentProps, type RefObject } from 'react';
import { flushSync } from 'react-dom';

import { cn } from '@/lib/cn';

import { Button } from './Button';
import { useSheetDismiss } from './use-sheet-dismiss';

const Actions = createContext<RefObject<DialogPrimitive.Root.Actions | null> | null>(null);

// Ported from Enan's dialog primitive, over Base UI. `sheet` rises from the bottom edge below
// 1024 px and is a centred dialog from there up.
export function Dialog(props: DialogPrimitive.Root.Props) {
    const actions = useRef<DialogPrimitive.Root.Actions | null>(null);

    return (
        <Actions value={actions}>
            <DialogPrimitive.Root data-slot="dialog" actionsRef={actions} {...props} />
        </Actions>
    );
}

// EP-B59: the handle says the sheet can be pulled down, and where it is not drawn the sheet is not
// a sheet. The close button is the named way out.
function SheetHandle() {
    const actions = use(Actions);
    const handle = useRef<HTMLSpanElement>(null);
    const sheet = useRef<HTMLElement>(null);

    useSheetDismiss(sheet, {
        key: 'dialog',
        phone: () => handle.current !== null && getComputedStyle(handle.current).display !== 'none',
        // At once, so the sheet can tell whether it was closed or kept open.
        close: () => flushSync(() => actions?.current?.close()),
    });

    return (
        <span
            ref={(element) => {
                handle.current = element;
                sheet.current = element?.parentElement ?? null;
            }}
            aria-hidden={true}
            data-slot="sheet-handle"
            className="pointer-events-none absolute inset-x-0 top-1.5 z-10 mx-auto h-1 w-9 rounded-full bg-text/25 lg:hidden"
        />
    );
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
                className="fixed inset-0 isolate z-50 bg-scrim duration-100 supports-backdrop-filter:backdrop-blur-xs"
            />
            <DialogPrimitive.Popup
                data-slot="dialog-content"
                data-sheet={sheet || undefined}
                className={cn(
                    'fixed z-50 grid w-full max-w-[calc(100%-2rem)] gap-4 rounded-2xl bg-popover p-5 text-sm text-popover-foreground ring-1 ring-foreground/10 duration-100 outline-none sm:max-w-sm',
                    sheet
                        ? 'start-0 end-0 bottom-0 max-w-none rounded-ee-none rounded-es-none pb-[max(16px,env(safe-area-inset-bottom))] lg:start-1/2 lg:end-auto lg:top-1/2 lg:bottom-auto lg:max-w-md lg:-translate-x-1/2 lg:-translate-y-1/2 lg:rounded-2xl lg:rtl:translate-x-1/2'
                        : 'start-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 rtl:translate-x-1/2',
                    className,
                )}
                {...props}
            >
                {sheet && <SheetHandle />}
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
