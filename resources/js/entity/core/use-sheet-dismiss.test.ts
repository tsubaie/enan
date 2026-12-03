import { describe, expect, it } from 'vite-plus/test';

import { dismisses } from './use-sheet-dismiss';

describe('dismisses', () => {
    it('EP-B08: a pull past a fifth of the screen sends the sheet down', () => {
        expect(dismisses(170, 900, 800)).toBe(true);
        expect(dismisses(150, 900, 800)).toBe(false);
    });

    it('EP-B08: a short, fast flick dismisses too', () => {
        expect(dismisses(60, 80, 800)).toBe(true);
        expect(dismisses(60, 400, 800)).toBe(false);
    });
});
