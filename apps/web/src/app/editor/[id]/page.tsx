import { headers } from "next/headers";
import { notFound, redirect } from "next/navigation";
import { z } from "zod";
import EditorApp from "@/editor/editor-app";
import { auth } from "@/services";

export default async function ProjectPage({
	params,
}: {
	params: Promise<{ id: string }>;
}) {
	const { id } = await params;
	if (!z.uuid().safeParse(id).success) notFound();
	const session = await auth.api.getSession({ headers: await headers() });
	if (!session?.user) redirect("/login");
	return <EditorApp key={id} id={id} />;
}
