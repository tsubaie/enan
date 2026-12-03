import { ChoiceSelect } from '@/components/ChoiceSelect';
import { DatePicker } from '@/components/DatePicker';

import type { Facet } from './types';

type Props = {
    facets: Facet[];
    /** The value each facet holds; empty when it is not narrowing the list. */
    values: Record<string, string>;
    change: (key: string, value: string) => void;
};

// Ported from Enan's EntityFacets: the contents of the Filter dialog. Each facet is one choice over
// one URL key, and they combine with AND. EP-B33: the dialog narrows the list; from 1024 px it does
// not also carry the sort, which lives in the bar.
export function EntityFacets({ facets, values, change }: Props) {
    return (
        <div className="grid gap-3 empty:hidden">
            {facets.map((facet) => (
                <div key={facet.key} className="grid min-w-0 gap-1 text-sm text-text-muted">
                    <span>{facet.label}</span>
                    {facet.kind === 'date' ? (
                        // EP-B42: one day under one key; no day is the facet cleared.
                        <DatePicker
                            label={facet.label}
                            today={facet.today}
                            clearable={true}
                            value={values[facet.key] || null}
                            onChange={(day) => change(facet.key, day ?? '')}
                        />
                    ) : (
                        <ChoiceSelect
                            label={facet.label}
                            value={values[facet.key] ?? ''}
                            items={facet.options.map((option) => ({ ...option, text: option.label }))}
                            onChange={(value) => change(facet.key, value)}
                        />
                    )}
                </div>
            ))}
        </div>
    );
}
