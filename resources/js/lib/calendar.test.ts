import { describe, expect, it } from 'vite-plus/test';

import { addMonths, endOfWeek, monthGrid, startOfNextWeek } from './calendar';
import { addDays, weekdayOf } from './days';

describe('calendar', () => {
    it('adds days and months across a year end', () => {
        expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
        expect(addDays('2026-03-01', -1)).toBe('2026-02-28');
        expect(addMonths('2026-12', 1)).toBe('2027-01');
        expect(addMonths('2026-01', -1)).toBe('2025-12');
    });

    it('numbers weekdays Monday 1 to Sunday 7', () => {
        expect(weekdayOf('2026-12-03')).toBe(4);
        expect(weekdayOf('2026-12-06')).toBe(7);
    });

    it('lays a month out in Sunday-first rows of seven', () => {
        const rows = monthGrid('2026-12');

        expect(rows.every((row) => row.length === 7)).toBe(true);
        // December 2026 starts on a Tuesday, so two cells come before it.
        expect(rows[0]?.map((cell) => cell.day)).toEqual([
            null,
            null,
            '2026-12-01',
            '2026-12-02',
            '2026-12-03',
            '2026-12-04',
            '2026-12-05',
        ]);
        expect(rows.flat().filter((cell) => cell.day)).toHaveLength(31);
    });

    it('finds the end of this week and the start of the next', () => {
        expect(endOfWeek('2026-12-03')).toBe('2026-12-05');
        expect(endOfWeek('2026-12-06')).toBe('2026-12-12');
        expect(startOfNextWeek('2026-12-03')).toBe('2026-12-07');
        expect(startOfNextWeek('2026-12-06')).toBe('2026-12-07');
    });
});
