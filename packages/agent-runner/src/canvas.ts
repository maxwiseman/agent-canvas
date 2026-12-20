// The database stores compact JSON. Large images have separate authenticated
// chunks, keeping the normal request and response under the function body cap.
export const MAX_MANIFEST = 3_800_000;
export const MAX_CHUNK = 2 * 1024 * 1024;
export const MAX_DOCUMENT = 128 * 1024 * 1024;
export type Layer = {
	id: number;
	name: string;
	children?: Layer[];
	kind: {
		type: string;
		data_uri?: string;
		pdf?: string;
		text?: string;
		[key: string]: unknown;
	};
	product?: string;
	collection?: string;
	surface?: {
		notes: string;
		section: string;
		skipped: boolean;
		transition: "cut" | "fade" | "push";
	};
	bounds: { x: number; y: number; w: number; h: number };
	fill?: { rgb?: number; swatch?: number };
	stroke?: unknown;
	gradient?: unknown;
	radius?: number;
	rotation: number;
	opacity: number;
	hidden: boolean;
	locked: boolean;
};
export type Pause = {
	reason: "budget" | "steps" | "tokens" | "length";
	key: string;
};
export type ToolActivity = {
	tool: string;
	status: "running" | "complete" | "failed";
	title: string;
	detail: string;
};
export type Note = {
	pause?: Pause;
	trace?: ToolActivity[];
	text: string;
	context: string;
	layer: number | null;
	feedback: boolean;
	answer?: string;
	pin?: {
		id: number;
		resolved: boolean;
		anchor: { page: number; layer?: number; point: { x: number; y: number } };
		replies: { text: string; from_agent: boolean }[];
	};
};
export type Agent = {
	model?: { provider: "cloud" | "chatgpt"; model: string };
	id: number;
	name: string;
	notes?: Note[];
	trainer: boolean;
	avatar: number;
};
export type Canvas = {
	version: number;
	next_id: number;
	name: string;
	design_md: string;
	agents?: Agent[];
	rules: unknown[];
	logos?: {
		id: number;
		name: string;
		variants: { name: string; source: number }[];
	}[];
	exceptions?: { layer: number; rule: number; reason: string }[];
	pages: Layer[];
	swatches: { id: number; name: string; rgb: number }[];
};
export type Operation = Record<string, unknown> & { type: string };
export type EngineResult = {
	svg?: string;
	error?: string;
	document?: Canvas;
	result?: Record<string, unknown>;
	name?: string;
	assets?: string[];
	reports?: unknown[];
	changes?: unknown[];
};
type Bindings = {
	memory: WebAssembly.Memory;
	reserve: (n: number) => number;
	run: () => number;
	length: () => number;
};

export class CanvasError extends Error {}
export type Engine = (document: unknown, action: Operation) => EngineResult;
export function engine(binary: Uint8Array): Engine {
	const module = new WebAssembly.Module(Uint8Array.from(binary));
	return function execute(document, action) {
		const input = Buffer.from(JSON.stringify({ document, action }));
		if (input.length > MAX_MANIFEST * 3 + 512_000)
			throw new CanvasError("This edit exceeds the project size limit.");
		// Give each request its own linear memory. A failed edit cannot leave state
		// behind for the next user of this function instance.
		const wasm = new WebAssembly.Instance(module)
			.exports as unknown as Bindings;
		const start = wasm.reserve(input.length);
		new Uint8Array(wasm.memory.buffer, start, input.length).set(input);
		const ptr = wasm.run();
		const output: EngineResult = JSON.parse(
			Buffer.from(wasm.memory.buffer, ptr, wasm.length()).toString(),
		);
		if (output.error) throw new CanvasError(output.error.slice(0, 320));
		return output;
	};
}
export function layers(doc: Canvas) {
	const items: {
		node: Layer;
		page: number;
		parent?: number;
		product?: Layer;
	}[] = [];
	function visit(node: Layer, page: number, parent?: number, product?: Layer) {
		const frame = node.product ? node : product;
		items.push({ node, page, parent, product: frame });
		for (const child of node.children ?? []) visit(child, page, node.id, frame);
	}
	for (const page of doc.pages) visit(page, page.id);
	return items;
}
