import { upgradeWebSocket } from "@vercel/functions";
import { ENV } from "@/env.server";
import { HttpError, owner, route, uuid } from "@/server/http";
import { projectInfo } from "@/server/projects";
import { projectRoom } from "@/server/room";

export const maxDuration = 300;

export function GET(
	request: Request,
	{ params }: { params: Promise<{ id: string }> },
) {
	return route(async () => {
		const origin = request.headers.get("origin");
		if (
			origin
				? origin !== new URL(ENV.BETTER_AUTH_URL).origin
				: !request.headers.has("authorization")
		)
			throw new HttpError(403, "Unexpected room origin.");
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		await projectInfo(user, id);
		if (request.headers.get("upgrade")?.toLowerCase() !== "websocket")
			throw new HttpError(426, "A WebSocket upgrade is required.");
		return upgradeWebSocket(
			(ws) => projectRoom(ws, id, user, () => owner(request)),
			{ maxPayload: 384 * 1024 },
		);
	});
}
