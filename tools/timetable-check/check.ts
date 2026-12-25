//! Loads each timetable with the TypeScript code, and again as Rust saved it, and compares the two. Then checks that both refuse a broken file in the same words.
//! node tools/timetable-check/check.ts [--web PATH] [--convert PATH] [file...]
import { spawnSync } from "node:child_process";
import {
	existsSync,
	mkdtempSync,
	readdirSync,
	readFileSync,
	rmSync,
	writeFileSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { loadWeb } from "../recorder/web.ts";

const repo = resolve(import.meta.dirname, "../..");
const { values, positionals } = parseArgs({
	allowPositionals: true,
	options: {
		web: { type: "string", default: join(repo, "../rail-op-sim") },
		convert: {
			type: "string",
			default: join(repo, "target/debug/examples/convert_timetable"),
		},
	},
});
if (!existsSync(values.convert)) {
	throw new Error(
		`${values.convert} is missing: cargo build -p rail-core --example convert_timetable`,
	);
}

const web = await loadWeb(values.web);
const { parseTimetable } = web.timetableSchema;
const yaml = createRequire(join(web.root, "packages/app/package.json"))(
	"yaml",
) as { parse(text: string): unknown; stringify(data: unknown, options: object): string };

/** why: the options the app saves with. */
const write = (data: unknown): string =>
	yaml.stringify(data, {
		indent: 2,
		lineWidth: 0,
		aliasDuplicateObjects: false,
	});

function timetableFiles(folder: string): string[] {
	return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
		const path = join(folder, entry.name);
		if (entry.isDirectory()) return timetableFiles(path);
		if (!entry.name.endsWith(".yaml")) return [];
		return /^services:/m.test(readFileSync(path, "utf8")) ? [path] : [];
	});
}

const cells = { rear: { gx: -3, gy: 0 }, front: { gx: -2, gy: 0 } };
const words = [
	"1A01",
	"yes",
	"null",
	"0123",
	"a: b # c",
	" lead",
	"two\nlines",
	"é“”🚂",
	"- [x]",
	"",
	"06:00",
	"1e5",
];

/** why: the files in the repository do not use every kind of action, clock text, odd comments or awkward words. */
const everything = {
	version: 1,
	title: "null",
	startTime: "05:00",
	comments: [
		{ text: "last", above: 99 },
		{ text: "1e5", above: 1.5 },
		{ text: "first", above: -3 },
		{ text: "no place" },
	],
	services: [
		...words.map((word) => ({
			ref: word,
			description: word,
			actions: [{ kind: "stop", location: word, minDwellSeconds: 0.5 }],
		})),
		{
			ref: "ABCD1A01",
			repeat: { intervalMinutes: 7.5, headcodeIncrement: -2, count: 3 },
			train: {
				startSpeedKmh: 0,
				maxSpeedKmh: 120.5,
				massTonnes: 1e21,
				brakeForceTonnes: 1 / 3,
				powerKw: 1e-7,
				signallerSpeedKmh: 25,
			},
			actions: [
				{ kind: "startNew", time: 0, ...cells, signallerControl: false },
				{ kind: "startNew", time: 0.1, ...cells, signallerControl: true },
				{ kind: "startFromSplit", time: "25:10:05", fromRef: "A" },
				{ kind: "startNewService", time: 1, fromRef: "A" },
				{ kind: "startNewShuttle", time: 1, ...cells, otherRef: "A" },
				{ kind: "startShuttle", time: 1, fromRef: "A", otherRef: "B" },
				{ kind: "startFromShuttle", time: 1, fromRef: "A" },
				{
					kind: "stop",
					location: "Ash",
					arrive: "06:00",
					depart: 21660,
					minDwellSeconds: 30,
				},
				{ kind: "pass", time: 1, location: "Ash" },
				{ kind: "changeDirection", time: 1 },
				{ kind: "frontSplit", time: 1, newRef: "A", massPercent: 30 },
				{ kind: "rearSplit", time: 1, newRef: "A", powerPercent: 0 },
				{ kind: "joinedBy", time: 1, otherRef: "A" },
				{ kind: "changeDescription", time: 1, description: "x: y" },
				{ kind: "changeMaxSpeed", time: 1, maxSpeedKmh: 60 },
				{ kind: "finishNewService", time: 1, nextRef: "A" },
				{ kind: "finishJoin", time: 1, otherRef: "A" },
				{ kind: "finishToShuttle", time: 1, nextRef: "A" },
				{ kind: "finishRemainHere", time: 60, unknown: true },
				{ kind: "finishExit", time: 1, exits: [] },
				{ kind: "finishExit", time: 1, exits: [cells.rear, cells.front] },
				{ kind: "finishShuttleRemainHere", time: 1, otherRef: "A" },
				{ kind: "finishShuttleNewService", time: 1, nextRef: "A", otherRef: "B" },
			].flatMap((action) => [
				action,
				{ warning: true, ...action },
				{ ...action, warning: false },
			]),
		},
	],
};

const file = (rest: object) => ({ version: 1, startTime: 0, services: [], ...rest });
const service = (rest: object) =>
	file({ services: [{ ref: "1A01", actions: [], ...rest }] });
const action = (value: unknown) => service({ actions: [value] });

const broken: Record<string, unknown> = {
	"a list": [],
	"a word": "timetable",
	"no version": {},
	"another version": { version: 2 },
	"a version in words": { version: "1" },
	"a list of versions": { version: [1, null, { a: 1 }] },
	"no fields": { version: 1 },
	"no services": { version: 1, startTime: "half past six" },
	"a negative start": file({ startTime: -60, title: null }),
	"a start that is a list": file({ startTime: [], title: 5 }),
	"services that are not": file({ services: [null, 5, { ref: 1 }] }),
	"services in a map": file({ services: {} }),
	"comments that are not": file({ comments: [null, { above: 1 }, { text: 1 }] }),
	"comments in words": file({ comments: "none" }),
	"no headcode": file({ services: [{ actions: [] }] }),
	"an empty train": service({ train: {} }),
	"a train in words": service({ train: "fast", repeat: 3 }),
	"a poor repeat": service({ repeat: { intervalMinutes: "5" }, description: 1 }),
	"actions in a map": service({ actions: {} }),
	"an action in words": action("stop"),
	"an action in a list": action([]),
	"no kind": action({ time: 0 }),
	"an unknown kind": action({ kind: "teleport" }),
	"a null kind": action({ kind: null }),
	"a bad warning": action({ kind: "finishRemainHere", warning: "yes" }),
	"a stop": action({ kind: "stop", location: 42, arrive: null, depart: -1 }),
	"a clock past 60": action({ kind: "pass", time: "06:60", location: null }),
	"half a cell": action({
		kind: "startNew",
		rear: { gx: "0" },
		front: [1, 0],
	}),
	"bad exits": action({ kind: "finishExit", time: 0, exits: [{ gx: 1 }, 5] }),
	"exits in a map": action({ kind: "finishExit", time: 0, exits: {} }),
	"a bad split": action({ kind: "rearSplit", newRef: null, massPercent: "9" }),
};

/** What the TypeScript code says is wrong, or nothing. */
function refusal(document: unknown): string | null {
	try {
		parseTimetable(document);
		return null;
	} catch (error) {
		return (error as Error).message;
	}
}

const scratch = mkdtempSync(join(tmpdir(), "timetable-check-"));
const input = join(scratch, "in.yaml");
const output = join(scratch, "out.yaml");
const convert = (from: string) =>
	spawnSync(values.convert, [from, output], { encoding: "utf8" });

let failed = 0;
function report(name: string, problem: string | null, note = "") {
	if (problem !== null) failed++;
	console.log(
		`${problem === null ? "ok  " : "FAIL"} ${name}: ${problem ?? note}`,
	);
}

function checkFile(name: string, path: string) {
	const text = readFileSync(path, "utf8");
	const expected = parseTimetable(yaml.parse(text));
	const { status, stderr } = convert(path);
	if (status !== 0) return report(name, stderr.trim());
	const rust = readFileSync(output, "utf8");
	// why: JSON text keeps the order of keys, so equal text is the same document in the same order.
	const wanted = JSON.stringify(expected);
	const reloaded = JSON.stringify(parseTimetable(yaml.parse(rust)));
	const problem =
		reloaded !== wanted
			? "loads as another document"
			: JSON.stringify(yaml.parse(rust)) !== wanted
				? "is written in another order"
				: null;
	const bytes = rust === write(expected) ? "same bytes" : "bytes differ";
	report(name, problem, `${expected.services.length} services, ${bytes}`);
}

try {
	const files = positionals.length
		? positionals.map((path) => resolve(path))
		: ["scenarios", "test-data"].flatMap((f) => timetableFiles(join(repo, f)));
	for (const path of files) checkFile(relative(repo, path), path);
	writeFileSync(input, write(everything));
	checkFile("every kind of action", input);
	for (const [name, document] of Object.entries(broken)) {
		writeFileSync(input, write(document));
		const expected = refusal(yaml.parse(readFileSync(input, "utf8")));
		const { status, stderr } = convert(input);
		const found = status === 0 ? null : stderr.trim();
		report(
			name,
			found === expected && found !== null
				? null
				: `Rust said ${found}, not ${expected}`,
			"refused in the same words",
		);
	}
} finally {
	rmSync(scratch, { recursive: true, force: true });
}
console.log(`${failed} failed`);
process.exitCode = failed ? 1 : 0;
