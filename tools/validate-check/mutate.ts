//! Seeded ways to break a timetable. The same seed always gives the same copies.
import type {
	Action,
	Cell,
	Service,
	Timetable,
	TrainSpec,
} from "../../../rail-op-sim/packages/shared/src/railway/timetable/types.ts";

type Random = () => number;

/** The cells of a railway worth starting or finishing on. */
export interface Cells {
	all: Cell[];
	exits: Cell[];
	crossings: Cell[];
}

/** mulberry32, from 0 up to 1. */
export function random(seed: number): Random {
	let state = seed >>> 0;
	return () => {
		state = (state + 0x6d2b79f5) >>> 0;
		let t = state;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
	};
}

const below = (next: Random, n: number) => Math.floor(next() * n);

function pick<T>(next: Random, list: readonly T[]): T {
	const found = list[below(next, list.length)];
	if (found === undefined) throw new Error("nothing to pick from");
	return found;
}

type Fields = Record<string, unknown>;
const REFS = ["fromRef", "nextRef", "newRef", "otherRef"];

const refsIn = (action: Action): string[] =>
	REFS.flatMap((name) => {
		const ref = (action as unknown as Fields)[name];
		return typeof ref === "string" ? [ref] : [];
	});

/** why: a few services and all they link to, so a copy is small but starts out whole. */
export function sample(next: Random, from: Timetable): Timetable {
	const wanted = new Set<string>();
	for (let i = 0; i < 3 && from.services.length; i++) {
		wanted.add(pick(next, from.services).ref);
	}
	for (const ref of wanted) {
		if (wanted.size > 20) break;
		for (const service of from.services) {
			if (service.ref !== ref) continue;
			for (const link of service.actions.flatMap(refsIn)) wanted.add(link);
		}
	}
	return structuredClone({
		version: from.version,
		startTime: from.startTime,
		services: from.services.filter((service) => wanted.has(service.ref)),
	});
}

const TRAIN: TrainSpec = {
	startSpeedKmh: 0,
	maxSpeedKmh: 120,
	massTonnes: 200,
	brakeForceTonnes: 100,
	powerKw: 2000,
};

function start(next: Random, cells: Cells): { rear: Cell; front: Cell } {
	const from = pick(next, [cells.all, cells.exits, cells.crossings]);
	const rear = pick(next, from.length ? from : cells.all);
	const beside = cells.all.filter(
		(c) => Math.max(Math.abs(c.gx - rear.gx), Math.abs(c.gy - rear.gy)) === 1,
	);
	const front = pick(next, beside.length ? beside : cells.all);
	return next() < 0.5 ? { rear, front } : { rear: front, front: rear };
}

/** why: the timetables in the repository have few shuttles, splits and joins. */
export function linkedServices(next: Random, cells: Cells): Service[] {
	const repeat = {
		intervalMinutes: 30,
		headcodeIncrement: below(next, 3),
		count: 1 + below(next, 4),
	};
	const t = 36_000 + below(next, 600);
	const train = { ...TRAIN };
	const created = (time: number): Action => ({
		kind: "startNew",
		time,
		...start(next, cells),
	});
	const last = t + 2400 + repeat.count * 1800;
	const shuttle: Service[] = [
		{
			ref: "9S00",
			train,
			actions: [
				created(t),
				{ kind: "finishToShuttle", time: t + 600, nextRef: "9S01" },
			],
		},
		{
			ref: "9S01",
			repeat,
			actions: [
				{
					kind: "startShuttle",
					time: t + 600,
					fromRef: "9S00",
					otherRef: "9S02",
				},
				{ kind: "finishNewService", time: t + 900, nextRef: "9S02" },
			],
		},
		{
			ref: "9S02",
			repeat: { ...repeat },
			actions: [
				{ kind: "startNewService", time: t + 900, fromRef: "9S01" },
				{
					kind: "finishShuttleNewService",
					time: t + 2400,
					nextRef: "9S03",
					otherRef: "9S01",
				},
			],
		},
		{
			ref: "9S03",
			actions: [
				{ kind: "startFromShuttle", time: last, fromRef: "9S02" },
				{ kind: "finishRemainHere" },
			],
		},
	];
	const itself: Service[] = [
		{
			ref: "9N01",
			train,
			repeat,
			actions: [
				{
					kind: "startNewShuttle",
					time: t,
					...start(next, cells),
					otherRef: "9N01",
				},
				{ kind: "finishShuttleRemainHere", time: t + 1800, otherRef: "9N01" },
			],
		},
	];
	const parted: Service[] = [
		{
			ref: "9P01",
			train,
			actions: [
				created(t),
				{
					kind: pick(next, ["frontSplit", "rearSplit"] as const),
					time: t + 60,
					newRef: "9P02",
					massPercent: 30,
					powerPercent: 0,
				},
				{ kind: "joinedBy", time: t + 600, otherRef: "9P02" },
				{ kind: "finishRemainHere" },
			],
		},
		{
			ref: "9P02",
			actions: [
				{ kind: "startFromSplit", time: t + 60, fromRef: "9P01" },
				{ kind: "finishJoin", time: t + 600, otherRef: "9P01" },
			],
		},
	];
	const joining: Service[] = [
		{
			ref: "9J01",
			train,
			actions: [
				created(t),
				{ kind: "joinedBy", time: t + 60, otherRef: "9J02" },
				{ kind: "finishExit", time: t + 90, exits: cells.exits.slice(0, 2) },
			],
		},
		{
			ref: "9J02",
			train,
			actions: [
				created(t),
				{ kind: "finishJoin", time: t + 60, otherRef: "9J01" },
			],
		},
	];
	// why: the four share a train and a repeat, and a change to one must not reach the others.
	return structuredClone([shuttle, itself, parted, joining])
		.filter(() => next() < 0.6)
		.flat()
		.map((service) => structuredClone(service));
}

const TIMES = [0, 5, 10, 11, 60, 86_400, -1, -10, -11, -300, -90_000, 0.5, 29.5];
const NAMES = [
	"",
	" ",
	"\ufeff",
	"\u0085",
	"123456789",
	"🚂🚂🚂🚂",
	"🚂🚂🚂🚂1",
	"1A0X",
	"1A०१",
	"a\n12",
	'q"\\',
	"\u2028",
];
const NUMBERS = [0, -0, 1, -1, 0.5, 50, 99, 99.5, 100, 101, -30, 1e21];
const KINDS: Action["kind"][] = [
	"startNew",
	"finishRemainHere",
	"changeDirection",
	"finishExit",
	"pass",
	"finishJoin",
	"finishToShuttle",
	"startFromShuttle",
];

/** An action of any of `KINDS`, with every field any of them needs. */
function anyAction(next: Random, tt: Timetable, cells: Cells): Action {
	const ref = tt.services.length ? pick(next, tt.services).ref : "1A01";
	const kind = pick(next, KINDS);
	if (kind === "finishRemainHere") return { kind };
	return {
		kind,
		time: 21_600 + below(next, 40_000),
		location: "Nowhere",
		...start(next, cells),
		exits: [pick(next, cells.all)],
		fromRef: ref,
		nextRef: ref,
		otherRef: ref,
	} as unknown as Action;
}

/** Each changes one thing, and does nothing where there is nothing of the sort to change. */
const MUTATIONS: Record<
	string,
	(next: Random, tt: Timetable, service: Service, cells: Cells) => void
> = {
	"delete an action": (next, _, service) => {
		service.actions.splice(below(next, service.actions.length), 1);
	},
	"delete all actions": (next, _, service) => {
		if (next() < 0.2) service.actions = [];
	},
	"add an action": (next, tt, service, cells) => {
		service.actions.splice(
			below(next, service.actions.length + 1),
			0,
			anyAction(next, tt, cells),
		);
	},
	"swap two actions": (next, _, { actions }) => {
		if (actions.length < 2) return;
		const [i, j] = [below(next, actions.length), below(next, actions.length)];
		[actions[i], actions[j]] = [actions[j]!, actions[i]!];
	},
	"swap two times": (next, _, { actions }) => {
		const timed = actions.filter((a) => "time" in a);
		if (!timed.length) return;
		const [a, b] = [pick(next, timed), pick(next, timed)];
		[a.time, b.time] = [b.time, a.time];
	},
	"move a time": (next, _, { actions }) => {
		if (!actions.length) return;
		const action = pick(next, actions) as unknown as Fields;
		for (const name of ["time", "arrive", "depart"]) {
			const time = action[name];
			if (typeof time === "number") action[name] = time + pick(next, TIMES);
		}
	},
	"change a stop": (next, _, { actions }) => {
		const stops = actions.filter((a) => a.kind === "stop");
		if (!stops.length) return;
		const stop = pick(next, stops);
		const { arrive, depart } = stop;
		const change = below(next, 4);
		if (change === 0) delete stop.arrive;
		if (change === 1) delete stop.depart;
		if (change === 2 && arrive !== undefined && depart !== undefined) {
			[stop.arrive, stop.depart] = [depart, arrive];
		}
		if (change === 3) stop.minDwellSeconds = pick(next, NUMBERS);
	},
	"rename a location": (next, _, { actions }) => {
		const calls = actions.filter((a) => a.kind === "stop" || a.kind === "pass");
		if (!calls.length) return;
		const call = pick(next, calls);
		const space = pick(next, [" ", "\t\n", "\ufeff", "\u0085", "\u00a0", "x"]);
		call.location = pick(next, [space + call.location, ...NAMES]);
	},
	"rename a service": (next, tt, service) => {
		service.ref = pick(next, [pick(next, tt.services).ref, ...NAMES]);
	},
	"change a link": (next, tt, { actions }) => {
		const linked = actions.filter((a) => refsIn(a).length);
		if (!linked.length) return;
		const action = pick(next, linked) as unknown as Fields;
		const name = pick(
			next,
			REFS.filter((n) => n in action),
		);
		action[name] = pick(next, ["9Z99", "", pick(next, tt.services).ref]);
	},
	"delete a service": (_, tt, service) => {
		tt.services.splice(tt.services.indexOf(service), 1);
	},
	"copy a service": (_, tt, service) => {
		tt.services.push(structuredClone(service));
	},
	"change a repeat": (next, _, service) => {
		if (service.repeat && next() < 0.3) {
			delete service.repeat;
			return;
		}
		const repeat = service.repeat ?? {
			intervalMinutes: 30,
			headcodeIncrement: 1,
			count: 2,
		};
		const change = below(next, 4);
		if (change === 0) repeat.intervalMinutes = pick(next, NUMBERS);
		if (change === 1) repeat.headcodeIncrement = below(next, 5) - 2;
		if (change === 2) repeat.count = below(next, 4) - 1;
		service.repeat = repeat;
	},
	"change a train": (next, _, service) => {
		if (service.train && next() < 0.2) {
			delete service.train;
			return;
		}
		const train = service.train ?? { ...TRAIN };
		const names = [...Object.keys(TRAIN), "signallerSpeedKmh"] as const;
		(train as unknown as Fields)[pick(next, names)] = pick(next, NUMBERS);
		service.train = train;
	},
	"change a split": (next, _, { actions }) => {
		for (const action of actions) {
			if (action.kind !== "frontSplit" && action.kind !== "rearSplit") continue;
			const name = pick(next, ["massPercent", "powerPercent"] as const);
			if (next() < 0.2) delete action[name];
			else action[name] = pick(next, NUMBERS);
		}
	},
	"change a start": (next, _, { actions }, cells) => {
		for (const action of actions) {
			if (action.kind !== "startNew" && action.kind !== "startNewShuttle") {
				continue;
			}
			Object.assign(action, start(next, cells));
			const change = below(next, 6);
			if (change === 0) action.rear = action.front;
			if (change === 1) action.front = pick(next, cells.all);
			if (change === 2) action.rear = { gx: -2_147_483_648, gy: 7 };
			if (change === 3) action.front = { gx: action.rear.gx + 1, gy: 99_999 };
		}
	},
	"change the exits": (next, _, { actions }, cells) => {
		for (const action of actions) {
			if (action.kind !== "finishExit") continue;
			const change = below(next, 4);
			if (change === 0) action.exits = [];
			if (change === 1) action.exits.push(pick(next, cells.all));
			if (change === 2) action.exits.unshift({ gx: 99_999, gy: -5 });
			if (change === 3 && cells.exits.length) {
				action.exits = [pick(next, cells.exits)];
			}
		}
	},
	"add a warning": (next, _, { actions }) => {
		const action = actions.at(next() < 0.7 ? -1 : 0);
		if (action) action.warning = next() < 0.8;
	},
	"change the timetable": (next, tt) => {
		const change = below(next, 6);
		if (change === 0) (tt as { version: number }).version = below(next, 4);
		if (change === 1) tt.startTime = pick(next, NUMBERS);
		if (change === 2) tt.startTime = 86_400;
		if (change === 3) tt.services = [];
	},
};

/** Changes one to five things, and names them. */
export function mutate(next: Random, tt: Timetable, cells: Cells): string[] {
	const done = Array.from({ length: 1 + below(next, 5) }, () =>
		pick(next, Object.keys(MUTATIONS)),
	);
	for (const name of done) {
		if (tt.services.length) {
			MUTATIONS[name]?.(next, tt, pick(next, tt.services), cells);
		}
	}
	return done;
}
