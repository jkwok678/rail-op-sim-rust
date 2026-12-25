//! Makes the text list, spreadsheet and analysis files of every timetable on its railway, and of broken copies, with the TypeScript code and with the Rust code, and compares them byte for byte.
//! node tools/timetable-export-check/check.ts [--web PATH] [--export PATH] [--copies N] [--seed N] [--expected]
//! `--expected` writes the files a cargo test reads, from the TypeScript code.
import { spawnSync } from "node:child_process";
import {
	existsSync,
	mkdirSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { loadWeb } from "../recorder/web.ts";
import {
	type Cells,
	linkedServices,
	mutate,
	random,
	sample,
} from "../validate-check/mutate.ts";

const repo = resolve(import.meta.dirname, "../..");
const { values } = parseArgs({
	options: {
		web: { type: "string", default: join(repo, "../rail-op-sim") },
		export: {
			type: "string",
			default: join(repo, "target/debug/examples/export_timetables"),
		},
		copies: { type: "string", default: "300" },
		seed: { type: "string", default: "1" },
		expected: { type: "boolean", default: false },
	},
});

const RANGES: [number, number][] = [
	[0, 0],
	[1, 2],
	[3, 3],
	[10, 5],
];
/** The pairs whose files are committed, at the first ranges that find something. */
const COMMITTED = ["scenarios/tutorial", "scenarios/passing-loop"];
const COMMITTED_RANGE = 2;

const web = await loadWeb(values.web);
const timetableFolder = join(web.root, "packages/shared/src/railway/timetable");
const load = (name: string) =>
	import(pathToFileURL(join(timetableFolder, name)).href);
const { timetableTextList } = await load("textList.ts");
const { timetableSpreadsheet } = await load("spreadsheet.ts");
const { analyseTimetable } = await load("analysis/analyse.ts");
const { timetableAnalysisFile } = await load("analysis/analysisFile.ts");
const { describeCell } = await load("locations.ts");
const yaml = createRequire(join(web.root, "packages/app/package.json"))(
	"yaml",
) as { parse(text: string): unknown };

const files = ["scenarios", "test-data"].flatMap((folder) =>
	readdirSync(join(repo, folder), { recursive: true, encoding: "utf8" })
		.filter((name) => name.endsWith(".yaml"))
		.sort()
		.map((name) => join(repo, folder, name)),
);
const holding = (key: RegExp) =>
	files.filter((path) => key.test(readFileSync(path, "utf8")));
const timetables = holding(/^services:/m);
const railways = holding(/^tracks:/m);

/** A railway's timetables lie beside it or below it; in `test-data` itself, they share its name. */
function railwayOf(timetable: string): string {
	for (let folder = dirname(timetable); folder !== repo; folder = dirname(folder)) {
		const here = railways.filter((path) => dirname(path) === folder);
		const named = here.find((path) =>
			timetable.startsWith(path.replace(/\.railway\.yaml$/, " ")),
		);
		const found = named ?? (here.length === 1 ? here[0] : undefined);
		if (found) return found;
	}
	throw new Error(`no railway for ${timetable}`);
}

function exportsOf(timetable: any, map: any, within: [number, number][]) {
	const lookup = (cell: unknown) => describeCell(map, cell);
	return {
		textList: timetableTextList(timetable, lookup),
		spreadsheet: timetableSpreadsheet(timetable, lookup),
		analysisFiles: within.map(([arrivals, departures]) =>
			timetableAnalysisFile(
				analyseTimetable(timetable, map, { arrivals, departures }),
				timetable,
			),
		),
	};
}

const next = random(Number(values.seed));
const jobs = railways.map((railway) => {
	const document = web.mapSchema.parseSerializedMap(
		yaml.parse(readFileSync(railway, "utf8")),
	);
	const map = new web.mapModule.Map_();
	web.serialization.deserializeMap(document, map);
	const real = timetables
		.filter((path) => railwayOf(path) === railway)
		.map((path) => ({
			name: relative(repo, path),
			file: path,
			timetable: web.timetableSchema.parseTimetable(
				yaml.parse(readFileSync(path, "utf8")),
			) as any,
		}));
	return { railway, map, document, real };
});

const all = jobs.flatMap(({ railway, map, document, real }) => {
	const cells = document.tracks.map(({ x, y, data }) => ({
		cell: { gx: x / document.imageSize, gy: y / document.imageSize },
		exit: data.kind === "exit",
		crossing: "levelCrossing" in data && data.levelCrossing === true,
	}));
	const at: Cells = {
		all: cells.map((c) => c.cell),
		exits: cells.filter((c) => c.exit).map((c) => c.cell),
		crossings: cells.filter((c) => c.crossing).map((c) => c.cell),
	};
	const copies = Array.from(
		{ length: real.length && Math.ceil(Number(values.copies) / jobs.length) },
		(_, i) => {
			const from = real[i % real.length]!;
			const timetable = sample(next, from.timetable);
			if (next() < 0.5) timetable.services.push(...linkedServices(next, at));
			mutate(next, timetable, at);
			return { name: `${from.name}, copy ${i}`, file: null, timetable };
		},
	).flatMap((copy) => {
		// why: the app only ever holds what its schema has read, which drops the stray fields a mutation leaves.
		try {
			const timetable = web.timetableSchema.parseTimetable(
				JSON.parse(JSON.stringify(copy.timetable)),
			) as any;
			return [{ ...copy, timetable }];
		} catch {
			return [];
		}
	});
	// why: a headcode is the last four UTF-16 units in TypeScript, which can halve a character. Rust text cannot hold half of one.
	const whole = copies.filter(({ timetable }) =>
		timetable.services.every((service: { ref: string }) =>
			service.ref.slice(-4).isWellFormed(),
		),
	);
	return [...real, ...whole].map((one) => ({ ...one, railway, map }));
});

const range = RANGES[COMMITTED_RANGE]!;
if (values.expected) {
	for (const folder of COMMITTED) {
		const one = all.find((job) => job.name === `${folder}/timetable.yaml`)!;
		const made = exportsOf(one.timetable, one.map, [range]);
		const into = join(
			repo,
			"crates/rail-core/tests/timetable_exports",
			folder.split("/")[1]!,
		);
		mkdirSync(into, { recursive: true });
		writeFileSync(join(into, "list.txt"), made.textList);
		writeFileSync(join(into, "spreadsheet.csv"), made.spreadsheet);
		writeFileSync(join(into, "analysis.csv"), made.analysisFiles[0]!);
		console.log(`wrote ${relative(repo, into)}`);
	}
	process.exit();
}

if (!existsSync(values.export)) {
	throw new Error(
		`${values.export} is missing: cargo build -p rail-core --example export_timetables`,
	);
}
const scratch = mkdtempSync(join(tmpdir(), "timetable-export-check-"));
try {
	const input = join(scratch, "jobs.jsonl");
	writeFileSync(
		input,
		all
			.flatMap((job, i) => [
				...(job.railway === all[i - 1]?.railway ? [] : [{ railway: job.railway }]),
				job.file
					? { file: job.file, within: RANGES }
					: { timetable: job.timetable, within: RANGES },
			])
			.map((line) => `${JSON.stringify(line)}\n`)
			.join(""),
	);
	const rust = spawnSync(values.export, [input], {
		encoding: "utf8",
		maxBuffer: 2 ** 30,
		stdio: ["ignore", "pipe", "inherit"],
	});
	if (rust.status !== 0) throw new Error(`${values.export} exited with ${rust.status}`);
	const found = rust.stdout.split("\n").slice(0, -1);
	if (found.length !== all.length) {
		throw new Error(`${found.length} answers for ${all.length} timetables`);
	}

	let compared = 0;
	let failed = 0;
	for (const [i, { name, file, timetable, map }] of all.entries()) {
		const ours = exportsOf(timetable, map, RANGES);
		const theirs = JSON.parse(found[i]!) as typeof ours;
		const pairs: [string, string, string | undefined][] = [
			["text list", ours.textList, theirs.textList],
			["spreadsheet", ours.spreadsheet, theirs.spreadsheet],
			...ours.analysisFiles.map(
				(text, n): [string, string, string | undefined] => [
					`analysis ${RANGES[n]!.join("/")}`,
					text,
					theirs.analysisFiles[n],
				],
			),
		];
		for (const [what, expected, actual] of pairs) {
			compared++;
			if (file) console.log(`${expected === actual ? "ok  " : "FAIL"} ${name}, ${what}: ${Buffer.byteLength(expected)} bytes`);
			if (expected === actual) continue;
			if (++failed > 5) continue;
			const lines = expected.split("\n");
			const other = (actual ?? "").split("\n");
			const n = lines.findIndex((line, at) => line !== other[at]);
			console.log(
				`FAIL ${name}, ${what}, line ${n}\n  TypeScript ${JSON.stringify(lines[n])}\n  Rust       ${JSON.stringify(other[n])}`,
			);
		}
	}
	const real = all.filter((job) => job.file).length;
	console.log(
		`${compared} files from ${real} timetables and ${all.length - real} broken copies, ${failed} differ`,
	);
	process.exitCode = failed ? 1 : 0;
} finally {
	rmSync(scratch, { recursive: true, force: true });
}
