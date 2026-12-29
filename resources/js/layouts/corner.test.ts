import { afterEach, expect, test } from 'vite-plus/test';

import { cornerByKey, nearestCorner, readCorner, rememberCorner } from './corner';

const page = { left: 200, top: 0, width: 800, height: 600 };

afterEach(() => localStorage.clear());

test('ASST-B16: the button lands in the corner nearest to where it was let go, in either direction', () => {
    expect(nearestCorner({ x: 250, y: 50 }, page, false)).toBe('top-start');
    expect(nearestCorner({ x: 590, y: 500 }, page, false)).toBe('bottom-start');
    expect(nearestCorner({ x: 610, y: 500 }, page, false)).toBe('bottom-end');
    expect(nearestCorner({ x: 250, y: 500 }, page, true)).toBe('bottom-end');
});

test('ASST-B16: arrow keys move it by what the reader sees', () => {
    expect(cornerByKey('bottom-end', 'ArrowUp', false)).toBe('top-end');
    expect(cornerByKey('bottom-end', 'ArrowLeft', false)).toBe('bottom-start');
    expect(cornerByKey('bottom-end', 'ArrowLeft', true)).toBe('bottom-end');
    expect(cornerByKey('bottom-end', 'Enter', false)).toBeNull();
});

test('ASST-B16: this browser remembers the corner, and one it cannot read is the usual one', () => {
    expect(readCorner()).toBe('bottom-end');
    rememberCorner('top-start');
    expect(readCorner()).toBe('top-start');
    localStorage.setItem('enan.assistant.corner', 'middle');
    expect(readCorner()).toBe('bottom-end');
});
