//! Plays the web engine's own tests, so that the setups they build by hand can be recorded.
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { hooks } from "./engineShim.ts";
import { type Recording, record, type Trace } from "./trace.ts";
import { type RunnableTest, tests } from "./vitestShim.ts";
import type { Web } from "./web.ts";

/** why: these replace engine modules with their own, draw the setups at random, or read whole railways. */
const LEFT_OUT = /^(delays|messages|disruptedSession|.*\.property)\.test\.ts$/;

/** Every test by `file > describe > name`, with `#n` after the rows of a table. */
async function loadWebTests(root: string): Promise<Map<string, RunnableTest>> {
	const dir = join(root, "packages/shared/src/sim/__tests__");
	const found = new Map<string, RunnableTest>();
	const files = readdirSync(dir)
		.filter((name) => name.endsWith(".test.ts") && !LEFT_OUT.test(name))
		.sort();
	for (const file of files) {
		tests.length = 0;
		await import(pathToFileURL(join(dir, file)).href);
		for (const { name, run } of tests) {
			found.set(`${file.replace(".test.ts", "")} > ${name}`, run);
		}
	}
	return found;
}

/** why: a file name anyone can read, from `file > describe > name #n @n`. */
function fileName(test: string): string {
	const parts = test.split(" > ");
	const words = `${parts[0]} ${parts.at(-1)}`.replace(/[^A-Za-z0-9]+/g, "-");
	return `test-${words}`.replace(/-+$/, "");
}

/** Records the engines the web tests make: those in `chosen`, or all that a trace can hold. */
export async function webTests(
	web: Web,
	chosen?: readonly string[],
): Promise<Trace[]> {
	const traces = new Map<string, Trace>();
	for (const [name, run] of await loadWebTests(web.root)) {
		if (chosen && !chosen.some((c) => c.startsWith(`${name} @`))) continue;
		const made: Recording[] = [];
		hooks.record = (options) => {
			const from = `${name} @${made.length + 1}`;
			const recording = record(web, options, {
				name: fileName(from),
				every: 10,
				watchState: true,
			});
			made.push(recording);
			return recording.engine;
		};
		// why: some tests put the state where no saved session can be, and so cannot be recorded. One that was chosen is missed below.
		try {
			run();
		} catch {}
		hooks.record = undefined;
		for (const [i, recording] of made.entries()) {
			try {
				const trace = recording.finish();
				if (trace.steps.length) traces.set(`${name} @${i + 1}`, trace);
			} catch {}
		}
	}
	if (!chosen) return [...traces.values()];
	return chosen.map((name) => {
		const trace = traces.get(name);
		if (!trace) throw new Error(`no session came of the web test ${name}`);
		return trace;
	});
}
