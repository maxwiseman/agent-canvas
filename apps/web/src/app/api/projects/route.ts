import { json, owner, route } from "@/server/http";
import { listProjects } from "@/server/projects";

export function GET(request: Request) {
	return route(async () =>
		json({ projects: await listProjects(await owner(request)) }),
	);
}
