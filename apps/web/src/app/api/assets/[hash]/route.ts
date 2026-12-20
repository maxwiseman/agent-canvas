import { createHash } from "node:crypto";
import { chunks } from "@agent-canvas/db/schema/projects";
import { and, eq } from "drizzle-orm";
import { z } from "zod";
import { MAX_CHUNK } from "@/server/canvas";
import { HttpError, json, owner, route, textBody } from "@/server/http";
import { db } from "@/services";

type Context = { params: Promise<{ hash: string }> };
const digest = z.string().regex(/^[0-9a-f]{64}$/);
export function GET(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const hash = digest.parse((await params).hash);
		const [asset] = await db
			.select({ content: chunks.content })
			.from(chunks)
			.where(and(eq(chunks.ownerId, user), eq(chunks.hash, hash)));
		if (!asset) throw new HttpError(404, "Image part not found.");
		return new Response(asset.content, {
			headers: {
				"Content-Type": "text/plain",
				// Only the signed-in browser may reuse this immutable content.
				"Cache-Control": "private, max-age=604800, immutable",
				Vary: "Authorization, Cookie",
				"X-Content-Type-Options": "nosniff",
			},
		});
	});
}

export function PUT(request: Request, { params }: Context) {
	return route(async () => {
		const ownerId = await owner(request);
		const hash = digest.parse((await params).hash);
		const content = await textBody(request, MAX_CHUNK);
		if (
			!/^[a-zA-Z0-9+/]+={0,2}$/.test(content) ||
			content.length % 4 ||
			createHash("sha256").update(content).digest("hex") !== hash
		)
			throw new HttpError(422, "Invalid image part.");
		await db
			.insert(chunks)
			.values({ ownerId, hash, content })
			.onConflictDoNothing();
		return json({ hash });
	});
}
