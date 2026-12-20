import type { Media } from "@/editor/io";
import { type CanvasDoc, describe, type Engine } from "@/editor/types";

export type Project = {
	id: string;
	name: string;
	revision: number;
	openedAt: string | null;
	updatedAt: string;
	local?: boolean;
	preview?: string;
};

function database(): Promise<IDBDatabase> {
	return new Promise((resolve, reject) => {
		const req = indexedDB.open("agent-canvas", 1);
		req.onupgradeneeded = () => {
			req.result.createObjectStore("projects", { keyPath: "id" });
			req.result.createObjectStore("documents");
		};
		req.onerror = () => reject(req.error);
		req.onsuccess = () => resolve(req.result);
	});
}

// Keep previews separate so opening the library never decodes an entire collection
// of imported images and PDF documents. All updates to the pair are atomic.
async function transaction<T>(
	write: boolean,
	work: (projects: IDBObjectStore, documents: IDBObjectStore) => Promise<T>,
): Promise<T> {
	const db = await database();
	try {
		const tx = db.transaction(
			["projects", "documents"],
			write ? "readwrite" : "readonly",
		);
		const done = new Promise<void>((resolve, reject) => {
			tx.oncomplete = () => resolve();
			tx.onabort = () =>
				reject(tx.error ?? new Error("Could not update the local project."));
		});
		try {
			const value = await work(
				tx.objectStore("projects"),
				tx.objectStore("documents"),
			);
			await done;
			return value;
		} catch (error) {
			try {
				tx.abort();
			} catch {
				/* already aborted */
			}
			await done.catch(() => {});
			throw error;
		}
	} finally {
		db.close();
	}
}
function result<T>(r: IDBRequest<T>): Promise<T> {
	return new Promise((resolve, reject) => {
		r.onsuccess = () => resolve(r.result);
		r.onerror = () => reject(r.error);
	});
}
const now = () => new Date().toISOString();
async function check(
	store: IDBObjectStore,
	id: string,
	revision?: number,
): Promise<Project> {
	const item: Project | undefined = await result(store.get(id));
	if (!item) throw new Error("This project is no longer in this browser.");
	if (revision !== undefined && item.revision !== revision)
		throw new Error(
			"Another tab changed this project. Download a copy of your edits before reloading.",
		);
	return item;
}
export function localProjects(): Promise<Project[]> {
	return transaction(false, (projects) => result(projects.getAll()));
}
export function readLocal(id: string, opened = false) {
	return transaction(opened, async (projects, documents) => {
		const entry = await check(projects, id);
		const document: CanvasDoc = await result(documents.get(id));
		if (!document) throw new Error("This local project is incomplete.");
		if (opened) {
			entry.openedAt = now();
			await result(projects.put(entry));
		}
		return { entry, document };
	});
}
export function deleteLocal(entry: Project) {
	return transaction(true, async (projects, documents) => {
		await check(projects, entry.id, entry.revision);
		projects.delete(entry.id);
		documents.delete(entry.id);
	});
}

async function thumbnail(engine: Engine, media: Media, doc: CanvasDoc) {
	const root = doc.pages.find((p) =>
		p.children?.some((child) => !child.hidden),
	)?.id;
	if (!root) return;
	const { svg } = engine<{ svg: string }>(doc, {
		type: "preview",
		root,
		edge: 600,
	});
	const src = svg.replace(
		/data:image\/(?:png|webp|jpeg);base64,~[0-9a-f.]+/g,
		(ref) => media.image(ref) ?? ref,
	);
	const image = new Image();
	image.src = URL.createObjectURL(new Blob([src], { type: "image/svg+xml" }));
	try {
		await image.decode();
		const canvas = document.createElement("canvas");
		canvas.width = image.naturalWidth;
		canvas.height = image.naturalHeight;
		const ctx = canvas.getContext("2d");
		if (!ctx) return;
		ctx.drawImage(image, 0, 0);
		return canvas.toDataURL("image/webp", 0.93);
	} finally {
		URL.revokeObjectURL(image.src);
	}
}

export async function saveLocal(
	engine: Engine,
	media: Media,
	doc: CanvasDoc,
	base?: Project,
): Promise<Project> {
	const full = await media.unpack(doc);
	const preview = await thumbnail(engine, media, doc).catch(() => undefined);
	return transaction(true, async (projects, documents) => {
		const last = base
			? await check(projects, base.id, base.revision)
			: undefined;
		const entry: Project = {
			local: true,
			id: last?.id ?? crypto.randomUUID(),
			name: doc.name,
			updatedAt: now(),
			openedAt: last?.openedAt ?? null,
			revision: (last?.revision ?? 0) + 1,
			preview,
		};
		projects.put(entry);
		documents.put(full, entry.id);
		return entry;
	});
}
export function editLocal(item: Project, name: string, duplicate: boolean) {
	return transaction(true, async (projects, documents) => {
		const last = await check(projects, item.id, item.revision);
		const doc: CanvasDoc = await result(documents.get(last.id));
		const entry: Project = {
			...last,
			name,
			updatedAt: now(),
			revision: last.revision + 1,
		};
		if (duplicate)
			Object.assign(entry, {
				id: crypto.randomUUID(),
				revision: 1,
				openedAt: null,
			});
		projects.put(entry);
		documents.put({ ...doc, name }, entry.id);
		return entry;
	});
}
// Serialize writes from a single tab. Edits made while encoding the thumbnail
// are picked up by the next pass with the revision that just committed.
export class LocalSession {
	private saved: CanvasDoc;
	private pending: CanvasDoc;
	private writing?: Promise<void>;
	private timer?: number;
	error = "";
	constructor(
		private entry: Project,
		initial: CanvasDoc,
		private engine: Engine,
		private media: Media,
		private notify: () => void,
	) {
		this.saved = this.pending = initial;
	}
	get dirty() {
		return this.saved !== this.pending || !!this.writing;
	}
	get status() {
		return this.error
			? "Save failed"
			: this.dirty
				? "Saving…"
				: "On this device";
	}
	private leaving = (ev: BeforeUnloadEvent) => {
		if (this.dirty) ev.preventDefault();
	};
	private hide = () => {
		if (document.hidden) void this.flush().catch(() => {});
	};
	start() {
		window.addEventListener("beforeunload", this.leaving);
		document.addEventListener("visibilitychange", this.hide);
	}
	stop() {
		window.removeEventListener("beforeunload", this.leaving);
		document.removeEventListener("visibilitychange", this.hide);
		if (this.dirty) void this.flush().catch(() => {});
	}
	changed(doc: CanvasDoc) {
		this.pending = doc;
		this.error = "";
		this.notify();
		window.clearTimeout(this.timer);
		this.timer = window.setTimeout(() => this.flush().catch(() => {}), 360);
	}
	private async write() {
		try {
			while (this.pending !== this.saved) {
				const snapshot = this.pending;
				this.entry = await saveLocal(
					this.engine,
					this.media,
					snapshot,
					this.entry,
				);
				this.saved = snapshot;
			}
			this.error = "";
		} catch (error) {
			this.error = describe(error);
			throw error;
		}
	}
	flush(): Promise<void> {
		window.clearTimeout(this.timer);
		if (this.writing) return this.writing;
		if (!this.dirty) return Promise.resolve();
		this.writing = this.write().finally(() => {
			this.writing = undefined;
			this.notify();
		});
		return this.writing;
	}
}
