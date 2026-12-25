//! Validates every timetable on every railway in the repository, and thousands of broken copies, with the TypeScript code and with the Rust code, and compares the issues word for word.
//! node tools/validate-check/check.ts [--web PATH] [--validate PATH] [--copies N] [--seed N]
import { spawn } from "node:child_process";
import {
	existsSync,
	mkdtempSync,
	openSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { loadWeb, type MapDocument } from "../recorder/web.ts";
import { type Cells, linkedServices, mutate, random, sample } from "./mutate.ts";

const repo = resolve(import.meta.dirname, "../..");
const { values } = parseArgs({
	options: {
		web: { type: "string", default: join(repo, "../rail-op-sim") },
		validate: {
			type: "string",
			default: join(repo, "target/debug/examples/validate_timetables"),
		},
		copies: { type: "string", default: "4000" },
		seed: { type: "string", default: "1" },
	},
});
if (!existsSync(values.validate)) {
	throw new Error(
		`${values.validate} is missing: cargo build -p rail-core --example validate_timetables`,
	);
}

const web = await loadWeb(values.web);
const validatorPath = join(
	web.root,
	"packages/shared/src/railway/timetable/validate.ts",
);
const { validateTimetableStructure, validateTimetableAgainstMap } =
	(await import(
		validatorPath
	)) as typeof import("../../../rail-op-sim/packages/shared/src/railway/timetable/validate.ts");
const yaml = createRequire(join(web.root, "packages/app/package.json"))(
	"yaml",
) as { parse(text: string): unknown; stringify(data: unknown): string };

type Timetable = Parameters<typeof validateTimetableAgainstMap>[0];

const files = ["scenarios", "test-data"].flatMap((folder) =>
	readdirSync(join(repo, folder), { recursive: true, encoding: "utf8" })
		.filter((name) => name.endsWith(".yaml"))
		.sort()
		.map((name) => join(repo, folder, name)),
);
const holding = (key: RegExp) =>
	files.filter((path) => key.test(readFileSync(path, "utf8")));

const read = (path: string) =>
	web.mapSchema.parseSerializedMap(yaml.parse(readFileSync(path, "utf8")));

function cellsOf(document: MapDocument): Cells {
	const cells = document.tracks.map(({ x, y, data }) => ({
		cell: { gx: x / document.imageSize, gy: y / document.imageSize },
		exit: data.kind === "exit",
		crossing: "levelCrossing" in data && data.levelCrossing === true,
	}));
	return {
		all: cells.map((c) => c.cell),
		exits: cells.filter((c) => c.exit).map((c) => c.cell),
		crossings: cells.filter((c) => c.crossing).map((c) => c.cell),
	};
}

const scratch = mkdtempSync(join(tmpdir(), "validate-check-"));
try {
	const railways = holding(/^tracks:/m).map((path) => ({
		path,
		name: relative(repo, path),
	}));
	const timetables = holding(/^services:/m).map((path) => ({
		name: relative(repo, path),
		timetable: web.timetableSchema.parseTimetable(
			yaml.parse(readFileSync(path, "utf8")),
		) as Timetable,
	}));

	// why: every railway in the repository is complete, and has few crossings, so one is spoilt.
	const spoilt = read(join(repo, "scenarios/passing-loop/railway.yaml"));
	for (const [i, track] of spoilt.tracks.entries()) {
		if (i % 4 === 0) delete track.preferredDirections;
		const { data } = track;
		if (data.kind === "straight" && !data.platform1 && !data.platform2) {
			data.levelCrossing = i % 3 === 0;
		}
	}
	const spoiltPath = join(scratch, "railway.yaml");
	writeFileSync(spoiltPath, yaml.stringify(spoilt));
	railways.push({ path: spoiltPath, name: "a spoilt railway" });

	const next = random(Number(values.seed));
	const copies = Math.ceil(Number(values.copies) / railways.length);
	const jobs = railways.map(({ path, name }) => {
		const document = read(path);
		const map = new web.mapModule.Map_();
		web.serialization.deserializeMap(document, map);
		const cells = cellsOf(document);
		const real = timetables.map((t) => ({ ...t, mutated: false }));
		const broken = Array.from({ length: copies }, (_, i) => {
			const from = timetables[i % timetables.length]!;
			const timetable = sample(next, from.timetable);
			if (next() < 0.5) timetable.services.push(...linkedServices(next, cells));
			const done = mutate(next, timetable, cells);
			return {
				name: `${from.name}, copy ${i} (${done.join(", ")})`,
				timetable,
				mutated: true,
			};
		});
		return { path, name, map, cases: [...real, ...broken] };
	});

	const input = join(scratch, "jobs.jsonl");
	const output = join(scratch, "issues.jsonl");
	writeFileSync(
		input,
		jobs
			.flatMap(({ path, cases }) => [
				{ railway: path },
				...cases.map(({ timetable }) => ({ timetable })),
			])
			.map((job) => `${JSON.stringify(job)}\n`)
			.join(""),
	);
	const rust = spawn(values.validate, [input], {
		stdio: ["ignore", openSync(output, "w"), "inherit"],
	});
	const finished = new Promise<number | null>((done, fail) => {
		rust.on("error", fail);
		rust.on("close", done);
	});

	const expected = jobs.flatMap(({ name, map, cases }) =>
		cases.map((one) => ({
			name: `${one.name} on ${name}`,
			mutated: one.mutated,
			issues: [
				validateTimetableStructure(one.timetable),
				validateTimetableAgainstMap(one.timetable, map),
			],
		})),
	);
	const status = await finished;
	if (status !== 0) throw new Error(`${values.validate} exited with ${status}`);
	const found = readFileSync(output, "utf8").split("\n").slice(0, -1);
	if (found.length !== expected.length) {
		throw new Error(`${found.length} answers for ${expected.length} timetables`);
	}

	let failed = 0;
	for (const [i, { name, issues }] of expected.entries()) {
		// why: JSON text keeps the order of issues and of their fields.
		if (found[i] === JSON.stringify(issues)) continue;
		failed++;
		if (failed > 5) continue;
		const theirs = (JSON.parse(found[i]!) as unknown[][]).flat();
		const ours = issues.flat();
		const at = ours.findIndex(
			(issue, n) => JSON.stringify(issue) !== JSON.stringify(theirs[n]),
		);
		const n = at < 0 ? ours.length : at;
		console.log(
			`FAIL ${name}: issue ${n}\n  TypeScript ${JSON.stringify(ours[n])}\n  Rust       ${JSON.stringify(theirs[n])}`,
		);
	}

	// why: a check that never meets a rule says nothing about it.
	const codes = new Set(
		Array.from(
			readFileSync(validatorPath, "utf8").matchAll(
				/out\.(?:error|warn)\(\s*"([a-z-]+)"/g,
			),
			(match) => match[1]!,
		),
	);
	const all = expected.flatMap(({ issues }) => issues.flat());
	for (const issue of all) codes.delete(issue.code);
	if (codes.size) console.log(`FAIL never reported: ${[...codes].join(", ")}`);

	const mutated = expected.filter((one) => one.mutated).length;
	console.log(
		`${expected.length - mutated} pairs and ${mutated} broken copies, ${all.length} issues, ${failed} failed`,
	);
	process.exitCode = failed || codes.size ? 1 : 0;
} finally {
	rmSync(scratch, { recursive: true, force: true });
}
