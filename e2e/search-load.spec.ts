import { expect, test } from './test';

if (['all', 'own'].includes(process.env.SEARCH_LOAD ?? '')) {
    test('SEARCH-B25 concurrent keyword requests on the isolated load stack', async ({ request }) => {
        test.setTimeout(180000);
        const queries = ['annual review', 'schedule', 'Q3', 'budegt', 'project 400'];
        let seed = 192;
        const mix = Array.from({ length: 100 }, (_, index) => index % queries.length);
        for (let i = mix.length - 1; i > 0; i--) {
            seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
            const j = seed % (i + 1);
            [mix[i], mix[j]] = [mix[j]!, mix[i]!];
        }
        async function measure(i: number) {
            const start = performance.now();
            const response = await request.get('/search', {
                params: { mode: 'keyword', q: queries[i % queries.length]! },
            });
            const elapsed = performance.now() - start;
            expect(response.status()).toBe(200);
            const body = await response.json();
            expect(body.unavailable).toEqual([]);
            if (i === 2) expect(body.hits).toEqual([]);
            else expect(body.hits.length).toBeGreaterThan(0);

            return elapsed;
        }
        console.log('First search ms', await measure(0));
        const sentinel = await request.get('/search', { params: { mode: 'keyword', q: 'isolated sentinel' } });
        expect((await sentinel.json()).hits.length > 0).toBe(process.env.SEARCH_LOAD === 'all');
        for (let repeat = 1; repeat <= 3; repeat++) {
            for (const workers of [1, 10, 25]) {
                const samples: number[] = [];
                await Promise.all(
                    Array.from({ length: workers }, async (_, worker) => {
                        for (let i = worker; i < 100; i += workers) samples.push(await measure(mix[i]!));
                    }),
                );
                samples.sort((a, b) => a - b);
                console.log(JSON.stringify({ repeat, workers, p50: samples[49], p95: samples[94], p99: samples[98] }));
            }
        }
    });
}
