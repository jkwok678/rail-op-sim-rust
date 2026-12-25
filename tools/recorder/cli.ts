//! record | random --seed N --count M --out DIR | tests --out DIR | verify <files...> | stats [files...], each with --web PATH.
import { mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { CHOSEN_TESTS } from "./chosenTests.ts";
import { commandLog, handWritten, harness, leaValley } from "./sources.ts";
import { pick, stats } from "./stats.ts";
import { encode, readTrace, replay, type Trace, writeTrace } from "./trace.ts";
import { loadWeb, type Web } from "./web.ts";
import { webTests } from "./webTests.ts";

const repo = fileURLToPath(new URL("../..", import.meta.url));
const committed = join(repo, "traces");
/** why: the committed set is one fixed draw, so that recording again gives the same files. */
const SEED = 20261224;

const tracesIn = (dir: string): string[] =>
	readdirSync(dir)
		.filter((name) => name.endsWith(".json.gz"))
		.sort()
		.map((name) => join(dir, name));

const pad = (i: number) => String(i).padStart(2, "0");

async function committedSet(web: Web): Promise<Trace[]> {
	const logs = Array.from({ length: 240 }, (_, i) =>
		commandLog(
			web,
			SEED,
			i,
			{ plain: i % 3 !== 0, chain: i % 8 < 2 ? 5 : 1 },
			`log-${i}`,
		),
	);
	const railways = Array.from({ length: 80 }, (_, i) =>
		harness(web, SEED, i, i % 4 === 3, `railway-${i}`),
	).filter((trace) => trace.steps.length > 40 && trace.steps.length < 3000);
	const chosen = [
		...pick(logs, 24, 14),
		...pick(railways, 16, 12),
		...handWritten(web),
		...(await webTests(web, CHOSEN_TESTS)),
		leaValley(web, false, 45),
		leaValley(web, true, 60),
	];
	// why: numbered after the choice, so the names have no gaps.
	const count: Record<string, number> = {};
	for (const trace of chosen) {
		const source = /^(log|railway)-/.exec(trace.name)?.[1];
		if (!source) continue;
		count[source] = (count[source] ?? 0) + 1;
		trace.name = `${source}-${pad(count[source])}`;
	}
	return chosen;
}

function write(dir: string, trace: Trace): void {
	writeTrace(join(dir, `${trace.name}.json.gz`), trace);
}

async function recordCommitted(web: Web): Promise<void> {
	const set = await committedSet(web);
	mkdirSync(committed, { recursive: true });
	for (const file of tracesIn(committed)) rmSync(file);
	for (const trace of set) write(committed, trace);
	const size = set.reduce((sum, trace) => sum + encode(trace).length, 0);
	writeFileSync(join(committed, "README.md"), readme(set));
	console.log(
		`${set.length} traces, ${(size / 1e6).toFixed(2)} MB, in ${committed}`,
	);
}

function readme(set: Trace[]): string {
	const rows = set
		.map(
			(t) =>
				`| ${t.name} | ${t.steps.length} | ${t.checkpoints.length} | ${t.needs.join(", ") || "nothing"} | ${t.options.snapshot ? "yes" : ""} | ${Math.ceil(encode(t).length / 1024)} |`,
		)
		.join("\n");
	return `# Recorded sessions

Sessions of the TypeScript engine at \`${set[0]?.source.commit.slice(0, 7)}\`, which the Rust engine must match. The format is in
[tools/recorder/README.md](../tools/recorder/README.md). Do not edit them by hand; make them again with

\`\`\`sh
node tools/recorder/cli.ts record   # --web PATH if the checkout is not ../rail-op-sim
node tools/recorder/cli.ts verify traces/*.json.gz
\`\`\`

\`log-*\` are random command logs, \`railway-*\` random play on the hand-built test railways, \`hand-*\` written by hand,
\`test-*\` what the web engine's own tests do, chosen to reach what the others do not, and \`lea-valley-*\` the scripted signaller. **Needs** is what is switched on at some point in the session.
**Snapshot** marks a session that starts from a saved state.

| Trace | Steps | Checkpoints | Needs | Snapshot | KB |
|---|---:|---:|---|---|---:|
${rows}
`;
}

function recordRandom(
	web: Web,
	seed: number,
	count: number,
	out: string,
): number {
	mkdirSync(out, { recursive: true });
	let failed = 0;
	for (let i = 0; i < count; i++) {
		const name = `random-${seed}-${i}`;
		// why: two command logs to one session on the hand-built railways, half of each without disruptions.
		const j = Math.floor(i / 3);
		try {
			write(
				out,
				i % 3 === 2
					? harness(web, seed, j, j % 4 === 3, name)
					: commandLog(
							web,
							seed,
							j * 2 + (i % 3),
							{ plain: j % 2 === 0, chain: 1 + (j % 5) },
							name,
						),
			);
		} catch (error) {
			// why: a harness session fails when the TypeScript engine breaks its own invariants, which is worth a report and not an end.
			failed++;
			console.error(
				`${name}: ${error instanceof Error ? error.message : error}`,
			);
		}
	}
	console.log(`${count - failed} traces in ${out}`);
	return failed ? 1 : 0;
}

function verify(web: Web, files: string[]): number {
	let failed = 0;
	for (const file of files) {
		const trace = readTrace(file);
		if (trace.source.commit !== web.commit) {
			console.warn(
				`${file}: recorded at ${trace.source.commit}, checkout is at ${web.commit}`,
			);
		}
		const differences = replay(web, trace);
		if (differences.length === 0) continue;
		failed++;
		console.error(`${file}\n  ${differences.join("\n  ")}`);
	}
	console.log(`${files.length - failed} of ${files.length} traces match`);
	return failed || files.length === 0 ? 1 : 0;
}

async function main(): Promise<number> {
	const { values, positionals } = parseArgs({
		allowPositionals: true,
		options: {
			web: { type: "string", default: join(repo, "../rail-op-sim") },
			seed: { type: "string" },
			count: { type: "string" },
			out: { type: "string" },
		},
	});
	const [command, ...files] = positionals;
	if (command === "stats") {
		console.log(
			stats((files.length ? files : tracesIn(committed)).map(readTrace)),
		);
		return 0;
	}
	const web = await loadWeb(values.web);
	// why: without it, fast-check's arrays stay near ten long and sessions barely get going.
	web.fc.configureGlobal({ baseSize: "xlarge" });
	if (command === "record") {
		await recordCommitted(web);
		return 0;
	}
	if (command === "verify") return verify(web, files);
	if (command === "tests" && values.out) {
		mkdirSync(values.out, { recursive: true });
		const traces = await webTests(web);
		for (const trace of traces) write(values.out, trace);
		console.log(`${traces.length} traces in ${values.out}`);
		return 0;
	}
	const seed = Number(values.seed);
	const count = Number(values.count);
	if (
		command === "random" &&
		Number.isInteger(seed) &&
		count > 0 &&
		values.out
	) {
		return recordRandom(web, seed, count, values.out);
	}
	console.error(
		"usage: cli.ts record | random --seed N --count M --out DIR | tests --out DIR | verify FILE... | stats [FILE...]  [--web PATH]",
	);
	return 2;
}

process.exitCode = await main();
