import type { UIMessageChunk } from "ai";
import type { Note, ToolActivity } from "./canvas";
import type { Emit, Run } from "./runner";

export const legacyPause =
	"I kept the edits so far. I reached the run limit before finishing.";
export function canContinue(note: Note) {
	const last = note.pin?.replies.at(-1);
	return (
		!!note.pause ||
		note.answer === legacyPause ||
		!!(last?.from_agent && last.text === legacyPause)
	);
}
export function pauseCaption(note: Note) {
	if (!note.pause) return;
	return {
		budget: "Paused near the $1 estimate. Your changes are saved.",
		steps: "Paused after a long sequence of tools. Your changes are saved.",
		tokens: "Paused at the context limit. Your changes are saved.",
		length:
			"The model ran out of room for its response. Your changes are saved.",
	}[note.pause.reason];
}

const titles: Record<string, [string, string]> = {
	inspect_canvas: ["Inspecting layers", "Inspected layers"],
	inspect_vector: ["Reading vector points", "Read vector points"],
	preview_artwork: ["Requesting artwork", "Requested artwork"],
	edit_surfaces: ["Editing surfaces", "Edited surfaces"],
	edit_layers: ["Editing layers", "Edited layers"],
	edit_vector: ["Editing vector points", "Edited vector points"],
	write_guide: ["Updating the design guide", "Updated the design guide"],
	design_product: ["Creating a product", "Created a product"],
	check_design: ["Checking brand rules", "Checked brand rules"],
	change_avatar: ["Changing appearance", "Changed appearance"],
	train_style: ["Updating the guide and rule", "Updated the guide and rule"],
	add_rule: ["Adding a brand rule", "Added a brand rule"],
	ignore_here: ["Adding an exception", "Added an exception"],
	restore_check: ["Restoring a check", "Restored a check"],
	switch_logo: ["Switching logo variants", "Switched logo variants"],
};

function count(value: unknown, unit: string) {
	if (!Array.isArray(value)) return "";
	return `${value.length} ${unit}${value.length === 1 ? "" : "s"}`;
}
const fields = (v: unknown) =>
	v && typeof v === "object" ? (v as Record<string, unknown>) : {};
// Allowlist public, non-document details. The raw argument and output objects
// may include full text, the design guide, hidden provider data, or attachments.
function summary(name: string, input: unknown, output: unknown) {
	const args = fields(input);
	const value = fields(output);
	switch (name) {
		case "edit_surfaces":
		case "edit_layers":
		case "edit_vector":
			return count(args.edits, "edit");
		case "inspect_canvas":
			return count(value.items, "layer");
		case "inspect_vector":
			return count(value.points, "point");
		case "preview_artwork":
			return count(args.views, "preview");
		case "design_product":
			return (
				count(fields(args.design).surfaces, "surface") ||
				count(fields(args.design).layers, "layer")
			);
		case "write_guide":
			return count(args.colors, "color");
		case "check_design":
			return count(value.reports, "check");
		default:
			return "";
	}
}

export function activity(run: Run, emit?: Emit) {
	run.trace ??= [];
	const rows = run.trace;
	const ids = new Map<string, { index: number; input?: unknown }>();
	async function update(
		id: string,
		status: ToolActivity["status"],
		output?: unknown,
	) {
		const ref = ids.get(id);
		if (!ref) return;
		const { index, input } = ref;
		const tool = rows[index]?.tool ?? "tool";
		const [verb, done] = titles[tool] ?? ["Using a tool", "Used a tool"];
		const title =
			status === "running"
				? verb
				: status === "failed"
					? `Failed · ${tool.replaceAll("_", " ")}`
					: done;
		const detail = summary(tool, input, output);
		const item: ToolActivity = { tool, title, status, detail };
		rows[index] = item;
		await emit?.({
			type: "data-activity",
			data: { tool, phase: run.phase, attempt: run.attempt, index, item },
		});
	}
	async function start(id: string, raw: string) {
		if (ids.has(id) || rows.length >= 128) return;
		const name = raw.split(".").at(-1) ?? "";
		const tool = Object.hasOwn(titles, name) ? name : "tool";
		ids.set(id, { index: rows.length });
		rows.push({ tool, status: "running", title: "", detail: "" });
		await update(id, "running");
	}
	return {
		async consume(chunk: UIMessageChunk) {
			switch (chunk.type) {
				case "tool-input-start":
					await start(chunk.toolCallId, chunk.toolName);
					break;
				case "tool-input-available": {
					await start(chunk.toolCallId, chunk.toolName);
					const ref = ids.get(chunk.toolCallId);
					if (ref) ref.input = chunk.input;
					break;
				}
				case "tool-output-available":
					if (!chunk.preliminary)
						await update(
							chunk.toolCallId,
							fields(chunk.output).error ? "failed" : "complete",
							chunk.output,
						);
					break;
				case "tool-input-error":
					await start(chunk.toolCallId, chunk.toolName);
					await update(chunk.toolCallId, "failed");
					break;
				case "tool-output-error":
				case "tool-output-denied":
					await update(chunk.toolCallId, "failed");
					break;
			}
		},
		async settle() {
			for (const [id, { index }] of ids)
				if (rows[index]?.status === "running") await update(id, "failed");
		},
	};
}
