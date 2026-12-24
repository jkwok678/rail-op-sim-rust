// Usage: node --experimental-transform-types tools/track-tables/dump.mjs <path to rail-op-sim> > crates/rail-core/tests/fixtures/track-tables.json
import { register } from "node:module";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";

// The web app imports without extensions, which plain node does not resolve.
register(
	`data:text/javascript,${encodeURIComponent(`
export async function resolve(specifier, context, next) {
	try {
		return await next(specifier, context);
	} catch (error) {
		if (!specifier.startsWith(".")) throw error;
		for (const suffix of [".ts", "/index.ts"]) {
			try { return await next(specifier + suffix, context); } catch {}
		}
		throw error;
	}
}`)}`,
);

const web = process.argv[2];
if (!web) throw new Error("give the path to rail-op-sim");
const load = (file) =>
	import(pathToFileURL(resolve(web, "packages/shared/src/railway", file)).href);

const data = await load("track/track-data.ts");
const { SUBTYPE_SCHEMAS } = await load("track/track-schema.ts");
const { createTrackData } = await load("track/track-factory.ts");
const { Track } = await load("track/track.ts");
const labels = await load("track/track-labels.ts");
const { platformSlots } = await load("track/platform-slots.ts");
const { TURNS, turnLink, turnTrack, turnParapet } = await load("track/pieceTurns.ts");
const { ParapetType } = await load("enums.ts");

const links = [0, 1, 2, 3, 4, 5, 6, 7, 8];
const pairs = links.flatMap((a) => links.map((b) => [a, b]));
const bits = (test) => pairs.map(([a, b]) => (test(a, b) ? "1" : "0")).join("");
const flags = [
	[false, false],
	[true, false],
	[false, true],
	[true, true],
];

const kinds = data.TRACK_KINDS.map((kind) => ({
	kind,
	meta: data.KIND_META[kind],
	label: data.kindToLabel(kind),
	short: labels.kindToShortLabel(kind),
	phrase: labels.kindToPhrase(kind),
}));

const pieces = data.TRACK_KINDS.flatMap((kind) =>
	SUBTYPE_SCHEMAS[kind].options.map((subtype) => {
		const flow = data.getDirectedFlow(subtype);
		const slots = platformSlots(subtype);
		const piece = createTrackData(kind, subtype);
		const track = new Track(piece, 0, 0);
		return {
			kind,
			subtype,
			links: data.getLinksForSubtype(kind, subtype),
			flow: flow && [flow.entry, flow.exit],
			any: bits((a, b) => data.isTraversableLinkPair(kind, subtype, a, b)),
			oneWay: bits((a, b) => data.isTraversableLinkPair(kind, subtype, a, b, true)),
			preferred: bits((a, b) => {
				const added = track.addPreferredDirection(a, b);
				if (added) track.removePreferredDirection(a, b);
				return added;
			}),
			rails: data.getRails(kind, subtype).map((r) => [r.a, r.b, Number(r.secondary)]),
			top: data.flyoverTopLinks(subtype),
			facing: data.signalFacingExit(subtype),
			slots: slots && [slots.platform1, slots.platform2],
			code: data.subtypeToCode(kind, subtype),
			turns: TURNS.map((turn) => {
				const turned = turnTrack(piece, turn);
				return [turned.data.subtype, Number(turned.swapsRails)];
			}),
			// Platforms after each turn, for each of the four ways of having them.
			platforms: data.supportsPlatforms(kind)
				? TURNS.map((turn) =>
						flags
							.map(([platform1, platform2]) => {
								const d = turnTrack(createTrackData(kind, subtype, { platform1, platform2 }), turn).data;
								return `${Number(d.platform1)}${Number(d.platform2)}`;
							})
							.join(" "),
					)
				: null,
		};
	}),
);

const list = (items) => `[\n${items.map((item) => JSON.stringify(item)).join(",\n")}\n]`;
process.stdout.write(`{
"turns": ${JSON.stringify(TURNS)},
"turnLinks": ${JSON.stringify(TURNS.map((turn) => links.map((l) => turnLink(l, turn))))},
"parapets": ${list(Object.values(ParapetType).map((p) => [p, ...TURNS.map((turn) => turnParapet(p, turn))]))},
"kinds": ${list(kinds)},
"pieces": ${list(pieces)}
}
`);
