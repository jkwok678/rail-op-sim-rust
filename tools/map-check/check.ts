//! Loads each railway with the TypeScript code, and again as Rust saved it, and compares the two.
//! node tools/map-check/check.ts [--web PATH] [--cli PATH] [file...]
import { execFileSync } from "node:child_process";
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
import { basename, join, relative, resolve } from "node:path";
import { parseArgs } from "node:util";
import { loadWeb, type MapDocument, type Web } from "../recorder/web.ts";

const repo = resolve(import.meta.dirname, "../..");
const { values, positionals } = parseArgs({
	allowPositionals: true,
	options: {
		web: { type: "string", default: join(repo, "../rail-op-sim") },
		cli: { type: "string", default: join(repo, "target/debug/rail-cli") },
	},
});

const web = await loadWeb(values.web);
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

function reload(web: Web, text: string): MapDocument {
	const map = new web.mapModule.Map_();
	web.serialization.deserializeMap(
		web.mapSchema.parseSerializedMap(yaml.parse(text)),
		map,
	);
	return web.serialization.serializeMap(map);
}

/** why: the order of keys and of lists counts, so the documents are compared as written. */
function firstDifference(a: unknown, b: unknown, path: string): string | null {
	if (typeof a !== "object" || typeof b !== "object" || !a || !b) {
		return a === b ? null : `${path}: ${String(a)} != ${String(b)}`;
	}
	const keys = Object.keys(a);
	const others = Object.keys(b);
	if (keys.join() !== others.join()) {
		return `${path}: keys ${keys.slice(0, 12).join()} != ${others.slice(0, 12).join()}`;
	}
	for (const key of keys) {
		const found = firstDifference(
			(a as Record<string, unknown>)[key],
			(b as Record<string, unknown>)[key],
			`${path}.${key}`,
		);
		if (found) return found;
	}
	return null;
}

function railwayFiles(folder: string): string[] {
	return readdirSync(folder, { withFileTypes: true }).flatMap((entry) => {
		const path = join(folder, entry.name);
		if (entry.isDirectory()) return railwayFiles(path);
		return /(^|\.)railway\.yaml$/.test(entry.name) ? [path] : [];
	});
}

/** why: the files in the repository have no pictures, home view or awkward words. */
function everything(web: Web): string {
	const { Map_ } = web.mapModule;
	const map = new Map_();
	map.setImageSize(1);
	const straight = (x: number, y: number) =>
		map.addTrack(
			{
				kind: "straight",
				subtype: "STRAIGHTH" as never,
				platform1: false,
				platform2: false,
				levelCrossing: false,
			},
			x,
			y,
		);
	const platform = straight(0, 0);
	platform.setPlatform1(true);
	straight(-3, -2);
	const linked = (subtype: string, x: number) =>
		map.addTrack({ kind: "linked", subtype: subtype as never }, x, 4);
	linked("LINKRIGHT", 0);
	linked("LINKLEFT", 5);
	map.connectTwoLinkedTracks(0, 4);
	map.connectTwoLinkedTracks(5, 4);
	map.addTrack(
		{
			kind: "signal",
			subtype: "SIGNALLEFT" as never,
			aspect: 3,
			platform1: false,
			platform2: false,
		},
		6,
		0,
	);
	map.createAddNamedLocation(-3, -2);
	map.createAddConcourse(1, 1);
	map.createAddParapet("PARAPET28" as never, 2, 2);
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
	const texts = words.map((word, i) =>
		map.createAddText(i + 0.25, -i / 3, word, {
			family: "JetBrains Mono",
			pointSize: 12.5,
			...(i % 2 ? { bold: true, color: "#ff8800" } : {}),
		}),
	);
	platform.setText(texts[0] ?? null);
	map.getNamedLocationAt(-3, -2)?.setText(texts[1] ?? null);
	map.getConcourseAt(1, 1)?.setText(texts[0] ?? null);
	map.setHome({ left: -3.25, bottom: -2, right: 8, top: 4.5 });
	const png = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
	const image = {
		name: "back.png",
		type: "image/png" as const,
		data: Buffer.from([...png, ...Array(200).fill(7)]).toString("base64"),
	};
	map.addPicture(image, -0.5, 0.0625);
	map.addPicture(image, 3, 3);
	return write(web.serialization.serializeMap(map));
}

const scratch = mkdtempSync(join(tmpdir(), "map-check-"));
let failed = 0;
try {
	const made = join(scratch, "everything.railway.yaml");
	writeFileSync(made, everything(web));
	const files = positionals.length
		? positionals.map((file) => resolve(file))
		: [
				...railwayFiles(join(repo, "scenarios")),
				...railwayFiles(join(repo, "test-data")),
				made,
			];
	if (!existsSync(values.cli)) {
		throw new Error(`${values.cli} is missing: cargo build -p rail-cli`);
	}
	for (const file of files) {
		const name = file === made ? basename(file) : relative(repo, file);
		const out = join(scratch, "rust.yaml");
		execFileSync(values.cli, ["convert", file, out]);
		const original = readFileSync(file, "utf8");
		const rust = readFileSync(out, "utf8");
		const expected = reload(web, original);
		const difference =
			firstDifference(expected, reload(web, rust), "loaded") ??
			firstDifference(expected, yaml.parse(rust), "as written");
		const bytes = rust === write(expected) ? "same bytes" : "bytes differ";
		if (difference) failed++;
		console.log(
			`${difference ? "FAIL" : "ok  "} ${name}: ${expected.tracks.length} tracks, ${difference ?? bytes}`,
		);
	}
} finally {
	rmSync(scratch, { recursive: true, force: true });
}
console.log(`${failed} failed`);
process.exitCode = failed ? 1 : 0;
