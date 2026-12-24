//! What a set of traces reaches: commands accepted and refused, and the kinds of refusal, log line and message.
import type { Trace } from "./trace.ts";

const shape = (text: string): string =>
	text
		.replace(/^\d\d:\d\d:\d\d/, "")
		.replace(/\b\d[A-Z]\d\d\b/g, "<train>")
		.replace(/\bat [^;.]+/, "at <place>")
		.replace(/\d+/g, "N");

function keys(trace: Trace): string[] {
	const found: string[] = [];
	for (const step of trace.steps) {
		if (!("cmd" in step) || !step.result) continue;
		const { ok, message } = step.result;
		found.push(`command ${step.cmd.type} ${ok ? "accepted" : "refused"}`);
		if (!ok && message) found.push(`refusal ${shape(message)}`);
	}
	for (const { log, view } of trace.checkpoints) {
		for (const line of log) found.push(`log ${shape(line.text)}`);
		if (view.message) found.push(`message ${shape(view.message.text)}`);
	}
	return found;
}

/** Takes the `count` traces that add the most kinds, at least `calm` of them needing nothing. */
export function pick(pool: Trace[], count: number, calm: number): Trace[] {
	const left = pool.map((trace) => ({ trace, keys: new Set(keys(trace)) }));
	const seen = new Set<string>();
	const chosen: Trace[] = [];
	while (chosen.length < count && left.length > 0) {
		const calmOnly = chosen.filter((t) => t.needs.length === 0).length < calm;
		let best = -1;
		let bestScore = -1;
		for (const [i, candidate] of left.entries()) {
			if (calmOnly && candidate.trace.needs.length > 0) continue;
			const added = [...candidate.keys].filter((key) => !seen.has(key)).length;
			// why: among equals the longer session is worth more, but a huge one is not worth its size.
			const score = added * 1e6 + Math.min(candidate.trace.steps.length, 600);
			if (score > bestScore) [best, bestScore] = [i, score];
		}
		const [taken] = best < 0 ? [] : left.splice(best, 1);
		if (!taken) break;
		for (const key of taken.keys) seen.add(key);
		chosen.push(taken.trace);
	}
	return chosen;
}

export function stats(traces: Trace[]): string {
	const counts = new Map<string, number>();
	for (const trace of traces) {
		for (const key of keys(trace)) counts.set(key, (counts.get(key) ?? 0) + 1);
	}
	const lines = [...counts.keys()]
		.sort()
		.map((key) => `${String(counts.get(key)).padStart(7)}  ${key}`);
	const calm = traces.filter((t) => t.needs.length === 0);
	const sum = (set: Trace[]) => set.reduce((n, t) => n + t.steps.length, 0);
	return `${lines.join("\n")}\n${traces.length} traces, ${sum(traces)} steps; ${calm.length} need nothing, ${sum(calm)} steps`;
}
