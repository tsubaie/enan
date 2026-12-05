import { describe, expect, it } from 'vite-plus/test';

import { hueOf, initials } from './Avatar';

describe('initials', () => {
    it('PEOPLE-A06: takes the first letter of the first two words, in English and in Arabic', () => {
        expect(initials('amal hassan saleh')).toBe('AH');
        expect(initials('  Noura ')).toBe('N');
        expect(initials('نورة العتيبي')).toBe('نا');
        expect(initials('عبدالله')).toBe('ع');
        expect(initials('')).toBe('');
    });

    it('gives a name the same hue every time, whatever its case or the spaces around it', () => {
        expect(hueOf(' Amal Hassan ')).toBe(hueOf('amal hassan'));
        expect(hueOf('نورة العتيبي')).not.toBe(hueOf('amal hassan'));
        expect(hueOf('')).toBe(0);
    });
});
