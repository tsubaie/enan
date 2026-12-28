import { Select as SelectPrimitive } from '@base-ui/react/select';
import { CheckIcon, ChevronDownIcon } from 'lucide-react';
import type { ReactNode } from 'react';

import { cn } from '@/lib/cn';

// Ported from Enan's select primitive, over Base UI.
export function Select<Value, Multiple extends boolean | undefined = false>(
    props: SelectPrimitive.Root.Props<Value, Multiple>,
) {
    return <SelectPrimitive.Root data-slot="select" {...props} />;
}

/** The look of a field that opens a list, shared with ChoiceSelect's searchable one. */
export const selectTrigger =
    "flex min-h-9 w-full min-w-0 items-center justify-between gap-2 rounded-control border border-input bg-transparent px-2.5 py-1 text-sm whitespace-nowrap transition-colors outline-none select-none hover:bg-muted/50 focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:cursor-not-allowed disabled:opacity-50 aria-invalid:border-destructive data-[size=sm]:min-h-7 data-[size=sm]:px-2 data-[size=sm]:text-xs dark:bg-input/30 dark:hover:bg-input/50 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4";

export function SelectTrigger({
    className,
    size = 'default',
    children,
    ...props
}: SelectPrimitive.Trigger.Props & { size?: 'sm' | 'default' }) {
    return (
        <SelectPrimitive.Trigger
            data-slot="select-trigger"
            data-size={size}
            className={cn(selectTrigger, className)}
            {...props}
        >
            <span className="flex min-w-0 flex-1 items-center gap-2 truncate">{children}</span>
            <SelectPrimitive.Icon
                data-slot="select-icon"
                render={<ChevronDownIcon className="size-4 text-muted-foreground" />}
            />
        </SelectPrimitive.Trigger>
    );
}

export function SelectValue(props: SelectPrimitive.Value.Props) {
    // Allowed to shrink inside the trigger, so a label too long for it ends in an ellipsis.
    return <SelectPrimitive.Value data-slot="select-value" className="min-w-0 truncate" {...props} />;
}

export function SelectContent({
    className,
    children,
    side = 'bottom',
    align = 'start',
    sideOffset = 4,
    alignItemWithTrigger = false,
    ...props
}: SelectPrimitive.Popup.Props &
    Pick<SelectPrimitive.Positioner.Props, 'side' | 'align' | 'sideOffset' | 'alignItemWithTrigger'>) {
    return (
        <SelectPrimitive.Portal>
            <SelectPrimitive.Positioner
                data-slot="select-positioner"
                side={side}
                align={align}
                sideOffset={sideOffset}
                alignItemWithTrigger={alignItemWithTrigger}
                className="isolate z-50"
            >
                <SelectPrimitive.Popup
                    data-slot="select-content"
                    className={cn(
                        'relative max-h-(--available-height) min-w-(--anchor-width) overflow-x-hidden overflow-y-auto rounded-2xl bg-popover p-1.5 text-sm text-popover-foreground shadow-lg ring-1 ring-foreground/10 outline-none',
                        className,
                    )}
                    {...props}
                >
                    <SelectPrimitive.List data-slot="select-list">{children}</SelectPrimitive.List>
                </SelectPrimitive.Popup>
            </SelectPrimitive.Positioner>
        </SelectPrimitive.Portal>
    );
}

export function SelectGroup({ label, children }: { label: string; children: ReactNode }) {
    return (
        <SelectPrimitive.Group data-slot="select-group">
            <SelectPrimitive.GroupLabel className="px-2.5 pt-2 pb-1 text-xs font-medium text-muted-foreground">
                {label}
            </SelectPrimitive.GroupLabel>
            {children}
        </SelectPrimitive.Group>
    );
}

export function SelectItem({ className, children, ...props }: SelectPrimitive.Item.Props) {
    return (
        <SelectPrimitive.Item
            data-slot="select-item"
            className={cn(
                "relative flex min-h-11 w-full cursor-pointer items-center gap-2 rounded-xl py-2 ps-2.5 pe-9 text-sm outline-none select-none data-disabled:pointer-events-none data-disabled:opacity-50 data-highlighted:bg-muted data-highlighted:text-foreground [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
                className,
            )}
            {...props}
        >
            <SelectPrimitive.ItemText data-slot="select-item-text" className="flex items-center gap-2">
                {children}
            </SelectPrimitive.ItemText>
            <SelectPrimitive.ItemIndicator
                data-slot="select-item-indicator"
                className="absolute end-2.5 flex size-4 items-center justify-center text-accent"
            >
                <CheckIcon className="size-4" />
            </SelectPrimitive.ItemIndicator>
        </SelectPrimitive.Item>
    );
}
