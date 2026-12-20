import { owner, route, uuid } from "@/server/http";
import { previewFor } from "@/server/preview";
import { getProject, projectInfo } from "@/server/projects";

export function GET(
	request: Request,
	{ params }: { params: Promise<{ id: string }> },
) {
	return route(async () => {
		const user = await owner(request);
		const id = uuid.parse((await params).id);
		const requested = new URL(request.url).searchParams.get("v");
		const headers = (revision: number) => ({
			"Cache-Control":
				requested === String(revision)
					? "private, max-age=86400, immutable"
					: "private, no-cache, must-revalidate",
			Vary: "Authorization, Cookie",
			ETag: `"preview-${id}-${revision}"`,
		});
		const match = request.headers.get("If-None-Match");
		if (match) {
			const meta = await projectInfo(user, id);
			if (match === headers(meta.revision).ETag)
				return new Response(null, {
					status: 304,
					headers: headers(meta.revision),
				});
		}
		const { document, revision } = await getProject(user, id);
		const page = document.pages.find((p) => p.children?.some((n) => !n.hidden));
		if (!page)
			return new Response(null, { status: 204, headers: headers(revision) });
		const image = await previewFor(user)(document, { id: page.id }, 640);
		return new Response(Buffer.from(image.data, "base64"), {
			headers: {
				...headers(revision),
				"Content-Type": image.mediaType,
				"X-Content-Type-Options": "nosniff",
			},
		});
	});
}
