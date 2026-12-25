//! The sessions that are recorded: random command logs, the hand-built railways, Lea Valley and a few written by hand.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { Step as LogStep } from "../../../rail-op-sim/packages/shared/src/sim/__tests__/arbitraries.ts";
import type { Chances } from "../../../rail-op-sim/packages/shared/src/sim/chances.ts";
import type { EngineOptions } from "../../../rail-op-sim/packages/shared/src/sim/engine.ts";
import type { SimCommand } from "../../../rail-op-sim/packages/shared/src/sim/types.ts";
import { hooks } from "./engineShim.ts";
import { type Recording, record, type Trace } from "./trace.ts";
import type { Web } from "./web.ts";

/** why: a repeatable 32-bit mix, so session `i` of a base seed is always the same one. */
function mix(base: number, i: number): number {
	let x = (Math.imul(base, 0x9e3779b1) + Math.imul(i + 1, 0x85ebca6b)) >>> 0;
	x = Math.imul(x ^ (x >>> 16), 0x7feb352d) >>> 0;
	x = Math.imul(x ^ (x >>> 15), 0x846ca68b) >>> 0;
	return (x ^ (x >>> 16)) >>> 0;
}

/** why: the edges of the generator's seed are met as well as ordinary values. */
function engineSeed(base: number, i: number): number {
	return [0, 1, 0xffffffff, 0x80000000][i] ?? mix(base ^ 0x5eed, i);
}

/** Runs `play`, recording the engine that the web test sources build in it. */
function recording(
	web: Web,
	seed: number,
	name: string,
	every: number,
	watchState: boolean,
	play: () => void,
): Trace {
	let made: Recording | undefined;
	hooks.record = (options) => {
		made = record(web, { ...options, seed }, { name, every, watchState });
		return made.engine;
	};
	try {
		play();
	} finally {
		hooks.record = undefined;
	}
	if (!made) throw new Error(`${name}: no engine was made`);
	return made.finish();
}

const disrupts = ({ kind, ...step }: LogStep): boolean => {
	if (kind !== "command" || !("cmd" in step)) return false;
	const { cmd } = step;
	if (cmd.type === "setDelayMode" || cmd.type === "setFailureMode") {
		return cmd.mode !== "none";
	}
	return cmd.type === "setTrainFailureRate" && cmd.hours > 0;
};

export interface LogChoice {
	/** Leaves out every command that switches a disruption on. */
	plain: boolean;
	/** How many random logs are played one after another. */
	chain: number;
}

export function commandLog(
	web: Web,
	base: number,
	i: number,
	{ plain, chain }: LogChoice,
	name: string,
): Trace {
	const {
		SCENARIOS,
		commandLogArb,
		newEngine,
		play,
		advanceSeconds,
		frameAdvanceSeconds,
	} = web.arbitraries;
	const scenario = SCENARIOS[i % SCENARIOS.length];
	if (!scenario) throw new Error("no scenarios");
	const seconds = (i >> 1) % 2 ? frameAdvanceSeconds : advanceSeconds;
	const logs = web.fc.sample(commandLogArb(scenario, seconds), {
		seed: mix(base, i) | 0,
		numRuns: chain,
	});
	const steps = logs.flat().filter((step) => !(plain && disrupts(step)));
	return recording(web, engineSeed(base, i), name, 10, false, () => {
		play(newEngine(scenario), steps);
	});
}

export function harness(
	web: Web,
	base: number,
	i: number,
	failing: boolean,
	name: string,
): Trace {
	const { scenarioArb, runScenario } = web.scenarios;
	const safe = i % 2 === 0;
	const seed = mix(base ^ 0xf1c5, i);
	const [scenario] = web.fc.sample(scenarioArb(safe, failing), {
		seed: seed | 0,
		numRuns: 1,
	});
	if (!scenario) throw new Error("no scenario");
	return recording(web, seed, name, 250, true, () => {
		runScenario(scenario, safe, failing ? seed : undefined);
	});
}

/** why: RailOS's own chances would give a short session almost nothing; as in `disruptedSession.test.ts`. */
function often(web: Web): Partial<Chances> {
	return {
		trainFailureStepsPerHour:
			web.chances.RAILOS_CHANCES.trainFailureStepsPerHour / 60,
		points: { minor: 8, moderate: 8, major: 8 },
		signal: { minor: 8, moderate: 8, major: 8 },
		trackDays: { minor: 2, moderate: 2, major: 2 },
	};
}

export function leaValley(
	web: Web,
	disrupted: boolean,
	minutes: number,
): Trace {
	const file = (name: string) =>
		readFileSync(join(web.root, "test-data", name), "utf8");
	const { map } = web.railos.convertRailosRailway(file("Lea Valley.rly"));
	const { timetable } = web.railos.convertRailosTimetable(
		file("Lea Valley Lines 2022.ttb"),
		{ title: "Lea Valley" },
	);
	// why: the first trains are hours before the peak, and one that would already be out has nowhere to start from.
	const peak = web.fixtures.t("07:00");
	const fromPeak = {
		...timetable,
		startTime: peak,
		services: timetable.services.filter(
			({ actions: [start] }) =>
				start?.kind !== "startNew" || start.time >= peak,
		),
	};
	const recorder = record(
		web,
		{
			map,
			timetable: fromPeak,
			seed: 1,
			...(disrupted && { chances: often(web) }),
		},
		{
			name: disrupted ? "lea-valley-major" : "lea-valley-calm",
			every: 200,
		},
	);
	const { engine } = recorder;
	const signaller = new web.signaller.Signaller(engine);
	const opening: SimCommand[] = [
		...(disrupted
			? ([
					{ type: "setDelayMode", mode: "major" },
					{ type: "setFailureMode", mode: "major" },
					{ type: "setTrainFailureRate", hours: 10 },
				] as const)
			: []),
		{ type: "setAllAutoRoutes" },
		{ type: "run" },
	];
	for (const cmd of opening) engine.handle(cmd);
	const end = engine.state.time + minutes * 60;
	while (engine.state.time < end) {
		signaller.work();
		engine.advance(1);
	}
	return recorder.finish();
}

/** Closes every open message. */
const CLOSE = "close";
type Script = (SimCommand | number | typeof CLOSE)[];

const repeat = (times: number, script: Script): Script =>
	Array.from({ length: times }, () => script).flat();

/** why: commands the random sources never give, or never get accepted. A number is seconds to advance. */
export function handWritten(web: Web): Trace[] {
	const { cell, t, timetable, service, line, nameCells } = web.fixtures;
	const scripted = (name: string, options: EngineOptions, script: Script) => {
		const recorder = record(web, options, { name, every: 10 });
		const { engine } = recorder;
		for (const step of script) {
			if (typeof step === "number") engine.advance(step);
			else if (step === CLOSE) {
				for (const { id } of [...engine.state.messages]) {
					engine.handle({ type: "acknowledge", id });
				}
			} else engine.handle(step);
		}
		return recorder.finish();
	};
	/** why: one stopping train each way of a station, so reminders and skips have actions to name. */
	const stopping = (): EngineOptions => {
		const map = line("X>-P->--P->X");
		nameCells(map, [3], "Ashfield");
		nameCells(map, [8], "Barton");
		return {
			map,
			timetable: timetable([
				service("1A01", [
					{ kind: "startNew", time: t("06:00"), rear: cell(0), front: cell(1) },
					{
						kind: "stop",
						location: "Ashfield",
						arrive: t("06:01"),
						depart: t("06:02"),
					},
					{
						kind: "stop",
						location: "Barton",
						arrive: t("06:04"),
						depart: t("06:05"),
					},
					{ kind: "finishExit", time: t("06:07"), exits: [cell(11)] },
				]),
			]),
		};
	};
	/** A station of platforms ending at buffers, long enough to split a train on. */
	const bay = () => {
		const map = line("X-PPPPPP]");
		nameCells(map, [2, 3, 4, 5, 6, 7], "Bay");
		return map;
	};
	const enter = (rear: number, front: number, signallerControl = false) => ({
		kind: "startNew" as const,
		time: t("06:00"),
		rear: cell(rear),
		front: cell(front),
		signallerControl,
	});
	/** why: a service that takes over a train must not describe one of its own. */
	const takeover = (ref: string, actions: Parameters<typeof service>[1]) =>
		service(ref, actions, { train: undefined });
	const splits = (kind: "frontSplit" | "rearSplit"): EngineOptions => ({
		map: bay(),
		timetable: timetable([
			service("1A01", [
				enter(2, 3),
				{
					kind,
					time: t("06:00"),
					newRef: "2B01",
					massPercent: 30,
					powerPercent: 60,
				},
				{
					kind: "changeDescription",
					time: t("06:01"),
					description: "Empty stock",
				},
				{ kind: "changeMaxSpeed", time: t("06:01"), maxSpeedKmh: 40 },
				{ kind: "joinedBy", time: t("06:02"), otherRef: "2B01" },
				{ kind: "changeDirection", time: t("06:03"), warning: true },
				{ kind: "finishRemainHere" },
			]),
			takeover("2B01", [
				{ kind: "startFromSplit", time: t("06:00"), fromRef: "1A01" },
				{ kind: "finishJoin", time: t("06:02"), otherRef: "1A01" },
			]),
		]),
	});
	const shuttle = (): EngineOptions => ({
		map: bay(),
		timetable: timetable([
			service("1A00", [
				enter(2, 3),
				{ kind: "finishToShuttle", time: t("06:00"), nextRef: "1A01" },
			]),
			takeover("1A01", [
				{
					kind: "startShuttle",
					time: t("06:00"),
					fromRef: "1A00",
					otherRef: "1A02",
				},
				{ kind: "finishNewService", time: t("06:02"), nextRef: "1A03" },
			]),
			takeover("1A03", [
				{ kind: "startNewService", time: t("06:02"), fromRef: "1A01" },
				{ kind: "finishRemainHere" },
			]),
		]),
	});
	const repeated = (): EngineOptions => ({
		map: bay(),
		timetable: timetable([
			service(
				"1C01",
				[
					{
						kind: "startNewShuttle",
						time: t("06:00"),
						rear: cell(2),
						front: cell(3),
						otherRef: "1C01",
					},
					{
						kind: "finishShuttleNewService",
						time: t("06:05"),
						otherRef: "1C01",
						nextRef: "1D01",
					},
				],
				{ repeat: { intervalMinutes: 5, headcodeIncrement: 1, count: 2 } },
			),
			takeover("1D01", [
				{ kind: "startFromShuttle", time: t("06:15"), fromRef: "1C01" },
				{ kind: "finishRemainHere" },
			]),
		]),
	});
	const followOn = (): EngineOptions => {
		const map = line("X--P--P--X");
		nameCells(map, [3], "Ashfield");
		nameCells(map, [6], "Barton");
		return {
			map,
			timetable: timetable([
				service("1A01", [
					enter(0, 1),
					{
						kind: "stop",
						location: "Ashfield",
						arrive: t("06:01"),
						depart: t("06:10"),
					},
					{ kind: "finishNewService", time: t("06:15"), nextRef: "2B99" },
				]),
				takeover("2B99", [
					{ kind: "startNewService", time: t("06:15"), fromRef: "1A01" },
					{
						kind: "stop",
						location: "Ashfield",
						arrive: t("06:16"),
						depart: t("06:17"),
					},
					{ kind: "finishExit", time: t("06:20"), exits: [cell(9)] },
				]),
			]),
		};
	};
	const coupling = (): EngineOptions => ({
		map: bay(),
		timetable: timetable([
			service("1A01", [enter(4, 5, true), { kind: "finishRemainHere" }]),
			service("1B01", [enter(2, 3, true), { kind: "finishRemainHere" }]),
		]),
	});
	/** why: 1A01 stands in the platform, so 2B02 waits at the signal outside until it is called on. */
	const occupied = (): EngineOptions => {
		const map = line("-->-PPPP]");
		nameCells(map, [4, 5, 6, 7], "Bay");
		const calling = (
			ref: string,
			rear: number,
			front: number,
			arrive: string,
		) =>
			service(ref, [
				enter(rear, front),
				{ kind: "stop", location: "Bay", arrive: t(arrive) },
				{ kind: "finishRemainHere" },
			]);
		return {
			map,
			timetable: timetable([
				calling("1A01", 6, 7, "06:00"),
				calling("2B02", 0, 1, "06:05"),
			]),
		};
	};
	/** A train every ten minutes calls at three stations on a line without signals. */
	const busy = (count: number): EngineOptions => {
		const map = line("X--P--P--P--X");
		const stops = ["Ashfield", "Barton", "Catford"];
		for (const [i, name] of stops.entries()) nameCells(map, [3 + 3 * i], name);
		return {
			map,
			timetable: timetable([
				service(
					"1A01",
					[
						enter(0, 1),
						...stops.map((location, i) => ({
							kind: "stop" as const,
							location,
							arrive: t("06:01") + 60 * i,
							depart: t("06:01") + 60 * i + 30,
						})),
						{ kind: "finishExit", time: t("06:05"), exits: [cell(12)] },
					],
					{ repeat: { intervalMinutes: 10, headcodeIncrement: 1, count } },
				),
			]),
		};
	};
	/** why: each repeat that has nowhere to stand is one line, so a session gets past the log's limit in a few steps. The late train first is what a cut log must remember. */
	const longLog = (): EngineOptions => {
		const { map, timetable: tt } = busy(1);
		const lost = Array.from({ length: 80 }, (_, i) =>
			service(
				`2${String.fromCharCode(65 + Math.floor(i / 10))}${10 + (i % 10)}`,
				[
					{ ...enter(1, 9), time: t("06:20") },
					{ kind: "finishRemainHere" as const },
				],
				{ repeat: { intervalMinutes: 1, headcodeIncrement: 0, count: 29 } },
			),
		);
		return { map, timetable: timetable([...tt.services, ...lost]) };
	};
	const longLogStart: Script = [
		{ type: "jumpClock", minutes: 5 },
		{ type: "run" },
		600,
		600,
		1200,
	];
	/** The long log's session part way, for another to be resumed from. */
	const longLogSaved = () => {
		const engine = web.engine.createEngine(longLog());
		for (const step of longLogStart) {
			if (typeof step === "number") engine.advance(step);
			else if (step !== CLOSE) engine.handle(step);
		}
		return engine.snapshot();
	};
	/** why: a train on the loop stands at points another train is on, and no train can be coupled there. */
	const atPoints = (): EngineOptions => {
		const start = (rear: ReturnType<typeof cell>, front: typeof rear) => [
			{
				kind: "startNew" as const,
				time: t("06:00"),
				rear,
				front,
				signallerControl: true,
			},
			{ kind: "finishRemainHere" as const },
		];
		return {
			map: web.fixtures.passingLoop(),
			timetable: timetable([
				service("1A01", start(cell(3, 1), cell(4, 1))),
				service("1B01", start(cell(4), cell(5))),
			]),
		};
	};
	/** Trains the signaller drives straight across, so that each misses all it was booked to do. */
	const missing = (): EngineOptions => {
		const { map } = busy(1);
		const time = t("06:30");
		const other = { time, otherRef: "9Z99" };
		const next = { time, nextRef: "9Z99" };
		const split = { time, newRef: "9Z99", massPercent: 50, powerPercent: 50 };
		const booked: Parameters<typeof service>[1][] = [
			[
				{ kind: "pass", location: "Ashfield", time },
				{ kind: "stop", location: "Barton", arrive: time },
				{ kind: "frontSplit", ...split },
				{ kind: "rearSplit", ...split },
				{ kind: "joinedBy", ...other },
				{ kind: "changeDirection", time },
				{ kind: "finishExit", time, exits: [cell(0)] },
			],
			[{ kind: "finishJoin", ...other }],
			[{ kind: "finishToShuttle", ...next }],
			[{ kind: "finishNewService", ...next }],
			[{ kind: "finishRemainHere" }],
		];
		return {
			map,
			timetable: timetable([
				...booked.map((actions, i) =>
					service(`1A0${i + 1}`, [
						{ ...enter(0, 1, true), time: t("06:00") + 300 * i },
						...actions,
					]),
				),
				...(
					["finishShuttleRemainHere", "finishShuttleNewService"] as const
				).map((kind, i) =>
					service(
						`1S0${i + 1}`,
						[
							{
								kind: "startNewShuttle",
								time: t("06:25") + 300 * i,
								rear: cell(1),
								front: cell(2),
								otherRef: `1S0${i + 1}`,
							},
							kind === "finishShuttleRemainHere"
								? { kind, time, otherRef: `1S0${i + 1}` }
								: { kind, time, otherRef: `1S0${i + 1}`, nextRef: "9Z99" },
						],
						{ repeat: { intervalMinutes: 30, headcodeIncrement: 1, count: 1 } },
					),
				),
			]),
		};
	};
	/** A split booked where no cell has a name. */
	const splitNowhere = (): EngineOptions => ({
		...splits("frontSplit"),
		map: line("X-------]"),
	});
	/** Two lines running up the map, over one level crossing. */
	const upright = (): EngineOptions => {
		const { place } = web.fixtures;
		const map = new web.mapModule.Map_();
		for (const gx of [0, 1]) {
			place(map, gx, 0, "exit", "EXITDOWN");
			place(map, gx, 1, "straight", "STRAIGHTV");
			place(map, gx, 2, "straight", "STRAIGHTV", false, true);
			place(map, gx, 3, "straight", "STRAIGHTV");
			place(map, gx, 4, "exit", "EXITUP");
		}
		map.makeTrackList();
		return { map, timetable: timetable([]) };
	};
	const loop = (chances: Partial<Chances>, seed: number): EngineOptions => ({
		map: web.fixtures.signalledLoop(),
		timetable: timetable([
			service("1A01", [
				{ ...enter(0, 1), time: t("06:02") },
				{ kind: "finishExit", time: t("06:05"), exits: [cell(8)] },
			]),
		]),
		chances,
		seed,
	});
	const always = { minor: 1, moderate: 1, major: 1 };
	const run: SimCommand = { type: "run" };
	const pause: SimCommand = { type: "pause" };
	const trainId = 1;
	const route = (from: number, to: number): SimCommand => ({
		type: "setRoute",
		from: cell(from),
		to: cell(to),
		kind: "preferred",
		via: [],
	});
	return [
		scripted("hand-reminders-and-skips", stopping(), [
			{ type: "setActionReminder", trainId, index: 1, departure: false },
			{ type: "run" },
			route(1, 11),
			2,
			{ type: "setActionReminder", trainId, index: 1, departure: false },
			{ type: "setActionReminder", trainId, index: 2, departure: true },
			{ type: "setActionReminder", trainId, index: 9, departure: false },
			{ type: "setReminder", trainId, reminder: "watch this one" },
			{ type: "setReminder", trainId: 99, reminder: null },
			{ type: "skipActions", trainId, toIndex: 2 },
			90,
			{ type: "takeControl", trainId },
			{ type: "setActionReminder", trainId, index: 2, departure: true },
			{ type: "stop", trainId },
			120,
			{ type: "skipActions", trainId, toIndex: 2 },
			{ type: "skipActions", trainId, toIndex: 3 },
			{ type: "restoreTimetable", trainId },
			{ type: "setReminder", trainId, reminder: null },
			200,
			{ type: "acknowledge", id: 1 },
			{ type: "acknowledge", id: 2 },
			200,
		]),
		scripted("hand-clock-and-signaller", stopping(), [
			{ type: "pause" },
			{ type: "jumpClock", minutes: 1 },
			{ type: "setSpeed", speed: 16 },
			{ type: "setSpeed", speed: 3 },
			{ type: "repairTrain", trainId },
			{ type: "run" },
			{ type: "run" },
			{ type: "jumpClock", minutes: 10 },
			{ type: "moveForwards", trainId },
			{ type: "takeControl", trainId },
			{ type: "takeControl", trainId },
			{ type: "becomeNewService", trainId },
			{ type: "stop", trainId },
			60,
			{ type: "stepForward", trainId },
			20,
			{ type: "changeDirection", trainId },
			{ type: "changeDirection", trainId },
			{ type: "moveForwards", trainId },
			5,
			{ type: "stop", trainId },
			60,
			{ type: "signallerJoin", trainId },
			{ type: "passRed", trainId },
			{ type: "removeTrain", trainId },
			{ type: "removeTrain", trainId },
			{ type: "pause" },
			{ type: "pause" },
			{ type: "jumpClock", minutes: 2 },
		]),
		scripted("hand-front-split-and-join", splits("frontSplit"), [
			run,
			60,
			60,
			60,
			60,
			60,
		]),
		scripted("hand-rear-split-and-join", splits("rearSplit"), [
			run,
			60,
			60,
			60,
			60,
			60,
		]),
		scripted("hand-shuttle-feeder", shuttle(), [run, 30, 90, 60, 60]),
		scripted("hand-shuttle-repeats", repeated(), [run, 200, 300, 300, 300]),
		scripted("hand-follow-on", followOn(), [
			run,
			90,
			{ type: "becomeNewService", trainId },
			90,
			{ type: "becomeNewService", trainId },
			600,
		]),
		scripted("hand-coupling", coupling(), [
			run,
			30,
			{ type: "signallerJoin", trainId: 2 },
			{ type: "stepForward", trainId: 1 },
			30,
			{ type: "stepForward", trainId: 2 },
			30,
			{ type: "signallerJoin", trainId: 2 },
			{ type: "changeDirection", trainId: 1 },
			{ type: "stepForward", trainId: 1 },
			30,
			{ type: "moveForwards", trainId: 1 },
			60,
		]),
		scripted("hand-call-on", occupied(), [
			run,
			60,
			{ type: "callOn", at: cell(2) },
			{ type: "callOn", at: cell(2) },
			180,
		]),
		scripted("hand-clock-jumps", busy(4), [
			run,
			75,
			pause,
			{ type: "jumpClock", minutes: 3 },
			run,
			20,
			pause,
			{ type: "jumpClock", minutes: 25 },
			run,
			0.5,
			120,
			pause,
			{ type: "jumpClock", minutes: 90 },
			run,
			...repeat(5, [120]),
		]),
		scripted("hand-long-log", longLog(), [...longLogStart, 600, 60]),
		scripted(
			"hand-long-log-resumed",
			{ ...longLog(), snapshot: longLogSaved() },
			[run, 300, pause, run, 600],
		),
		scripted("hand-join-refusals", atPoints(), [
			run,
			30,
			{ type: "signallerJoin", trainId: 1 },
			{ type: "signallerJoin", trainId: 2 },
			{ type: "togglePoints", at: cell(5) },
			{ type: "moveForwards", trainId: 2 },
			60,
			{ type: "stepForward", trainId: 1 },
			60,
		]),
		scripted("hand-missed-events", missing(), [
			run,
			...Array.from(
				{ length: 7 },
				(_, i): Script => [
					1,
					{ type: "takeControl", trainId: i + 1 },
					{ type: "moveForwards", trainId: i + 1 },
					299,
				],
			).flat(),
		]),
		scripted("hand-split-nowhere", splitNowhere(), [run, 60, 60, 120]),
		scripted("hand-upright-crossing", upright(), [
			run,
			{ type: "toggleCrossing", at: cell(0, 2) },
			40,
			{ type: "toggleCrossing", at: cell(1, 2) },
			20,
		]),
		scripted("hand-delays", { ...busy(18), seed: 5 }, [
			{ type: "setDelayMode", mode: "minor" },
			run,
			...repeat(6, [300, CLOSE, 300, CLOSE]),
			{ type: "setDelayMode", mode: "moderate" },
			...repeat(6, [300, CLOSE, 300, CLOSE]),
			{ type: "setDelayMode", mode: "major" },
			...repeat(9, [300, CLOSE, 300, CLOSE]),
			{ type: "setDelayMode", mode: "none" },
			600,
		]),
		scripted(
			"hand-points-and-signal-failures",
			loop({ points: always, signal: always }, 3),
			[
				run,
				{ type: "setFailureMode", mode: "minor" },
				{ type: "togglePoints", at: cell(2) },
				CLOSE,
				{ type: "setFailureMode", mode: "moderate" },
				route(1, 8),
				10,
				CLOSE,
				{ type: "togglePoints", at: cell(6) },
				CLOSE,
				{ type: "setFailureMode", mode: "none" },
				{ type: "togglePoints", at: cell(2) },
				...repeat(30, [420, CLOSE]),
				route(1, 8),
				300,
			],
		),
		scripted(
			"hand-speed-restrictions",
			{
				...busy(6),
				chances: { trackDays: { minor: 0.01, moderate: 0.005, major: 0.002 } },
				seed: 2,
			},
			[
				{ type: "setFailureMode", mode: "major" },
				run,
				...repeat(12, [60, CLOSE]),
				{ type: "setFailureMode", mode: "none" },
				...repeat(24, [600, CLOSE]),
			],
		),
		scripted(
			"hand-train-failures",
			{ ...busy(3), chances: { trainFailureStepsPerHour: 1 }, seed: 4 },
			[
				{ type: "setTrainFailureRate", hours: 300 },
				run,
				...repeat(4, [
					60,
					CLOSE,
					{ type: "repairTrain", trainId },
					{ type: "passRed", trainId },
					{ type: "takeControl", trainId },
					{ type: "passRed", trainId },
					{ type: "repairTrain", trainId },
					60,
					CLOSE,
					{ type: "moveForwards", trainId },
					{ type: "stepForward", trainId },
					{ type: "passRed", trainId },
					{ type: "repairTrain", trainId },
					{ type: "repairTrain", trainId },
					{ type: "moveForwards", trainId },
					10,
					CLOSE,
				]),
				{ type: "restoreTimetable", trainId },
				...repeat(6, [300, CLOSE]),
			],
		),
	];
}
