import { Menu as MenuPrimitive } from '@base-ui/react/menu';

import { cn } from '@/lib/cn';

// A short list of actions behind one button, over Base UI. It shares the select's popup surface.
export function Menu(props: MenuPrimitive.Root.Props) {
    return <MenuPrimitive.Root {...props} />;
}

export function MenuTrigger(props: MenuPrimitive.Trigger.Props) {
    return <MenuPrimitive.Trigger data-slot="menu-trigger" {...props} />;
}

export function MenuContent({
    className,
    side = 'bottom',
    align = 'end',
    sideOffset = 4,
    anchor,
    ...props
}: MenuPrimitive.Popup.Props & Pick<MenuPrimitive.Positioner.Props, 'side' | 'align' | 'sideOffset' | 'anchor'>) {
    return (
        <MenuPrimitive.Portal>
            <MenuPrimitive.Positioner
                anchor={anchor}
                side={side}
                align={align}
                sideOffset={sideOffset}
                className="isolate z-50"
            >
                <MenuPrimitive.Popup
                    data-slot="menu-content"
                    className={cn(
                        'min-w-44 rounded-xl bg-popover p-1 text-sm text-popover-foreground shadow-lg ring-1 ring-foreground/10 outline-none',
                        className,
                    )}
                    {...props}
                />
            </MenuPrimitive.Positioner>
        </MenuPrimitive.Portal>
    );
}

export function MenuItem({ className, tone, ...props }: MenuPrimitive.Item.Props & { tone?: 'danger' }) {
    return (
        <MenuPrimitive.Item
            data-slot="menu-item"
            className={cn(
                'flex w-full cursor-default items-center gap-2 rounded-lg px-2.5 py-2 text-sm outline-none select-none data-disabled:pointer-events-none data-disabled:opacity-50 data-highlighted:bg-muted [&_svg]:size-4 [&_svg]:shrink-0',
                tone === 'danger' && 'text-danger',
                className,
            )}
            {...props}
        />
    );
}
