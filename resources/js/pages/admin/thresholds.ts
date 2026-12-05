export type Band = { on: number; near: number };
export type Bands = { higher: Band; lower: Band };
export type Direction = keyof Bands;

/**
 * KPIS-I04: where higher is better "on track" may not start below "partially achieved"; where
 * lower is better the order flips. The server refuses the same thing.
 */
export function inOrder(direction: Direction, { on, near }: Band) {
    return direction === 'higher' ? on >= near : on <= near;
}

export function isBands(value: unknown): value is Bands {
    const band = (one: unknown) =>
        typeof one === 'object' &&
        one !== null &&
        typeof (one as Band).on === 'number' &&
        typeof (one as Band).near === 'number';

    return typeof value === 'object' && value !== null && band((value as Bands).higher) && band((value as Bands).lower);
}
