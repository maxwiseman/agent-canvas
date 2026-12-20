import { chunks } from "@agent-canvas/db/schema/projects";
import type { Renderer } from "@agent-canvas/runner/vision";
import { and, eq } from "drizzle-orm";
import { db } from "@/services";
import { canvas } from "./canvas";
import { renderArtwork } from "./render";

export function previewFor(user: string): Renderer {
	return async (doc, view, edge) => {
		const pixels = await renderArtwork(
			canvas,
			doc,
			view,
			edge,
			async (hash) => {
				const [chunk] = await db
					.select({ data: chunks.content })
					.from(chunks)
					.where(and(eq(chunks.ownerId, user), eq(chunks.hash, hash)));
				if (!chunk) throw new Error("Missing project image.");
				return chunk.data;
			},
		);
		return { mediaType: "image/jpeg", data: pixels.toString("base64") };
	};
}
