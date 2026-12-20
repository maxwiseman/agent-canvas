import type { CanvasDoc, Change, Engine } from "./types";

type Wasm = {
	memory: WebAssembly.Memory;
	reserve: (len: number) => number;
	run: () => number;
	length: () => number;
};
const encode = new TextEncoder();
const decode = new TextDecoder();

// One instance belongs to one open editor. Inputs and results are copied
// before the next invocation. A call can grow memory and detach older views.
export function bind(module: WebAssembly.Module): Engine {
	const api = new WebAssembly.Instance(module).exports as unknown as Wasm;
	return (document, action) => {
		const bytes = encode.encode(JSON.stringify({ document, action }));
		if (bytes.byteLength > 16 * 1024 * 1024)
			throw new Error("This edit is too large. Try a smaller selection.");
		const begin = api.reserve(bytes.byteLength);
		new Uint8Array(api.memory.buffer, begin, bytes.byteLength).set(bytes);
		const ptr = api.run();
		const data = JSON.parse(
			decode.decode(new Uint8Array(api.memory.buffer, ptr, api.length())),
		);
		if (data.error) throw new Error(data.error);
		return data;
	};
}

let shared: Promise<WebAssembly.Module> | undefined;
export async function loadEngine() {
	shared ??= fetch("/canvas.wasm")
		.then(async (response) => {
			if (!response.ok) throw new Error("Unable to load the drawing engine.");
			return WebAssembly.compile(await response.arrayBuffer());
		})
		.catch((error) => {
			shared = undefined;
			throw error;
		});
	return bind(await shared);
}

export function diff(run: Engine, original: CanvasDoc, updated: CanvasDoc) {
	return original === updated
		? []
		: run<{ changes: Change[] }>(original, { type: "diff", updated }).changes;
}
export function patch(run: Engine, doc: CanvasDoc, changes: Change[]) {
	return changes.length ? run(doc, { type: "apply", changes }).document : doc;
}
export function merge(
	run: Engine,
	base: CanvasDoc,
	edited: CanvasDoc,
	head: CanvasDoc,
) {
	return base === edited ? head : patch(run, head, diff(run, base, edited));
}
