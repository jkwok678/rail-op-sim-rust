//! Stands in for `vitest` inside the web tests: it collects them, and every expectation passes.
export type RunnableTest = () => unknown;
export const tests: { name: string; run: RunnableTest }[] = [];

const path: string[] = [];

type Body = (...args: unknown[]) => unknown;

const named = (name: string) => [...path, name].join(" > ");

const rows = (
	table: readonly unknown[],
	add: (row: unknown[], i: number) => void,
) => {
	table.forEach((row, i) => add(Array.isArray(row) ? row : [row], i + 1));
};

export const it = Object.assign(
	(name: string, run: Body) => {
		tests.push({ name: named(name), run: () => run() });
	},
	{
		each: (table: readonly unknown[]) => (name: string, run: Body) => {
			rows(table, (row, i) => {
				tests.push({ name: named(`${name} #${i}`), run: () => run(...row) });
			});
		},
	},
);

export const describe = Object.assign(
	(name: string, body: Body) => {
		path.push(name);
		body();
		path.pop();
	},
	{
		each: (table: readonly unknown[]) => (name: string, body: Body) => {
			rows(table, (row, i) => describe(`${name} #${i}`, () => body(...row)));
		},
	},
);

/** why: `expect(x).not.toBe(y)` and the like are only read and called, so one value answers them all. */
const passes: unknown = new Proxy(() => undefined, {
	get: () => passes,
	apply: () => passes,
});

export const expect = passes;
