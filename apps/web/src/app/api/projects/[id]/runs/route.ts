import { z } from "zod";
import { body, json, owner, route, uuid } from "@/server/http";
import { recentRuns, runAgent, runStatus } from "@/server/runs";
export const maxDuration = 300;
const schema = z.strictObject({
	baseRevision: z.int().positive(),
	agentId: z.int().positive(),
	note: z.int().nonnegative(),
});
type Context = { params: Promise<{ id: string }> };

export function POST(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		return json(
			await runAgent(user, id, schema.parse(await body(request))),
			202,
		);
	});
}

export function GET(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const run = new URL(request.url).searchParams.get("id");
		if (run) return json(await runStatus(user, id, uuid.parse(run)));
		return json({ runs: await recentRuns(user, id) });
	});
}
