import { type Canvas, CanvasError, layers } from "./canvas";
import type { Run } from "./runner";
export function inspect(
	document: Canvas,
	root: number | undefined,
	offset: number,
) {
	const items = layers(document);
	const scope = new Set<number>();
	const found = items.filter(({ node, parent }) => {
		if (!root || node.id === root || (parent && scope.has(parent))) {
			scope.add(node.id);
			return true;
		}
		return false;
	});
	return {
		total: found.length,
		items: found
			.slice(offset, offset + 50)
			.map(({ node: n, parent, page }) => ({
				id: n.id,
				name: n.name.slice(0, 120),
				type: n.kind.type,
				attachment: n.kind.pdf ? "PDF" : undefined,
				page,
				stroke: n.stroke,
				gradient: n.gradient,
				radius: n.radius,
				opacity: n.opacity,
				product: n.product,
				collection: n.collection,
				surface: n.surface
					? {
							...n.surface,
							notes: n.surface.notes.slice(0, n.id === root ? 8000 : 500),
						}
					: undefined,
				surfaces: n.collection
					? n.children
							?.filter((c) => c.product === n.collection)
							.map((c) => c.id)
					: undefined,
				parent,
				bounds: n.bounds,
				source: n.kind.source,
				fill: n.fill,
				rotation: n.rotation || undefined,
				locked: n.locked || undefined,
				hidden: n.hidden || undefined,
				text:
					n.kind.type === "text"
						? { ...n.kind, text: n.kind.text?.slice(0, 240) }
						: undefined,
			})),
	};
}
export function getNote(doc: Canvas, agentId: string, noteIndex: number) {
	const agent = doc.agents?.find((a) => String(a.id) === agentId);
	const note = agent?.notes?.[noteIndex];
	if (!agent || !note) throw new CanvasError("Agent message not found.");
	return { agent, note };
}

export function guide(doc: Canvas) {
	const palette = doc.swatches
		.map((s) => `${s.name} #${s.rgb.toString(16).padStart(6, "0")}`)
		.join(", ");
	const rules =
		doc.rules?.filter((r) => (r as { enabled: boolean }).enabled) ?? [];
	const all = layers(doc);
	const logos =
		doc.logos?.map((l) => ({
			...l,
			variants: l.variants.map((v) => {
				const b = all.find((i) => i.node.id === v.source)?.node.bounds;
				return { ...v, width: b?.w, height: b?.h };
			}),
		})) ?? [];
	return [
		"# Project design guide",
		doc.design_md || "No written guide yet. Use the brand colors.",
		"## Swatches",
		palette,
		"## Logo families and sources",
		JSON.stringify(logos),
		"## Enabled checks",
		JSON.stringify(rules),
	]
		.join("\n\n")
		.slice(0, 48_000);
}

export function prompt(run: Run) {
	const state = run.brief;
	if (run.phase === "trial" && state) {
		return (
			"Role: fresh trial designer. Make exactly one " +
			state.product +
			" with design_product. A trial tests one representative frame, so use top-level layers and omit surfaces. Independent brief: " +
			state.lesson.brief
		);
	}
	const doc = run.draft;
	const { agent, note } = getNote(doc, run.agentId, run.note);
	const selected = layers(doc).find(
		({ node }) => node.id === (note.pin?.anchor.layer ?? note.layer),
	);
	return [
		"Role: " +
			run.phase +
			". You are " +
			agent.name +
			". Use the project guide.",
		"For multi-surface products inspect_canvas lists ordered frame IDs on the collection. Work inside each frame in its own coordinates. Review a collection preview and individual surfaces before finishing. For imported PDFs preview the image layer marked PDF to read the complete original or the enclosing page frame for one page. Add editable layers above the page image.",
		"Pages: " +
			JSON.stringify(
				doc.pages
					.slice(0, 12)
					.map((p) => ({ id: p.id, name: p.name.slice(0, 120) })),
			),
		run.continued
			? "The user chose Continue on a partially completed request. Inspect the current project and preserve the edits already made. Do not recreate completed artwork."
			: "",
		"Recent conversation: " +
			JSON.stringify(
				agent.notes?.slice(Math.max(0, run.note - 5), run.note).map((n) => ({
					message: n.text.slice(0, 600),
					reply: n.answer?.slice(0, 600),
				})),
			),
		"Target: " +
			JSON.stringify({
				layer: note.layer,
				page: selected?.page,
				exampleProduct: selected?.product?.id,
				anchor: note.pin?.anchor,
				context: note.context.slice(0, 300),
			}),
		`Request: ${note.text.slice(0, 10000)}`,
		note.pin
			? "Latest thread: " +
				JSON.stringify(
					note.pin.replies
						.slice(-8)
						.map((r) => ({ ...r, text: r.text.slice(0, 1000) })),
				)
			: "",
		state
			? "The last trial did not pass. Refine the guidance for this feedback. You can adjust the check if the original interpretation was off. " +
				JSON.stringify(state).slice(0, 5000)
			: "",
	].join("\n");
}
