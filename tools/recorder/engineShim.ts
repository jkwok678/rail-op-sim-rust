//! Stands in for `../engine` inside the web test sources, so the engines they make can be recorded.
import type {
	Engine,
	EngineOptions,
} from "../../../rail-op-sim/packages/shared/src/sim/engine.ts";

export const hooks: {
	real?: (options: EngineOptions) => Engine;
	record?: ((options: EngineOptions) => Engine) | undefined;
} = {};

export function createEngine(options: EngineOptions): Engine {
	const make = hooks.record ?? hooks.real;
	if (!make) throw new Error("the web engine is not loaded");
	return make(options);
}
