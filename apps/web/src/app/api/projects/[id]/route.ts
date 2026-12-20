import { z } from "zod";
import { MAX_MANIFEST } from "@/server/canvas";
import { body, json, owner, route, uuid } from "@/server/http";
import {
	after,
	deleteProject,
	editProject,
	getProject,
	markOpened,
	projectInfo,
	saveProject,
	versionAt,
} from "@/server/projects";

type Context = { params: Promise<{ id: string }> };
const save = z.strictObject({
	baseRevision: z.int().min(0).max(2_147_483_646),
	mutationId: uuid,
	document: z.record(z.string(), z.unknown()),
});

export function GET(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const query = new URL(request.url).searchParams;
		const revision = z.coerce.number().int().min(0).max(2_147_483_646);
		if (query.has("head")) return json(await projectInfo(user, id));
		if (query.has("revision"))
			return json(
				await versionAt(user, id, revision.parse(query.get("revision"))),
			);
		if (query.has("after"))
			return json(await after(user, id, revision.parse(query.get("after"))));
		return json(await getProject(user, id));
	});
}

export function PATCH(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const { localAgent, ...edit } = z
			.strictObject({
				baseRevision: z.int().positive(),
				mutationId: uuid,
				localAgent: z.int().positive().optional(),
				changes: z.array(z.unknown()).max(10_000),
			})
			.parse(await body(request, MAX_MANIFEST + 1024));
		return json(
			await saveProject(
				user,
				{ ...edit, id },
				localAgent ? `local:${localAgent}` : "user",
			),
		);
	});
}

export function PUT(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const mutation = save.parse(await body(request, MAX_MANIFEST + 1024));
		return json(await saveProject(user, { ...mutation, id }));
	});
}
const change = {
	name: z.string().trim().min(1).max(128),
	baseRevision: z.int().positive(),
	mutationId: uuid,
};
const library = z.discriminatedUnion("action", [
	z.strictObject({ action: z.literal("open") }),
	z.strictObject({ action: z.literal("rename"), ...change }),
	z.strictObject({ action: z.literal("duplicate"), ...change, target: uuid }),
]);
export function POST(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const edit = library.parse(await body(request, 2048));
		return json(
			edit.action === "open"
				? await markOpened(user, id)
				: await editProject(user, id, edit),
		);
	});
}
export function DELETE(request: Request, { params }: Context) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const { baseRevision } = z
			.strictObject({ baseRevision: z.int().positive() })
			.parse(await body(request, 512));
		return json(await deleteProject(user, id, baseRevision));
	});
}
