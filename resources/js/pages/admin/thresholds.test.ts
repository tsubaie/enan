import { expect, test } from 'vite-plus/test';

import { inOrder, isBands } from './thresholds';

test('ADMIN-B09: where higher is better, on track starts at or above partially achieved', () => {
    expect(inOrder('higher', { on: 1, near: 0.8 })).toBe(true);
    expect(inOrder('higher', { on: 0.7, near: 0.8 })).toBe(false);
});

test('ADMIN-B09: where lower is better the order flips', () => {
    expect(inOrder('lower', { on: 1, near: 1.2 })).toBe(true);
    expect(inOrder('lower', { on: 1.3, near: 1.2 })).toBe(false);
});

test('ADMIN-B09: a value that is not two bands is not edited', () => {
    expect(isBands({ higher: { on: 1, near: 0.8 }, lower: { on: 1, near: 1.2 } })).toBe(true);
    expect(isBands({ higher: { on: 1 } })).toBe(false);
});
