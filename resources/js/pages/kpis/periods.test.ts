import { describe, expect, it } from 'vite-plus/test';

import { periodOf, shiftPeriod, trendSpan } from './periods';

describe('periods', () => {
    it('KPIS-B02: a day falls in the period its cadence names', () => {
        expect(periodOf('2026-08-10', 'quarterly')).toEqual({ year: 2026, period: 3 });
        expect(periodOf('2026-12-31', 'monthly')).toEqual({ year: 2026, period: 12 });
        expect(periodOf('2026-01-01', 'annual')).toEqual({ year: 2026, period: 1 });
        expect(shiftPeriod({ year: 2026, period: 1 }, -1, 'quarterly')).toEqual({ year: 2025, period: 4 });
        expect(shiftPeriod({ year: 2026, period: 12 }, 1, 'monthly')).toEqual({ year: 2027, period: 1 });
    });

    it('KPIS-B05: a trend runs from the oldest mark to the last planned period of this year', () => {
        const span = trendSpan(
            '2026-08-10',
            'quarterly',
            ['2026-02-01', '2026-08-01', '2026-11-01'],
            [
                { year: 2026, period: 4 },
                { year: 2027, period: 2 },
            ],
        );

        // The reading dated after today marks nothing, and next year's target is past the year's end.
        expect(span).toEqual([
            { year: 2026, period: 1 },
            { year: 2026, period: 2 },
            { year: 2026, period: 3 },
            { year: 2026, period: 4 },
        ]);
    });

    it('KPIS-B05: a long history is cut to its last eight periods', () => {
        const span = trendSpan('2026-08-10', 'monthly', ['2024-01-15'], []);

        expect(span).toHaveLength(8);
        expect(span[0]).toEqual({ year: 2026, period: 1 });
        expect(span.at(-1)).toEqual({ year: 2026, period: 8 });
    });

    it('KPIS-B05: focusing a period past year-end slides a 4-quarter window forward to include it', () => {
        const span = trendSpan(
            '2026-12-20',
            'quarterly',
            ['2026-02-01', '2026-05-01', '2026-08-01', '2026-11-01'],
            [{ year: 2027, period: 1 }],
            { year: 2027, period: 1 },
        );

        expect(span).toEqual([
            { year: 2026, period: 2 },
            { year: 2026, period: 3 },
            { year: 2026, period: 4 },
            { year: 2027, period: 1 },
        ]);
    });
});
