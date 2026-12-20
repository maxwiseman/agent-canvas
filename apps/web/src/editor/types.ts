export type Point = { x: number; y: number };
export type Rect = Point & { w: number; h: number };
export type Ink = { rgb: number } | { swatch: number };
export type Align = "start" | "center" | "end";
export type Product =
	| "poster"
	| "story"
	| "social"
	| "website"
	| "mobile"
	| "t_shirt"
	| "hoodie"
	| "brochure"
	| "pass";
export const products: readonly [Product, string, number, number][] = [
	["poster", "Poster", 1200, 1800],
	["social", "Social post", 1080, 1080],
	["story", "Story", 1080, 1920],
	["website", "Website", 1440, 1024],
	["mobile", "Mobile", 393, 852],
	["t_shirt", "T-shirt", 1200, 1200],
	["hoodie", "Hoodie", 1200, 1200],
	["brochure", "Brochure", 1650, 1275],
	["pass", "Pass", 900, 450],
];
export type TextStyle = {
	text: string;
	family: string;
	size: number;
	weight: number;
	tracking: number;
	line_height: number;
	italic: boolean;
	align: Align;
};
export type Contour = {
	vertices: { at: Point; incoming: Point; outgoing: Point }[];
	closed: boolean;
};
export type Kind =
	| {
			type:
				| "page"
				| "frame"
				| "group"
				| "component"
				| "section"
				| "rectangle"
				| "ellipse";
	  }
	| { type: "line"; reverse: boolean; arrow: boolean }
	| { type: "polygon"; sides: number; inner: number | null }
	| { type: "instance"; source: number; overrides?: Record<number, string> }
	| ({ type: "text" } & TextStyle)
	| { type: "vector"; paths: Contour[] }
	| { type: "image"; data_uri: string };
export type AutoLayout = {
	flow: "row" | "column" | "grid";
	gap: number;
	padding: number;
	align: Align;
	columns: number;
	hug: boolean;
};
export type Layer = {
	id: number;
	name: string;
	kind: Kind;
	bounds: Rect;
	fill: Ink | null;
	stroke: { ink: Ink; width: number } | null;
	gradient: { end: Ink; radial: boolean; angle: number } | null;
	shadow: { ink: Ink; blur: number; opacity: number; offset: Point } | null;
	rotation: number;
	radius: number;
	opacity: number;
	hidden: boolean;
	locked: boolean;
	clip: boolean;
	horizontal: string;
	vertical: string;
	layout: AutoLayout | null;
	product?: Product;
	children?: Layer[];
};
export type Note = {
	text: string;
	answer?: string;
	context: string;
	layer: number | null;
	feedback: boolean;
	pin?: {
		id: number;
		resolved: boolean;
		anchor: { page: number; layer?: number; point: Point };
		replies: { text: string; from_agent: boolean }[];
	};
};
export type Model = { provider: "cloud" | "chatgpt"; model: string };
export type Agent = {
	id: number;
	name: string;
	trainer: boolean;
	model: Model;
	avatar: number;
	notes: Note[];
};
export type Finding = {
	rule: number;
	page: number;
	layer: number;
	name: string;
	expected: string;
	actual: string;
	severity: string;
};
export type Report = {
	rule: number;
	issues: number;
	checked: number;
	examples: Finding[];
	skipped: number;
	ignored: { finding: Finding; reason: string }[];
};
export type Rule = {
	id: number;
	enabled: boolean;
	spec: {
		severity: string;
		rationale: string;
		product?: Product;
		layer?: string;
		check: { kind: string; [k: string]: unknown };
	};
};
export type CanvasDoc = {
	name: string;
	version: number;
	next_id: number;
	design_md: string;
	pages: Layer[];
	agents?: Agent[];
	rules: Rule[];
	logos?: {
		id: number;
		name: string;
		variants: { name: string; source: number }[];
	}[];
	swatches: { id: number; name: string; rgb: number }[];
	exceptions?: { rule: number; layer: number; reason: string }[];
};
export type View = {
	page: Layer;
	bounds: Rect | null;
	pins: {
		id: number;
		point: Point;
		agent: number;
		resolved: boolean;
		text: string;
	}[];
};
export type Command = { op: string; [k: string]: unknown };
export type Op = { type: string; [k: string]: unknown };
export type Change = { path: unknown[]; before?: unknown; after?: unknown };
export type Output = {
	document: CanvasDoc;
	result: {
		selection: number[];
		page: number;
		agent?: number;
		note?: number;
		pin?: number;
	};
};
export type Engine = <T = Output>(doc: CanvasDoc | null, op: Op) => T;
export type Tool =
	| "select"
	| "frame"
	| "section"
	| "rectangle"
	| "ellipse"
	| "polygon"
	| "star"
	| "line"
	| "arrow"
	| "pen"
	| "pencil"
	| "text"
	| "image"
	| "hand"
	| "comment";
export type Run = {
	id: string;
	baseRevision: number;
	revision?: number;
	agentId: string;
	note: number;
	status: "running" | "complete" | "failed" | "conflict";
	phase: string;
	step: number;
};
export type Head = {
	id: string;
	name: string;
	revision: number;
	updatedAt?: string;
};
export type Remote = Head & { document: CanvasDoc };
export const center = (a: Rect): Point => ({
	x: a.x + a.w / 2,
	y: a.y + a.h / 2,
});
export const bounds = (a: Point, b: Point): Rect => ({
	x: Math.min(a.x, b.x),
	y: Math.min(a.y, b.y),
	w: Math.max(1, Math.abs(a.x - b.x)),
	h: Math.max(1, Math.abs(a.y - b.y)),
});
export const offset = (p: Point, q: Point) => ({ x: p.x - q.x, y: p.y - q.y });
export const clamp = (n: number, min: number, max: number) =>
	Math.min(max, Math.max(min, n));
export const hex = (rgb: number) => `#${rgb.toString(16).padStart(6, "0")}`;
export function paint(doc: CanvasDoc, ink: Ink | null) {
	if (!ink) return "none";
	return hex(
		"swatch" in ink
			? (doc.swatches.find((c) => c.id === ink.swatch)?.rgb ?? 0)
			: ink.rgb,
	);
}
export function box(items: Rect[]): Rect | undefined {
	if (!items.length) return;
	const x = Math.min(...items.map((i) => i.x));
	const y = Math.min(...items.map((i) => i.y));
	return {
		x,
		y,
		w: Math.max(...items.map((i) => i.x + i.w)) - x,
		h: Math.max(...items.map((i) => i.y + i.h)) - y,
	};
}
export function layers(doc: CanvasDoc) {
	const byId = new Map<
		number,
		{ node: Layer; world: Rect; page: number; parent?: Layer; locked: boolean }
	>();
	function visit(
		node: Layer,
		page: number,
		x: number,
		y: number,
		parent?: Layer,
		locked = false,
	) {
		const world = {
			...node.bounds,
			x: x + node.bounds.x,
			y: y + node.bounds.y,
		};
		const blocked = locked || node.locked || node.hidden;
		byId.set(node.id, { node, world, page, parent, locked: blocked });
		for (const n of node.children ?? [])
			visit(n, page, world.x, world.y, node, blocked);
	}
	for (const page of doc.pages) visit(page, page.id, 0, 0);
	return byId;
}
export function defaultKind(tool: Tool, reverse = false): Kind {
	switch (tool) {
		case "line":
		case "arrow":
			return { type: "line", arrow: tool === "arrow", reverse };
		case "polygon":
		case "star":
			return {
				type: "polygon",
				sides: tool === "star" ? 5 : 3,
				inner: tool === "star" ? 0.48 : null,
			};
		case "text":
			return {
				type: "text",
				text: "Text",
				family: "Helvetica Neue",
				size: 42,
				weight: 500,
				italic: false,
				tracking: 0,
				line_height: 1.2,
				align: "start",
			};
		case "frame":
		case "section":
		case "ellipse":
			return { type: tool };
		default:
			return { type: "rectangle" };
	}
}
export const set = (id: number, field: string, value: unknown): Command => ({
	op: "set",
	id,
	property: { field, value },
});
export const apply = (op: string, data: object): Command => ({
	op: "apply",
	edit: { op, ...data },
});
export const describe = (error: unknown) =>
	error instanceof Error
		? error.message
		: "Something went wrong. Please retry.";
export const models = [
	["openai/gpt-5-mini", "GPT-5 mini"],
	["openai/gpt-5.4-mini", "GPT-5.4 mini"],
	["google/gemini-3.5-flash", "Gemini 3.5 Flash"],
	["anthropic/claude-sonnet-4.6", "Claude Sonnet 4.6"],
] as const;
