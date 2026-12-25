//! Imports the TypeScript engine and its test sources from a web checkout, without writing to it.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { registerHooks, stripTypeScriptTypes } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { hooks as engineHooks } from "./engineShim.ts";

export type Web = Awaited<ReturnType<typeof loadWeb>>;

function git(web: string, ...args: string[]): string {
	return execFileSync("git", ["-C", web, ...args], {
		encoding: "utf8",
		// why: `status` would otherwise refresh the index, which is a write to the checkout.
		env: { ...process.env, GIT_OPTIONAL_LOCKS: "0" },
	}).trim();
}

/** why: a trace names a commit, so what it was recorded from must be that commit. */
export function sourceCommit(web: string): string {
	const changed = git(
		web,
		"status",
		"--porcelain",
		"--untracked-files=all",
		"--",
		"packages/shared",
		"test-data",
	);
	if (changed) {
		throw new Error(
			`Refusing to record, ${web} differs from HEAD:\n${changed}`,
		);
	}
	return git(web, "rev-parse", "HEAD");
}

export async function loadWeb(path: string) {
	const root = resolve(path);
	const src = join(root, "packages/shared/src");
	const srcUrl = `${pathToFileURL(src).href}/`;
	const arbitrariesUrl = `${srcUrl}sim/__tests__/arbitraries.ts`;
	const shimUrl = new URL("./engineShim.ts", import.meta.url).href;
	const vitestUrl = new URL("./vitestShim.ts", import.meta.url).href;

	registerHooks({
		resolve(specifier, context, next) {
			const parent = context.parentURL ?? "";
			// why: the test sources build their own engines, so theirs are swapped for recorded ones.
			if (
				specifier === "../engine" &&
				/\/__tests__\/(arbitraries|sim-scenarios|fixtures|\w+\.test)\.ts$/.test(
					parent,
				)
			) {
				return { url: shimUrl, shortCircuit: true };
			}
			if (specifier === "vitest" && parent.startsWith(srcUrl)) {
				return { url: vitestUrl, shortCircuit: true };
			}
			// why: the tool must share the one fast-check the arbitraries are built with.
			if (specifier === "fast-check") {
				return next(specifier, { ...context, parentURL: arbitrariesUrl });
			}
			if (parent.startsWith(srcUrl) && specifier.startsWith(".")) {
				for (const tail of ["", ".ts", "/index.ts"]) {
					try {
						const found = next(specifier + tail, context);
						if (!found.url.endsWith("/")) return found;
					} catch {}
				}
			}
			return next(specifier, context);
		},
		load(url, context, next) {
			if (url.startsWith(srcUrl) && url.endsWith(".json")) {
				const source = `export default ${readFileSync(new URL(url), "utf8")}`;
				return { format: "module", source, shortCircuit: true };
			}
			if (!url.startsWith(srcUrl) || !url.endsWith(".ts")) {
				return next(url, context);
			}
			const source = stripTypeScriptTypes(
				readFileSync(new URL(url), "utf8"),
				// why: the web sources use enums and parameter properties. Node 26 dropped this mode, and its types with it.
				{ mode: "transform" as "strip", sourceUrl: url },
			);
			return { format: "module", source, shortCircuit: true };
		},
	});

	const load = <T>(file: string): Promise<T> => import(`${srcUrl}${file}.ts`);
	const [
		engine,
		chances,
		graph,
		mapModule,
		serialization,
		mapSchema,
		timetableSchema,
		snapshot,
		railos,
		arbitraries,
		scenarios,
		fixtures,
		signaller,
		fastCheck,
	] = await Promise.all([
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/engine.ts")
		>("sim/engine"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/chances.ts")
		>("sim/chances"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/graph.ts")
		>("sim/graph"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/railway/map/map.ts")
		>("railway/map/map"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/railway/map/map-serialization.ts")
		>("railway/map/map-serialization"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/railway/map/map-schema.ts")
		>("railway/map/map-schema"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/railway/timetable/timetable-schema.ts")
		>("railway/timetable/timetable-schema"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/snapshot.ts")
		>("sim/snapshot"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/railway/railos/index.ts")
		>("railway/railos/index"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/__tests__/arbitraries.ts")
		>("sim/__tests__/arbitraries"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/__tests__/sim-scenarios.ts")
		>("sim/__tests__/sim-scenarios"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/__tests__/fixtures.ts")
		>("sim/__tests__/fixtures"),
		load<
			typeof import("../../../rail-op-sim/packages/shared/src/sim/__tests__/signaller.ts")
		>("sim/__tests__/signaller"),
		import("fast-check"),
	]);
	engineHooks.real = engine.createEngine;
	engineHooks.emptyCounters = engine.emptyCounters;
	return {
		root,
		commit: sourceCommit(root),
		engine,
		chances,
		graph,
		mapModule,
		serialization,
		mapSchema,
		timetableSchema,
		snapshot,
		railos,
		arbitraries,
		scenarios,
		fixtures,
		signaller,
		fc: fastCheck.default,
	};
}

export type MapDocument = ReturnType<Web["serialization"]["serializeMap"]>;
