import type { ModelMessage, UserContent } from "ai";
import { type Canvas, layers } from "./canvas";
import { getNote } from "./context";
import type { Run } from "./runner";

export type Preview = {
	id: number;
	crop?: { x: number; y: number; w: number; h: number };
};
export type Renderer = (
	doc: Canvas,
	view: Preview,
	edge: number,
) => Promise<{
	data: string;
	mediaType: "image/png" | "image/jpeg" | "application/pdf";
}>;

export function importingBrand(run: Run) {
	if (run.phase !== "designer" || run.note !== 0) return false;
	const { note } = getNote(run.draft, run.agentId, run.note);
	return (
		!note.pin &&
		note.context === "Brand assets · Guide setup" &&
		run.draft.pages.some((page) => page.id === note.layer)
	);
}

function selection(run: Run): Preview[] {
	if (run.phase === "trial") return [];
	if (run.views?.length) return run.views;
	if (run.phaseStep !== 0) return [];
	const { note } = getNote(run.draft, run.agentId, run.note);
	const id = note.pin?.anchor.layer ?? note.layer;
	const target = layers(run.draft).find((item) => item.node.id === id)?.node;
	if (!target) return [];
	if (importingBrand(run)) {
		return (
			target.children?.slice(0, 8).map((n) => {
				const original =
					n.collection === "pdf"
						? n.children
								?.flatMap((f) => f.children ?? [])
								.find((child) => child.kind.pdf)
						: undefined;
				return { id: original?.id ?? n.id };
			}) ?? []
		);
	}
	// A page can contain unrelated work. Let the agent explicitly request it.
	return target.kind.type === "page" ? [] : [{ id: target.id }];
}

// Resolve only this step's references. Images are native AI SDK user parts,
// never exposed in the public event stream or copied into checkpoint history.
export async function modelInput(
	run: Run,
	render?: Renderer,
): Promise<ModelMessage[]> {
	const views = selection(run);
	if (!views.length || !render) return run.history;
	const content: Exclude<UserContent, string> = [];
	const names = new Map(
		layers(run.draft).map(({ node }) => [node.id, node.name]),
	);
	let pdfSize = 0;
	for (const view of views) {
		const title = `Layer ${view.id} · ${JSON.stringify(names.get(view.id)?.slice(0, 160))}`;
		try {
			const image = await render(
				run.draft,
				view,
				views.length === 1 ? 1024 : views.length <= 3 ? 768 : 576,
			);
			if (image.mediaType === "application/pdf") {
				pdfSize += image.data.length;
				if (pdfSize > 27_962_028 || !image.data.startsWith("JVBERi0"))
					throw new Error("Invalid PDF");
				content.push({ type: "text", text: `${title} · full PDF attachment` });
				content.push({
					type: "file",
					mediaType: "application/pdf",
					filename: `reference-${view.id}.pdf`,
					data: image.data,
				});
				continue;
			}
			if (!image.data || image.data.length > 6_000_000)
				throw new Error("Invalid preview.");
			content.push({
				type: "text",
				text: title + (view.crop ? ` · crop ${JSON.stringify(view.crop)}` : ""),
			});
			content.push({
				type: "image",
				image: image.data,
				mediaType: image.mediaType,
			});
		} catch {
			if (importingBrand(run))
				throw new Error("A brand reference could not be rendered.");
			content.push({
				type: "text",
				text: `${title} · Preview unavailable. Inspect the layer data instead.`,
			});
		}
	}
	const first = run.history[0];
	if (
		run.history.length === 1 &&
		first?.role === "user" &&
		typeof first.content === "string"
	) {
		return [
			{
				role: "user",
				content: [{ type: "text", text: first.content }, ...content],
			},
		];
	}
	return [...run.history, { role: "user", content }];
}
