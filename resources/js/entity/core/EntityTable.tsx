import { ArrowDownUp } from 'lucide-react';
import { Fragment, type ReactNode } from 'react';
import { useTranslations } from 'use-intl';

import { Button } from '@/components/Button';
import { Checkbox } from '@/components/Checkbox';
import { cn } from '@/lib/cn';
import { useCount } from '@/lib/format';

import { GroupCount, groupSizes } from './EntityList';
import type { Column, Entity, Group, Selection } from './types';
import { rowMotionClass, useRowMotion } from './use-row-motion';

type Props<T extends Entity> = {
    /** The table's caption, for assistive technology. */
    title: string;
    items: T[];
    columns: Column<T>[];
    current: string | null;
    /** The order the list is in; empty is the module's own. */
    sort: string;
    changeSort: (sort: string) => void;
    group?: ((item: T) => Group | null) | undefined;
    partial?: boolean;
    pending?: boolean;
    selection?: Selection | undefined;
    /** A row's own control, in a cell before the columns (EP-B20). */
    lead?: ((item: T) => ReactNode) | undefined;
    name: (item: T) => string;
    open: (id: string) => void;
};

// Ported from Enan's EntityTable (EP-B29): the same records as a table, for reading down a column
// rather than across a row. It is a real table (a caption, a header row, one row header per record)
// because that is what lets a screen reader say which column a cell belongs to.
//
// The whole row opens the record, but only one thing in it is focusable: the control in the row
// header, stretched over the row by a pseudo-element (`.entity-table-open`). Controls that belong
// to the record rather than to opening it, such as the selection box, sit above that overlay.
//
// The column widths are declared lengths with `table-layout: fixed`, so nothing the reader does
// moves a column, and the table scrolls sideways in its own frame once the columns reach their floor.
export function EntityTable<T extends Entity>(props: Props<T>) {
    const { items, columns, selection } = props;
    const rows = useRowMotion(items, props.pending ?? false);
    const sizes = groupSizes(items, props.group);
    const count = useCount();
    const headed = new Set<string>();
    // The selection box takes the leading cell while rows are being selected.
    const leading = selection !== undefined || props.lead !== undefined;
    const span = columns.length + (leading ? 1 : 0);
    const lastGroup = items.at(-1) === undefined ? undefined : props.group?.(items.at(-1) as T)?.key;

    return (
        <div className="entity-table-frame mx-3 mb-3 overflow-x-auto rounded-2xl border @lg:ms-0 @lg:me-6">
            <table className="w-full min-w-[44rem] table-fixed border-collapse text-sm">
                <caption className="sr-only">{props.title}</caption>
                <colgroup>
                    {leading && <col className="w-11" />}
                    {columns.map((column) => (
                        <col
                            key={column.key}
                            className={column.primary ? 'w-[22rem]' : column.numeric ? 'w-[7rem]' : 'w-[10rem]'}
                        />
                    ))}
                </colgroup>
                <thead>
                    <tr className="border-b">
                        {leading && <th scope="col" className="w-11" />}
                        {columns.map((column) => (
                            <ColumnHead key={column.key} column={column} sort={props.sort} change={props.changeSort} />
                        ))}
                    </tr>
                </thead>
                <tbody>
                    {rows.map((row) => {
                        const group = row.leaving ? null : (props.group?.(row.item) ?? null);
                        const heads = group !== null && !headed.has(group.key);
                        const size = group ? sizes.get(group.key) : undefined;

                        if (group) {
                            headed.add(group.key);
                        }

                        return (
                            <Fragment key={row.item.id}>
                                {heads && group && (
                                    // EP-B14: the heading is a row spanning every column, so the
                                    // grouping sits inside the table it groups.
                                    <tr>
                                        <th
                                            scope="colgroup"
                                            colSpan={span}
                                            className="border-b bg-surface-raised/60 px-3 py-1.5 text-start text-[11px] font-semibold tracking-wider text-text-muted uppercase"
                                        >
                                            <span className="flex items-center gap-2">
                                                {group.heading}
                                                {size !== undefined && !(props.partial && group.key === lastGroup) && (
                                                    <GroupCount size={count(size)} />
                                                )}
                                            </span>
                                        </th>
                                    </tr>
                                )}
                                <TableRow {...props} item={row.item} leaving={row.leaving} entering={row.entering} />
                            </Fragment>
                        );
                    })}
                </tbody>
            </table>
        </div>
    );
}

// EP-B31: a column that maps to one of the module's sorts orders by it from its own header.
// Pressing the column already ordering by returns to the module's default, so the control is its
// own undo. `aria-sort` says `other`: these are named orders owned by the module, and some of them
// have no single direction to claim.
function ColumnHead<T>({ column, sort, change }: { column: Column<T>; sort: string; change: (sort: string) => void }) {
    const active = column.sort !== undefined && sort === column.sort;
    const head = cn(
        'truncate px-3 py-2 text-xs font-medium whitespace-nowrap text-text-muted',
        column.numeric ? 'text-end' : 'text-start',
    );

    if (column.sort === undefined) {
        return (
            <th scope="col" className={head}>
                {column.head}
            </th>
        );
    }

    return (
        <th scope="col" aria-sort={active ? 'other' : 'none'} className={cn(head, 'p-0')}>
            <Button
                variant="ghost"
                size="sm"
                className={cn(
                    'h-auto w-full min-w-0 rounded-none px-3 py-2 text-xs font-medium text-text-muted',
                    column.numeric ? 'justify-end' : 'justify-start',
                    active && 'text-text',
                )}
                onClick={() => change(active ? '' : (column.sort ?? ''))}
            >
                <span className="truncate">{column.head}</span>
                <ArrowDownUp className={cn('size-3 shrink-0', !active && 'opacity-0')} aria-hidden={true} />
            </Button>
        </th>
    );
}

function TableRow<T extends Entity>({
    item,
    leaving,
    entering,
    columns,
    current,
    selection,
    lead,
    name,
    open,
}: Props<T> & { item: T; leaving: boolean; entering: boolean }) {
    const t = useTranslations('common');
    const isCurrent = !leaving && current === item.id;

    return (
        <tr
            className={cn(
                'entity-row relative border-b transition-colors hover:bg-surface-raised/50',
                rowMotionClass({ leaving, entering }),
            )}
            data-current={isCurrent ? '' : undefined}
            inert={leaving}
        >
            {selection && (
                <td className="relative z-10 w-11 ps-3">
                    <Checkbox
                        className="entity-check"
                        aria-label={t('selectItem', { name: name(item) })}
                        checked={selection.selected.includes(item.id)}
                        onCheckedChange={(checked) => selection.toggle(item.id, checked)}
                    />
                </td>
            )}
            {!selection && lead && <td className="relative z-10 w-11 ps-3">{lead(item)}</td>}
            {columns.map((column) =>
                column.primary ? (
                    <th key={column.key} scope="row" className="px-3 py-2 text-start font-normal">
                        <Button
                            variant="ghost"
                            data-row-id={leaving ? undefined : item.id}
                            aria-current={isCurrent ? 'true' : undefined}
                            className="entity-table-open h-auto min-h-11 w-full min-w-0 justify-start rounded-none px-0 py-1 text-start whitespace-normal hover:bg-transparent active:bg-transparent dark:hover:bg-transparent"
                            onClick={() => open(item.id)}
                        >
                            {column.cell(item)}
                        </Button>
                    </th>
                ) : (
                    <td
                        key={column.key}
                        className={cn(
                            'px-3 py-2 align-middle',
                            column.numeric ? 'text-end tabular-nums' : 'text-start',
                        )}
                    >
                        {column.cell(item)}
                    </td>
                ),
            )}
        </tr>
    );
}
