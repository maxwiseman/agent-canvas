import { chunks } from "@agent-canvas/db/schema/projects";
import { layers } from "@agent-canvas/runner/canvas";
import type { Renderer } from "@agent-canvas/runner/vision";
import { and, eq } from "drizzle-orm";
import { db } from "@/services";
import { canvas } from "./canvas";
import { renderArtwork, resolvePdf } from "./render";

export function previewFor(user: string): Renderer {
	async function load(hash: string) {
		const [chunk] = await db
			.select({ data: chunks.content })
			.from(chunks)
			.where(and(eq(chunks.ownerId, user), eq(chunks.hash, hash)));
		if (!chunk) throw new Error("Missing project asset.");
		return chunk.data;
	}
	return async (doc, view, edge) => {
		const file =
			!view.crop &&
			layers(doc).find(({ node }) => node.id === view.id)?.node.kind.pdf;
		if (file)
			return {
				mediaType: "application/pdf",
				data: await resolvePdf(file, load),
			};
		const pixels = await renderArtwork(canvas, doc, view, edge, load);
		return { mediaType: "image/jpeg", data: pixels.toString("base64") };
	};
}
