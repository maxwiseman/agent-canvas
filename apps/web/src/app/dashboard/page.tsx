import { headers } from "next/headers";
import { redirect } from "next/navigation";
import { listProjects } from "@/server/projects";
import { auth } from "@/services";
import Dashboard from "./dashboard";

export default async function DashboardPage() {
	const session = await auth.api.getSession({ headers: await headers() });
	if (!session?.user) redirect("/login");
	const projects = await listProjects(session.user.id);
	return (
		<Dashboard
			email={session.user.email}
			initial={projects.map((p) => ({
				...p,
				updatedAt: p.updatedAt.toISOString(),
				openedAt: p.openedAt?.toISOString() ?? null,
			}))}
		/>
	);
}
