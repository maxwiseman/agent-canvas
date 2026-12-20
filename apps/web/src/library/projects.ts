import { loadEngine } from "@/editor/engine";
import { api, create, Media, openProject, saveBlob } from "@/editor/io";
import type { CanvasDoc } from "@/editor/types";
import { brand, imported, type Reference } from "./import";
import {
	deleteLocal,
	editLocal,
	type Project,
	readLocal,
	saveLocal,
} from "./local";

export type Kind = "choose" | "blank" | "brand" | "file" | "sample";
export type Action = "rename" | "duplicate" | "delete" | "upload";
export type Modal =
	{ kind: Kind; files?: File[] } | { kind: Action; project: Project };
export type Setup = {
	kind: Exclude<Kind, "choose">;
	name: string;
	local: boolean;
	assets: Reference[];
	brief: string;
	file?: File;
};
export const path = (p: Project) => `/${p.local ? "local" : "editor"}/${p.id}`;
export function title(value: string) {
	const name = value.trim();
	if (
		!name ||
		name.length > 128 ||
		new TextEncoder().encode(name).length > 256 ||
		/\p{Cc}/u.test(name)
	)
		throw new Error("Give the project a name of up to 128 characters.");
	return name;
}

async function upload(doc: CanvasDoc, generate: boolean) {
	const media = new Media(true);
	const copy = await media.compact(doc);
	const project = await create(copy);
	let section = "";
	if (generate && copy.agents?.[0]) {
		try {
			await api(`/api/projects/${project.id}/runs`, "POST", {
				agentId: copy.agents[0].id,
				baseRevision: project.revision,
				note: 0,
			});
			section = "#guide";
		} catch {
			section = "#guide-paused";
		}
	}
	window.location.assign(`/editor/${project.id}${section}`);
}
export async function startProject(setup: Setup) {
	const { kind, name, assets, local, brief, file } = setup;
	const engine = await loadEngine();
	const media = new Media(false);
	let doc: CanvasDoc;
	if (kind === "file" && file) doc = await imported(engine, media, file);
	else if (kind === "brand")
		doc = await brand(engine, media, title(name), assets, brief);
	else {
		doc = engine(null, { type: "new", sample: kind === "sample" }).document;
		doc.name = title(name);
	}
	if (local) {
		const p = await saveLocal(engine, media, doc);
		window.location.assign(path(p));
	} else {
		await upload(await media.unpack(doc), kind === "brand");
	}
}
async function fromBrowser(p: Project) {
	const data = await readLocal(p.id);
	if (data.entry.revision !== p.revision)
		throw new Error(
			"This project has changed. Refresh the library to see the latest version.",
		);
	return data.document;
}
export async function download(p: Project) {
	if (p.local) {
		const file = await fromBrowser(p);
		saveBlob(
			`${file.name}.canvas`,
			new Blob([JSON.stringify(file)], { type: "application/json" }),
		);
	} else {
		const remote = await openProject(p.id);
		await new Media(true).download(remote.document);
	}
}
export async function manage(project: Project, kind: Action, value: string) {
	const url = `/api/projects/${project.id}`;
	const baseRevision = project.revision;
	if (kind === "delete") {
		if (project.local) await deleteLocal(project);
		else await api(url, "DELETE", { baseRevision });
		return;
	}
	const name = title(value);
	if (kind === "upload") {
		const doc = await fromBrowser(project);
		// Moving existing work must not start a paid run. A pending guide can
		// be requested explicitly from its original note after the copy opens.
		return upload({ ...doc, name }, false);
	}
	if (project.local) await editLocal(project, name, kind === "duplicate");
	else
		await api(url, "POST", {
			action: kind,
			name,
			baseRevision,
			mutationId: crypto.randomUUID(),
			target: kind === "duplicate" ? crypto.randomUUID() : undefined,
		});
}
