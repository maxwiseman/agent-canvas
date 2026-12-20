import { z } from "zod";
import { ENV } from "@/env.server";
import { auth } from "@/services";

import { HttpError } from "./errors";

export { HttpError };
export const uuid = z.uuid();
export function json(value: unknown, status = 200) {
	return Response.json(value, {
		status,
		headers: { "Cache-Control": "private, no-store" },
	});
}
export async function route(work: () => Promise<Response>) {
	try {
		return await work();
	} catch (error) {
		if (error instanceof HttpError)
			return json({ error: error.message, ...error.details }, error.status);
		if (error instanceof z.ZodError)
			return json(
				{ error: "Invalid request.", field: error.issues[0]?.path.join(".") },
				400,
			);
		// Neither database exceptions nor session errors are safe response bodies.
		console.error(
			"Canvas request failed",
			error instanceof Error ? error.name : "unknown",
		);
		return json(
			{ error: "The cloud service could not complete this request." },
			503,
		);
	}
}

export async function owner(request: Request) {
	if (request.method !== "GET" && request.method !== "HEAD") {
		const origin = request.headers.get("origin");
		if (
			origin
				? origin !== new URL(ENV.BETTER_AUTH_URL).origin
				: !request.headers.get("authorization")?.startsWith("Bearer ")
		) {
			throw new HttpError(403, "Unexpected request origin.");
		}
	}
	const session = await auth.api.getSession({ headers: request.headers });
	if (!session?.user) throw new HttpError(401, "Please sign in again.");
	return session.user.id;
}
export async function textBody(request: Request, limit: number) {
	if (Number(request.headers.get("content-length")) > limit)
		throw new HttpError(413, "Request too large.");
	const reader = request.body?.getReader();
	if (!reader) throw new HttpError(400, "Request body required.");
	const chunks: Uint8Array[] = [];
	let size = 0;
	for (;;) {
		const { value, done } = await reader.read();
		if (done) break;
		size += value.byteLength;
		if (size > limit) {
			await reader.cancel();
			throw new HttpError(413, "Request too large.");
		}
		chunks.push(value);
	}
	return Buffer.concat(chunks).toString("utf8");
}
export async function body(request: Request, limit = 32_768): Promise<unknown> {
	if (
		request.headers.get("content-type")?.split(";")[0]?.trim() !==
		"application/json"
	)
		throw new HttpError(415, "Expected JSON.");
	const text = await textBody(request, limit);
	try {
		return JSON.parse(text);
	} catch {
		throw new HttpError(400, "Cannot read request JSON.");
	}
}
