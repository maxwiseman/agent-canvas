import { z } from "zod";

export const id = z.int().positive();
export const product = z.enum([
	"deck",
	"carousel",
	"pdf",
	"poster",
	"brochure",
	"social",
	"story",
	"website",
	"mobile",
	"t_shirt",
	"hoodie",
	"pass",
]);
export const bounds = z.object({
	x: z.number(),
	y: z.number(),
	w: z.number().positive(),
	h: z.number().positive(),
});
const point = z.object({ x: z.number(), y: z.number() });
const anchor = { path: z.int().nonnegative(), index: z.int().nonnegative() };
export const pathEdit = z.discriminatedUnion("op", [
	z.object({
		op: z.literal("move"),
		...anchor,
		at: point.optional(),
		incoming: point.optional(),
		outgoing: point.optional(),
	}),
	z.object({
		op: z.literal("insert"),
		...anchor,
		at: point,
		incoming: point.optional(),
		outgoing: point.optional(),
	}),
	z.object({ op: z.literal("split"), ...anchor, t: z.number().gt(0).lt(1) }),
	z.object({ op: z.literal("remove"), ...anchor }),
	z.object({ op: z.literal("close"), path: anchor.path, closed: z.boolean() }),
]);
const label = z.string().trim().min(1).max(160);
const style = {
	text: z.string().max(5000).optional(),
	size: z.number().positive().optional(),
	family: label.optional(),
	weight: z.int().min(1).max(1000).optional(),
	tracking: z.number().optional(),
	radius: z.number().nonnegative().optional(),
	rotation: z.number().optional(),
	opacity: z.number().min(0).max(1).optional(),
};
const mark = z.object({
	shape: z.enum(["text", "rectangle", "ellipse", "logo"]),
	name: label,
	bounds,
	fill: label.optional(),
	source: id
		.optional()
		.describe(
			"Logo component source id, required for logo. Width fixes scale and height follows its aspect ratio.",
		),
	...style,
	align: z.enum(["start", "center", "end"]).optional(),
	line_height: z.number().optional(),
});
export const design = z.object({
	product,
	name: label,
	background: label,
	layers: z.array(mark).max(120),
	surfaces: z
		.array(
			z.object({
				name: label,
				background: label,
				layers: z.array(mark).min(1).max(120),
				notes: z.string().max(8000).optional(),
				section: z.string().max(64).optional(),
				transition: z.enum(["cut", "fade", "push"]).optional(),
			}),
		)
		.min(1)
		.max(64)
		.optional(),
});
export const edits = z
	.array(
		z.discriminatedUnion("op", [
			z.object({ op: z.literal("insert"), parent: id, layer: mark }),
			z.object({
				op: z.literal("update"),
				id,
				name: label.optional(),
				bounds: bounds.optional(),
				fill: label.optional(),
				...style,
			}),
		]),
	)
	.min(1)
	.max(100);

const check = z.discriminatedUnion("kind", [
	z.object({
		kind: z.literal("logo_clear_space"),
		logo: id.optional(),
		value: z.number().positive(),
		unit: z.enum(["pixels", "height", "width"]),
	}),
	z.object({
		kind: z.literal("logo_width"),
		logo: id.optional(),
		px: z.number().positive(),
	}),
	z.object({
		kind: z.enum(["required_logo", "logo_proportions"]),
		logo: id.optional(),
	}),
	z.object({
		kind: z.literal("review"),
		instruction: z.string().min(1).max(2048),
	}),
	z.object({
		kind: z.enum(["palette", "linked_colors", "within_frame", "no_empty_text"]),
	}),
	z.object({
		kind: z.enum(["inset", "layout_step", "minimum_text"]),
		px: z.number().positive(),
	}),
	z.object({ kind: z.literal("typeface"), family: label }),
	z.object({ kind: z.literal("contrast"), ratio: z.number().min(1).max(21) }),
	z.object({ kind: z.literal("required_layer"), name: label }),
	z.object({ kind: z.literal("product_size"), width: id, height: id }),
	z.object({
		kind: z.literal("property"),
		property: z.enum([
			"x",
			"y",
			"width",
			"height",
			"rotation",
			"radius",
			"opacity",
			"font_size",
			"font_weight",
			"tracking",
			"line_height",
			"gap",
			"padding",
			"stroke_width",
		]),
		test: z.enum(["at_least", "at_most", "equal"]),
		value: z.number(),
	}),
]);

export const rule = z.object({
	check,
	product: product.optional(),
	layer: label.optional(),
	severity: z.enum(["warning", "error"]).optional(),
	rationale: z.string().min(1).max(800),
});
export const lesson = z.object({
	example: id,
	guide: z.string().trim().min(1).max(32000),
	brief: z.string().trim().min(1).max(1800),
	rule,
});
