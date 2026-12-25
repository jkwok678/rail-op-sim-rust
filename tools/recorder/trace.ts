//! The trace format: recording an engine's calls, reading and writing files, and replaying them.
import { readFileSync, writeFileSync } from "node:fs";
import { gunzipSync, gzipSync } from "node:zlib";
import type { Chances } from "../../../rail-op-sim/packages/shared/src/sim/chances.ts";
import type {
	Engine,
	EngineOptions,
} from "../../../rail-op-sim/packages/shared/src/sim/engine.ts";
import type { EngineSnapshot } from "../../../rail-op-sim/packages/shared/src/sim/snapshot.ts";
import type {
	CommandResult,
	LogLine,
	SimCommand,
	SimState,
	SimView,
	TrainTimetableRow,
} from "../../../rail-op-sim/packages/shared/src/sim/types.ts";
import { canonical, firstDifference, fnv1a64 } from "./canonical.ts";
import type { MapDocument, Web } from "./web.ts";

export const FORMAT = 1;

export type Input = { cmd: SimCommand } | { advance: number };
export type Step = Input & { result?: CommandResult; digest: string };

export interface Checkpoint {
	/** The number of steps taken before it. */
	after: number;
	snapshot: EngineSnapshot;
	view: SimView;
	log: LogLine[];
	timetables: Record<number, TrainTimetableRow[]>;
}

export type Need = "delays" | "failures" | "trainFailures";

export interface Trace {
	format: typeof FORMAT;
	name: string;
	source: { commit: string };
	needs: Need[];
	railway: MapDocument;
	timetable: EngineOptions["timetable"];
	options: { seed: number; chances: Chances; snapshot?: EngineSnapshot };
	steps: Step[];
	checkpoints: Checkpoint[];
}

type Setup = Pick<Trace, "railway" | "timetable" | "options">;

/** why: the one way an engine is made from a trace, for recording and replaying alike. */
function engineFrom(web: Web, { railway, timetable, options }: Setup): Engine {
	const map = new web.mapModule.Map_();
	web.serialization.deserializeMap(
		web.mapSchema.parseSerializedMap(structuredClone(railway)),
		map,
	);
	return web.engine.createEngine({
		map,
		timetable: web.timetableSchema.parseTimetable(structuredClone(timetable)),
		seed: options.seed,
		chances: options.chances,
		...(options.snapshot && {
			snapshot: web.snapshot.parseEngineSnapshot(
				structuredClone(options.snapshot),
			),
		}),
	});
}

/** Takes one step and returns what the trace keeps of it. */
function take(engine: Engine, input: Input) {
	let result: CommandResult | undefined;
	if ("cmd" in input) result = engine.handle(input.cmd);
	else engine.advance(input.advance);
	const log = engine.drainLog();
	const { state, maxLateness, logCut } = engine.snapshot();
	const digest = fnv1a64(
		canonical({ state, maxLateness, logCut, newLog: log }),
	);
	return { result, log, digest };
}

function checkpoint(engine: Engine, after: number, log: LogLine[]): Checkpoint {
	// why: a copy, as the view and the rows share objects with the engine.
	return structuredClone({
		after,
		snapshot: engine.snapshot(),
		view: engine.view(),
		log,
		timetables: engine.drainTimetables(),
	});
}

export interface Recording {
	/** The engine to drive. Every `handle` and `advance` on it becomes a step. */
	engine: Engine;
	finish(): Trace;
}

export interface RecordOptions {
	name: string;
	every: number;
	/** why: the harness writes trains into the state by hand, which no step can say. */
	watchState?: boolean;
}

export function record(
	web: Web,
	from: EngineOptions,
	{ name, every, watchState = false }: RecordOptions,
): Recording {
	const chances: Chances = { ...web.chances.RAILOS_CHANCES, ...from.chances };
	const parsed = web.timetableSchema.parseTimetable(
		JSON.parse(canonical(from.timetable)),
	);
	// why: loading may move a comment that sits past the end, which the engine never reads. Anything else lost would make the trace a different session.
	const lost = firstDifference(
		JSON.parse(canonical({ ...from.timetable, comments: undefined })),
		JSON.parse(canonical({ ...parsed, comments: undefined })),
		"timetable",
	);
	if (lost) throw new Error(`${name}: reloading changed ${lost}`);
	const setup: Setup = JSON.parse(
		canonical({
			railway: web.serialization.serializeMap(from.map),
			timetable: parsed,
			options: { seed: from.seed ?? 0, chances, snapshot: from.snapshot },
		}),
	);
	const inner = engineFrom(web, setup);
	const needs = new Set<Need>();
	const note = (state: SimState) => {
		if (state.delayMode !== "none") needs.add("delays");
		if (state.failureMode !== "none") needs.add("failures");
		if (state.trainFailureHours > 0) needs.add("trainFailures");
	};
	const steps: Step[] = [];
	let checkpoints: Checkpoint[] = [];
	let pending: LogLine[] = [];
	/** why: the harness drains the log itself, so it is given its own copy. */
	const callerLog: LogLine[] = [];
	let seen = "";

	const begin = () => {
		const log = inner.drainLog();
		callerLog.push(...log);
		note(inner.state);
		checkpoints = [checkpoint(inner, 0, log)];
		seen = watchState ? canonical(inner.state) : "";
	};
	begin();

	const step = (input: Input): CommandResult | undefined => {
		if (watchState && canonical(inner.state) !== seen) {
			// why: the state was written from outside, so the session starts again from how it is now.
			setup.options.snapshot = JSON.parse(canonical(inner.snapshot()));
			steps.length = 0;
			pending = [];
			needs.clear();
			inner.drainLog();
			const restarted = engineFrom(web, setup);
			// why: the replayed engine hands out the snapshot's log lines on its first drain.
			checkpoints = [checkpoint(restarted, 0, restarted.drainLog())];
			if (inner.state.run === "running") {
				// why: a resumed session is always paused.
				const cmd = { type: "run" } as const;
				const { result, digest } = take(restarted, { cmd });
				steps.push({ cmd, ...(result && { result }), digest });
			}
			const drift = firstDifference(
				JSON.parse(canonical(inner.state)),
				JSON.parse(canonical(restarted.state)),
				"state",
			);
			if (drift) throw new Error(`${name}: a snapshot changes ${drift}`);
			note(inner.state);
			inner.drainTimetables();
		}
		const taken = take(inner, input);
		// why: a copy of the command, as the caller may reuse its cells.
		steps.push(
			structuredClone({
				...input,
				...(taken.result && { result: taken.result }),
				digest: taken.digest,
			}),
		);
		pending.push(...taken.log);
		callerLog.push(...taken.log);
		note(inner.state);
		if (steps.length % every === 0) {
			checkpoints.push(checkpoint(inner, steps.length, pending));
			pending = [];
		}
		if (watchState) seen = canonical(inner.state);
		return taken.result;
	};

	const engine: Engine = {
		graph: inner.graph,
		timetable: inner.timetable,
		state: inner.state,
		get version() {
			return inner.version;
		},
		handle(cmd) {
			const result = step({ cmd });
			if (!result) throw new Error("a command gave no result");
			return result;
		},
		advance(seconds) {
			step({ advance: seconds });
		},
		view: () => inner.view(),
		drainChanges: () => inner.drainChanges(),
		drainTimetables: () => {
			throw new Error("the recorder owns drainTimetables");
		},
		drainLog: () => callerLog.splice(0),
		snapshot: () => inner.snapshot(),
		fullLog: () => inner.fullLog(),
	};

	return {
		engine,
		finish() {
			if (watchState && canonical(inner.state) !== seen) {
				throw new Error(`${name}: the state was written after the last step`);
			}
			if (checkpoints.at(-1)?.after !== steps.length) {
				checkpoints.push(checkpoint(inner, steps.length, pending));
				pending = [];
			}
			const trace: Trace = {
				format: FORMAT,
				name,
				source: { commit: web.commit },
				needs: [...needs].sort(),
				...setup,
				steps,
				checkpoints,
			};
			return trace;
		},
	};
}

export function encode(trace: Trace): Buffer {
	const bytes = gzipSync(`${canonical(trace)}\n`, { level: 9 });
	// why: the header names the system that made the file, which would differ between machines.
	bytes[9] = 0xff;
	return bytes;
}

export function writeTrace(file: string, trace: Trace): void {
	writeFileSync(file, encode(trace));
}

export function readTrace(file: string): Trace {
	const trace = JSON.parse(gunzipSync(readFileSync(file)).toString("utf8"));
	if (trace.format !== FORMAT) {
		throw new Error(
			`${file}: trace format ${trace.format}, expected ${FORMAT}`,
		);
	}
	return trace;
}

/** Replays a trace from its own contents. Gives the differences, the first step first; none if it matches. */
export function replay(web: Web, trace: Trace): string[] {
	const engine = engineFrom(web, trace);
	const found: string[] = [];
	let log = engine.drainLog();
	let next = 0;
	const compare = (after: number): boolean => {
		const want = trace.checkpoints[next];
		if (want?.after !== after) return true;
		next++;
		const got = JSON.parse(canonical(checkpoint(engine, after, log)));
		log = [];
		const difference = firstDifference(want, got, "checkpoint");
		if (difference) found.push(`after step ${after}, ${difference}`);
		return !difference;
	};
	if (!compare(0)) return found;
	for (const [i, step] of trace.steps.entries()) {
		const number = i + 1;
		const taken = take(engine, step);
		log.push(...taken.log);
		const result = firstDifference(
			step.result,
			taken.result && JSON.parse(canonical(taken.result)),
			"result",
		);
		if (result && found.length === 0) found.push(`step ${number}, ${result}`);
		// why: only the first wrong digest is told, then the next checkpoint names the field.
		if (taken.digest !== step.digest && found.length === 0) {
			const what = "cmd" in step ? step.cmd.type : `advance ${step.advance}`;
			found.push(
				`step ${number} (${what}), digest: the trace has ${step.digest}, the engine gives ${taken.digest}`,
			);
		}
		if (!compare(number)) return found;
	}
	if (next !== trace.checkpoints.length) {
		found.push(`checkpoint ${next} is for a step the trace does not have`);
	}
	return found;
}
