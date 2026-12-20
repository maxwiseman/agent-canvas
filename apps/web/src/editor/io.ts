import type { CanvasDoc, Engine, Head, Layer, Remote } from "./types";

export class Problem extends Error {
	constructor(
		message: string,
		readonly status: number,
	) {
		super(message);
	}
}
async function request(url: string, options?: RequestInit) {
	const res = await fetch(url, {
		cache: "no-store",
		redirect: "error",
		signal: AbortSignal.timeout(35_000),
		...options,
	});
	if (!res.ok) {
		const detail = await res.json().catch(() => null);
		throw new Problem(
			detail?.error ?? "Unable to reach your project.",
			res.status,
		);
	}
	return res;
}
export async function api<T>(
	url: string,
	method = "GET",
	payload?: unknown,
): Promise<T> {
	return (
		await request(url, {
			method,
			...(payload
				? {
						headers: { "Content-Type": "application/json" },
						body: JSON.stringify(payload),
					}
				: {}),
		})
	).json();
}
export function saveBlob(name: string, blob: Blob) {
	const link = document.createElement("a");
	link.download = name.replace(/[\p{Cc}\\/:*?"<>|]/gu, "-");
	link.href = URL.createObjectURL(blob);
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 8000);
}
function images(doc: CanvasDoc) {
	const result: Extract<Layer["kind"], { type: "image" }>[] = [];
	function visit(layer: Layer) {
		if (layer.kind.type === "image") result.push(layer.kind);
		for (const n of layer.children ?? []) visit(n);
	}
	for (const page of doc.pages) visit(page);
	return result;
}

const chunkSize = 2 * 1024 * 1024;
const max = 128 * 1024 * 1024;
const digest = async (content: string) =>
	Array.from(
		new Uint8Array(
			await crypto.subtle.digest("SHA-256", new TextEncoder().encode(content)),
		),
		(b) => b.toString(16).padStart(2, "0"),
	).join("");

export class Media {
	private chunks = new Map<string, Promise<string>>();
	private data = new Map<string, string>();
	private jobs = new Map<string, Promise<string>>();
	private downloads = 0;
	private readonly queue: (() => void)[] = [];
	constructor(readonly cloud: boolean) {}

	// Only validated immutable media can use the browser cache. Project
	// manifests and permission checks keep the no-store request default.
	private async fetchChunk(hash: string) {
		if (this.downloads >= 4)
			await new Promise<void>((resolve) => this.queue.push(resolve));
		else this.downloads++;
		try {
			for (const cache of ["default", "reload"] as const) {
				const res = await request(`/api/assets/${hash}`, { cache });
				const content = await res.text();
				if (content.length <= chunkSize && (await digest(content)) === hash)
					return content;
			}
			throw new Error("Image integrity check failed.");
		} finally {
			const next = this.queue.shift();
			if (next) next();
			else this.downloads--;
		}
	}
	image(uri: string) {
		return uri.includes(",~") ? this.data.get(uri) : uri;
	}
	private async chunk(hash: string) {
		if (!/^[a-f0-9]{64}$/.test(hash))
			throw new Error("Invalid image reference.");
		let work = this.chunks.get(hash);
		if (!work) {
			if (!this.cloud)
				throw new Error("Use a downloaded copy containing all the images.");
			work = this.fetchChunk(hash).catch((error) => {
				this.chunks.delete(hash);
				throw error;
			});
			this.chunks.set(hash, work);
		}
		return work;
	}
	private async restore(uri: string) {
		const existing = this.image(uri);
		if (existing) return existing;
		let job = this.jobs.get(uri);
		if (!job) {
			job = (async () => {
				const [header, refs] = uri.split(",~");
				const parts = refs.split(".");
				if (parts.length > 128) throw new Error("Too many image parts.");
				const data = await Promise.all(parts.map((part) => this.chunk(part)));
				const output = `${header},${data.join("")}`;
				this.data.set(uri, output);
				return output;
			})().finally(() => this.jobs.delete(uri));
			this.jobs.set(uri, job);
		}
		return job;
	}
	async preload(doc: CanvasDoc) {
		let count = 0;
		const refs = images(doc);
		for (let i = 0; i < refs.length; i += 4) {
			const batch = await Promise.all(
				refs.slice(i, i + 4).map((image) => this.restore(image.data_uri)),
			);
			for (const uri of batch) count += uri.length;
			if (count > max) throw new Error("Project images exceed the size limit.");
		}
	}
	async pack(uri: string) {
		const [header, bytes] = uri.split(",");
		if (
			!/^data:(?:image\/(?:png|webp|jpeg)|application\/pdf);base64$/.test(
				header,
			) ||
			!bytes ||
			!/^[A-Za-z0-9+/]+=*$/.test(bytes)
		)
			throw new Error("Choose a PNG, JPEG, WebP or PDF file.");
		const refs: string[] = [];
		for (let start = 0; start < bytes.length; start += chunkSize) {
			const part = bytes.slice(start, start + chunkSize);
			const hash = await digest(part);
			if (!this.chunks.has(hash)) {
				if (this.cloud)
					await request(`/api/assets/${hash}`, { method: "PUT", body: part });
				this.chunks.set(hash, Promise.resolve(part));
			}
			refs.push(hash);
		}
		const compact = `${header},~${refs.join(".")}`;
		this.data.set(compact, uri);
		return compact;
	}
	async compact(doc: CanvasDoc) {
		const next = structuredClone(doc);
		for (const item of images(next)) {
			if (item.data_uri.includes(",~"))
				throw new Error(
					"Choose a downloaded .canvas file with embedded images.",
				);
			item.data_uri = await this.pack(item.data_uri);
			if (item.pdf) item.pdf = await this.pack(item.pdf);
		}
		return next;
	}
	async unpack(doc: CanvasDoc) {
		await this.preload(doc);
		const next = structuredClone(doc);
		for (const item of images(next)) {
			item.data_uri = await this.restore(item.data_uri);
			if (item.pdf) item.pdf = await this.restore(item.pdf);
		}
		return next;
	}
	async download(doc: CanvasDoc) {
		const file = await this.unpack(doc);
		saveBlob(
			`${doc.name}.canvas`,
			new Blob([JSON.stringify(file)], { type: "application/json" }),
		);
	}
	async svg(
		engine: Engine,
		doc: CanvasDoc,
		page: number,
		selection: number[],
		scale: number,
	) {
		await this.preload(doc);
		const art = engine<{
			svg: string;
			size: { x: number; y: number };
			name: string;
		}>(doc, { type: "export", page, selection, scale });
		return { ...art, svg: this.embedImages(art.svg) };
	}
	private embedImages(svg: string) {
		return svg.replace(
			/data:image\/(?:png|webp|jpeg);base64,~[0-9a-f.]+/g,
			(ref) => this.image(ref) ?? ref,
		);
	}
	preview(engine: Engine, doc: CanvasDoc, root: number, edge: number) {
		const { svg } = engine<{ svg: string }>(doc, {
			type: "preview",
			root,
			edge,
		});
		return new Blob([this.embedImages(svg)], { type: "image/svg+xml" });
	}
}
export async function exportArt(
	engine: Engine,
	media: Media,
	doc: CanvasDoc,
	page: number,
	selection: number[],
	format: string,
	scale: number,
) {
	const { name, size, svg } = await media.svg(
		engine,
		doc,
		page,
		selection,
		scale,
	);
	const source = new Blob([svg], { type: "image/svg+xml;charset=utf-8" });
	if (format === "svg") {
		saveBlob(`${name}.svg`, source);
		return;
	}
	const width = Math.ceil(size.x * scale);
	const height = Math.ceil(size.y * scale);
	if (width > 8192 || height > 8192 || width * height > 32_000_000)
		throw new Error("Choose a smaller export scale.");
	const canvas = document.createElement("canvas");
	canvas.width = width;
	canvas.height = height;
	const ctx = canvas.getContext("2d");
	if (!ctx) throw new Error("Raster export is unavailable.");
	const image = new Image();
	image.src = URL.createObjectURL(source);
	try {
		await image.decode();
		if (format === "jpeg") {
			ctx.fillStyle = "#fff";
			ctx.fillRect(0, 0, width, height);
		}
		ctx.drawImage(image, 0, 0, width, height);
		const output = await new Promise<Blob | null>((resolve) =>
			canvas.toBlob(resolve, `image/${format}`, 0.96),
		);
		if (!output) throw new Error("Unable to encode the export.");
		saveBlob(`${name}.${output.type.split("/")[1]}`, output);
	} finally {
		URL.revokeObjectURL(image.src);
	}
}

export async function create(
	doc: CanvasDoc,
	id = crypto.randomUUID(),
): Promise<Head> {
	return api(`/api/projects/${id}`, "PUT", {
		baseRevision: 0,
		mutationId: crypto.randomUUID(),
		document: doc,
	});
}
export const openProject = (id: string) => api<Remote>(`/api/projects/${id}`);
