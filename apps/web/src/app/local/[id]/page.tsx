import { notFound } from "next/navigation";
import { z } from "zod";
import EditorApp from "@/editor/editor-app";

export default async function LocalProject({
	params,
}: {
	params: Promise<{ id: string }>;
}) {
	const { id } = await params;
	if (!z.uuid().safeParse(id).success) notFound();
	return <EditorApp key={id} localId={id} />;
}
