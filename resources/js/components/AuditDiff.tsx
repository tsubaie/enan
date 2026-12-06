import { ArrowRight } from 'lucide-react';
import { useMessages } from 'use-intl';

export type FieldDiff = { from?: string | null; to?: string | null };
export type AuditChanges = Record<string, FieldDiff>;

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/iu;

export function changesOf(details: Record<string, unknown> | null | undefined): AuditChanges | null {
    const raw = details?.changes;

    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
        return null;
    }

    const entries = Object.entries(raw as Record<string, unknown>).filter(
        (entry): entry is [string, FieldDiff] =>
            Boolean(entry[1]) && typeof entry[1] === 'object' && !Array.isArray(entry[1]),
    );

    return entries.length > 0 ? Object.fromEntries(entries) : null;
}

function useFormatValue() {
    const messages = useMessages() as Record<string, Record<string, unknown> | undefined>;

    return (raw: string | null | undefined) => {
        if (!raw || UUID.test(raw)) {
            return null;
        }

        // Resolve known enum codes (status, priority, scope, kind) against loaded namespaces.
        for (const ns of ['tasks', 'committees', 'notes', 'kpis', 'common', 'admin']) {
            const val = messages[ns]?.[raw];

            if (typeof val === 'string') {
                return val;
            }
        }

        return raw;
    };
}

/** Clear inline before/after badges for an audited change (add, edit, or delete). */
export function AuditDiff({ changes }: { changes: AuditChanges | null | undefined }) {
    const format = useFormatValue();

    if (!changes) {
        return null;
    }

    const entries = Object.entries(changes)
        .map(([field, diff]) => [field, { from: format(diff.from), to: format(diff.to) }] as const)
        .filter(([, diff]) => diff.from || diff.to);

    if (entries.length === 0) {
        return null;
    }

    const showField = entries.length > 1;

    return (
        <ul className="mt-1.5 flex flex-wrap gap-1.5">
            {entries.map(([field, { from, to }]) => (
                <li key={field} className="inline-flex max-w-full flex-wrap items-center gap-1.5 text-xs">
                    {showField && <span className="text-[11px] font-medium text-text-muted">{field}</span>}
                    {from && to ? (
                        <>
                            <span className="inline-flex max-w-44 items-center rounded-md bg-danger/10 px-2 py-0.5 text-danger/85 line-through">
                                <bdi dir="auto" className="truncate">
                                    {from}
                                </bdi>
                            </span>
                            <ArrowRight
                                className="size-3.5 shrink-0 text-text-muted/60 rtl:rotate-180"
                                aria-hidden={true}
                            />
                            <span className="inline-flex max-w-44 items-center rounded-md bg-success/10 px-2 py-0.5 font-medium text-success">
                                <bdi dir="auto" className="truncate">
                                    {to}
                                </bdi>
                            </span>
                        </>
                    ) : to ? (
                        <span className="inline-flex max-w-56 items-center gap-1 rounded-md bg-success/10 px-2 py-0.5 font-medium text-success">
                            <span aria-hidden={true}>+</span>
                            <bdi dir="auto" className="truncate">
                                {to}
                            </bdi>
                        </span>
                    ) : (
                        <span className="inline-flex max-w-56 items-center gap-1 rounded-md bg-danger/10 px-2 py-0.5 text-danger/85">
                            <span aria-hidden={true}>−</span>
                            <bdi dir="auto" className="truncate line-through">
                                {from}
                            </bdi>
                        </span>
                    )}
                </li>
            ))}
        </ul>
    );
}
