//! The canonical JSON form, its digest and a path-level diff. README.md defines the form.

/** why: anything JSON would lose or change silently is refused, so a trace cannot hide it. */
export function canonical(value: unknown, path = "$"): string {
	switch (typeof value) {
		case "number":
			if (!Number.isFinite(value)) throw new Error(`${path} is ${value}`);
			return Object.is(value, -0) ? "-0" : String(value);
		case "string":
			// why: serde_json cannot read a lone surrogate.
			if (!value.isWellFormed())
				throw new Error(`${path} has a lone surrogate`);
			return JSON.stringify(value);
		case "boolean":
			return String(value);
		case "object":
			break;
		default:
			throw new Error(`${path} is ${typeof value}`);
	}
	if (value === null) return "null";
	if (Array.isArray(value)) {
		let out = "[";
		for (let i = 0; i < value.length; i++) {
			out += `${i ? "," : ""}${canonical(value[i], `${path}.${i}`)}`;
		}
		return `${out}]`;
	}
	const proto: unknown = Object.getPrototypeOf(value);
	if (proto !== Object.prototype && proto !== null) {
		throw new Error(`${path} is not a plain object (Map, Set or a class)`);
	}
	const object = value as Record<string, unknown>;
	let out = "";
	// why: the default sort compares UTF-16 code units.
	for (const key of Object.keys(object).sort()) {
		const item = object[key];
		if (item === undefined) continue;
		out += `${out ? "," : ""}${JSON.stringify(key)}:${canonical(item, `${path}.${key}`)}`;
	}
	return `{${out}}`;
}

/** why: four 16-bit limbs, as BigInt is far too slow for the megabytes a long session hashes. */
export function fnv1a64(text: string): string {
	let a = 0x2325;
	let b = 0x8422;
	let c = 0x9ce4;
	let d = 0xcbf2;
	for (const byte of Buffer.from(text, "utf8")) {
		a ^= byte;
		// The prime is 2^40 + 0x1b3.
		const t0 = a * 0x1b3;
		const t1 = b * 0x1b3 + (t0 >>> 16);
		const t2 = c * 0x1b3 + a * 0x100 + (t1 >>> 16);
		const t3 = d * 0x1b3 + b * 0x100 + (t2 >>> 16);
		a = t0 & 0xffff;
		b = t1 & 0xffff;
		c = t2 & 0xffff;
		d = t3 & 0xffff;
	}
	return [d, c, b, a]
		.map((limb) => limb.toString(16).padStart(4, "0"))
		.join("");
}

/** The first place two values differ, or null. */
export function firstDifference(
	want: unknown,
	got: unknown,
	path: string,
): string | null {
	if (Object.is(want, got)) return null;
	if (
		typeof want === "object" &&
		typeof got === "object" &&
		want !== null &&
		got !== null &&
		Array.isArray(want) === Array.isArray(got)
	) {
		const w = want as Record<string, unknown>;
		const g = got as Record<string, unknown>;
		for (const key of new Set([...Object.keys(w), ...Object.keys(g)])) {
			const found = firstDifference(w[key], g[key], `${path}.${key}`);
			if (found) return found;
		}
		return null;
	}
	const show = (v: unknown) =>
		Object.is(v, -0) ? "-0" : (JSON.stringify(v) ?? "nothing").slice(0, 120);
	return `${path}: the trace has ${show(want)}, the engine gives ${show(got)}`;
}
