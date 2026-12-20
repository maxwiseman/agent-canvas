import { type ToolSet, tool } from "ai";
import { z } from "zod";
import { CanvasError, type Engine, layers, type Operation } from "./canvas";
import { getNote, inspect } from "./context";
import type { Run } from "./runner";
import { bounds, design, edits, id, lesson, pathEdit, rule } from "./schema";

const descriptions = {
	edit_surfaces:
		"Manage ordered slides, pages, screens, cards or garment sides. root is the collection ID. Use add with optional after ID and template surface ID to reuse a layout with fresh IDs, duplicate to retain notes, move to a zero-based index, update metadata, remove, or arrange the grid. Returns the new order. Use edit_layers to edit individual frames.",
	preview_artwork:
		"See the actual rendered artwork in the next model step. Pass page, product, frame, group, linked instance, vector, text or placed image IDs. Select the image layer marked PDF without cropping to read the whole attached PDF. Optional crop in design pixels relative to the top left of the full preview. Garments show flat print artwork.",
	inspect_vector:
		"Read up to 64 exact path points, incoming and outgoing Bézier control points and segment commands, in layer-local px. Page with offset.",
	edit_vector:
		"Edit contour points and handles atomically. Use zero-based path and point indices from inspect_vector, in layer-local pixels. Move carries handles unless overridden, insert goes before index, split subdivides the following curve at t. Convert a basic shape only with convert=true.",
	inspect_canvas:
		"Read editable layer IDs, products, colors, text, and parent-relative bounds. Pass a layer ID for its subtree. Use offset to page through results.",
	design_product:
		"Create an editable product. For an ordered deck (1920x1080), carousel (1080 square), brochure, PDF, website, mobile, t_shirt or hoodie, send surfaces in playback order with individual names, colors, editable layers and optional speaker notes, section starts and transitions. Set top-level layers to [] when using surfaces. For garments put Front then Back. Preview the returned collection ID as a contact sheet and surface IDs for detail. Width by height in px: poster 1200x1800, story 1080x1920, social 1080x1080, brochure 1650x1275, website 1440x1024, mobile 393x852, t_shirt or hoodie 1200x1200, pass 900x450. Layers are ordered back to front. Specify text, size and weight on text layers. Colors use swatch names or #RRGGBB. Use shape logo and a variant source ID for linked artwork.",
	edit_layers:
		"Apply a single validated set of updates or insertions to existing layers by ID. Bounds use local x, y, w, h. Use a swatch name or hex fill.",
	add_rule:
		"Add a reusable advisory brand rule. Layer is an optional exact role name. Use review for qualitative guidance. Severity indicates priority. Logo checks reference a family ID.",
	train_style:
		"Update the full guide, create a rule, and request a fresh design from an independent brief. Provide the example product frame ID. The trial can verify measurable issues observed in the example. Other results stay available for review.",
	ignore_here:
		"Ignore a rule for this layer or instance only. Use discretion for intentional exceptions. Leave a short reason when it helps.",
	change_avatar: "Set your own reproducible avatar seed.",
	switch_logo:
		"Swap a linked logo instance to another variant source from the same logo family while retaining center and width.",
	restore_check:
		"Restore the check for this layer, keeping other exceptions in place.",
	write_guide:
		"Write the full project DESIGN.md. Use for visual and qualitative preferences. Optionally add new named color swatches using #RRGGBB. Existing names and colors are preserved.",
	check_design:
		"Run the same enabled project rules as the desktop inspector. Optionally scope checks to a single product or layer ID.",
};

export type Submission = {
	guide?: boolean;
	lesson?: boolean;
	trial?: { passed: boolean; reproduced: boolean; issues: unknown };
};
export function designTools(
	run: Run,
	canvas: Engine,
	submission: Submission,
): ToolSet {
	const { agent, note } = getNote(run.draft, run.agentId, run.note);
	// Direct ChatGPT plan requests use OpenAI's namespaced function tools.
	const options = run.local
		? {
				providerOptions: {
					openai: {
						namespace: {
							name: "canvas",
							description: "Inspect and edit the current project.",
						},
					},
				},
			}
		: {};
	function define<T extends z.ZodType>(
		name: keyof typeof descriptions,
		schema: T,
		work: (args: z.output<T>) => unknown,
	) {
		return tool({
			description: descriptions[name],
			inputSchema: schema,
			strict: false,
			...options,
			execute: async (args: z.output<T>) => {
				if (submission.lesson || submission.trial) return { submitted: true };
				try {
					return work(args);
				} catch (e) {
					if (e instanceof CanvasError) return { error: e.message };
					throw e;
				}
			},
		});
	}

	function apply(action: Operation) {
		const value = canvas(run.draft, action);
		if (value.document) run.draft = value.document;
		return value.result ?? value;
	}

	const design_product = define(
		"design_product",
		z.object({ page: id.optional(), design }),
		(input) => {
			if (run.phase === "trial") {
				if (!run.brief) throw new CanvasError("A trial needs a product brief.");
				const { document, result } = canvas(run.draft, {
					type: "trial",
					lesson: run.brief.lesson,
					design: input.design,
				});
				if (!document || !result)
					throw new CanvasError("The trial could not be evaluated.");
				submission.trial = {
					passed: result.passed === true,
					reproduced: result.reproduced === true,
					issues: result.issues,
				};
				// Only the trainer gets the report. Interim attempts must never become
				// reference material for the next independent designer.
				if (
					submission.trial.passed ||
					!submission.trial.reproduced ||
					run.attempt >= 3
				)
					run.draft = document;
				return { submitted: true };
			}
			const page =
				input.page ??
				note.pin?.anchor.page ??
				layers(run.draft).find((i) => i.node.id === note.layer)?.page ??
				run.draft.pages[0]?.id;
			return apply({ type: "product", page, design: input.design });
		},
	);
	if (run.phase === "trial") return { design_product };

	return {
		design_product,
		edit_surfaces: define(
			"edit_surfaces",
			z.object({
				root: id,
				edits: z
					.array(
						z.discriminatedUnion("action", [
							z.object({
								action: z.literal("add"),
								after: id.optional(),
								template: id.optional(),
							}),
							z.object({ action: z.literal("duplicate"), id }),
							z.object({
								action: z.literal("move"),
								id,
								index: z.int().nonnegative(),
							}),
							z.object({
								action: z.literal("update"),
								id,
								name: z.string().min(1).max(160).optional(),
								notes: z.string().max(8000).optional(),
								section: z.string().max(64).optional(),
								skipped: z.boolean().optional(),
								transition: z.enum(["cut", "fade", "push"]).optional(),
							}),
							z.object({ action: z.literal("remove"), id }),
							z.object({ action: z.literal("arrange") }),
						]),
					)
					.min(1)
					.max(64),
			}),
			(input) => apply({ type: "surfaces", ...input }),
		),
		preview_artwork: define(
			"preview_artwork",
			z.object({
				views: z
					.array(z.object({ id, crop: bounds.optional() }))
					.min(1)
					.max(6),
			}),
			({ views }) => {
				const items = layers(run.draft);
				if (views.some((view) => !items.some((i) => i.node.id === view.id)))
					throw new CanvasError("Unknown layer ID. Inspect the canvas first.");
				if ((run.views?.length ?? 0) + views.length > 6)
					throw new CanvasError("Request up to six previews per step.");
				run.views = [...(run.views ?? []), ...views];
				return { requested: views };
			},
		),
		inspect_vector: define(
			"inspect_vector",
			z.object({ id, offset: z.int().nonnegative().optional() }),
			(input) => apply({ type: "inspect_vector", ...input }),
		),
		edit_vector: define(
			"edit_vector",
			z.object({
				id,
				convert: z.boolean().optional(),
				edits: z.array(pathEdit).min(1).max(256),
			}),
			(input) => apply({ type: "edit_vector", ...input }),
		),
		inspect_canvas: define(
			"inspect_canvas",
			z.object({
				root: id.optional(),
				offset: z.int().nonnegative().optional(),
			}),
			({ root, offset }) => ({
				...inspect(run.draft, root, offset ?? 0),
				exceptions: run.draft.exceptions?.slice(0, 40),
			}),
		),
		check_design: define(
			"check_design",
			z.object({ root: id.optional() }),
			(input) => apply({ type: "lint", ...input }),
		),
		edit_layers: define("edit_layers", z.object({ edits }), (input) =>
			apply({ type: "edit", ...input }),
		),
		ignore_here: define(
			"ignore_here",
			z.object({
				rule: id,
				layer: id,
				reason: z.string().max(1024).optional(),
			}),
			(input) => apply({ type: "ignore", ...input }),
		),
		restore_check: define(
			"restore_check",
			z.object({ rule: id, layer: id }),
			(input) => apply({ type: "restore", ...input }),
		),
		add_rule: define("add_rule", z.object({ rule }), (input) =>
			apply({ type: "rule", ...input }),
		),
		switch_logo: define("switch_logo", z.object({ id, source: id }), (input) =>
			apply({ type: "switch_logo", ...input }),
		),
		change_avatar: define(
			"change_avatar",
			z.object({ seed: z.int().min(0).max(4294967295) }),
			(input) => apply({ type: "avatar", agent: agent.id, ...input }),
		),
		write_guide: define(
			"write_guide",
			z.object({
				guide: z.string().trim().min(1).max(32000),
				colors: z
					.array(
						z.object({
							name: z.string().trim().min(1).max(64),
							hex: z.string().regex(/^#[0-9a-fA-F]{6}$/),
						}),
					)
					.max(12)
					.optional(),
			}),
			(input) => {
				const result = apply({ type: "guide", ...input });
				submission.guide = true;
				return result;
			},
		),
		train_style: define(
			"train_style",
			lesson,
			({ example, rule, brief, guide }) => {
				const { document, result } = canvas(run.draft, {
					type: "lesson",
					example,
					guide,
					rule,
				});
				if (!document || !result)
					throw new CanvasError("The lesson needs a product example.");
				run.draft = document;
				run.brief = {
					lesson: {
						example,
						rule,
						brief,
						feedback: note.pin?.replies.at(-1)?.text ?? note.text,
					},
					product: String(result.product),
				};
				submission.lesson = true;
				return result;
			},
		),
	};
}
