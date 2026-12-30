import { Tabs as TabsPrimitive } from '@base-ui/react/tabs';

import { cn } from '@/lib/cn';

/** Parts of one page, one in sight at a time. What is typed in the others stays: they are hidden, not removed. */
export function Tabs({ className, ...props }: TabsPrimitive.Root.Props) {
    return <TabsPrimitive.Root className={cn('grid min-w-0 gap-5', className)} {...props} />;
}

export function TabsList({ className, ...props }: TabsPrimitive.List.Props) {
    return (
        <TabsPrimitive.List
            activateOnFocus={true}
            className={cn('flex w-full gap-0.5 rounded-full border bg-bg/50 p-0.5 sm:w-fit', className)}
            {...props}
        />
    );
}

export function TabsTab({ className, ...props }: TabsPrimitive.Tab.Props) {
    return (
        <TabsPrimitive.Tab
            className={cn(
                'min-h-10 flex-1 cursor-pointer rounded-full px-3 text-sm font-medium whitespace-nowrap text-text-muted transition-colors outline-none hover:text-text focus-visible:ring-3 focus-visible:ring-ring/50 aria-selected:bg-text/12 aria-selected:text-text sm:px-5',
                className,
            )}
            {...props}
        />
    );
}

export function TabsPanel({ className, ...props }: TabsPrimitive.Panel.Props) {
    return (
        <TabsPrimitive.Panel
            keepMounted={true}
            className={cn('min-w-0 outline-none focus-visible:ring-3 focus-visible:ring-ring/50', className)}
            {...props}
        />
    );
}
