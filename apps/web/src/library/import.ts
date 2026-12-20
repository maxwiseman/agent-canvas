import type { Media } from "@/editor/io";
import type { CanvasDoc, Engine } from "@/editor/types";

type PageImage = { width: number; height: number; data_uri: string };
type Attachment = {
	pages?: PageImage[];
	name: string;
	data_uri: string;
	width: number;
	height: number;
	pdf?: string;
	logo: boolean;
};
export type Reference = Attachment & { key: string; bytes: number };
const MB = 1024 * 1024;
const maxPDF = 20 * MB;
export const fileTypes = ".png,.jpeg,.jpg,.webp,.svg,.pdf";
const format = (file: File) => file.name.toLowerCase().split(".").pop() ?? "";
function uri(file: Blob) {
	return new Promise<string>((ok, fail) => {
		const reader = new FileReader();
		reader.onload = () => ok(String(reader.result));
		reader.onerror = () => fail(new Error("Couldn’t read this file."));
		reader.readAsDataURL(file);
	});
}
export async function readPDF(file: File) {
	if (file.size > maxPDF || (await file.slice(0, 5).text()) !== "%PDF-")
		throw new Error("Choose a readable PDF up to 20 MB.");
	const pdf = await import("pdfjs-dist");
	pdf.GlobalWorkerOptions.workerSrc = new URL(
		"pdfjs-dist/build/pdf.worker.min.mjs",
		import.meta.url,
	).toString();
	const task = pdf.getDocument({
		data: await file.arrayBuffer(),
		useWorkerFetch: false,
		useWasm: false,
		maxImageSize: 64_000_000,
		canvasMaxAreaInBytes: 32 * MB,
	});
	try {
		const doc = await task.promise;
		if (doc.numPages > 128)
			throw new Error("Choose a PDF with up to 128 pages.");
		const pages: PageImage[] = [];
		let bytes = 0;
		const edge = Math.min(1600, Math.sqrt(80_000_000 / doc.numPages));
		const canvas = document.createElement("canvas");
		for (let i = 1; i <= doc.numPages; i++) {
			const page = await doc.getPage(i);
			const size = page.getViewport({ scale: 1 });
			const viewport = page.getViewport({
				scale: edge / Math.max(size.width, size.height),
			});
			canvas.width = Math.max(1, Math.round(viewport.width));
			canvas.height = Math.max(1, Math.round(viewport.height));
			await page.render({ viewport, canvas, background: "white" }).promise;
			const data_uri = canvas.toDataURL("image/jpeg", 0.93);
			page.cleanup();
			bytes += data_uri.length;
			if (bytes > 84 * MB) throw new Error("Use a smaller PDF.");
			pages.push({ data_uri, width: canvas.width, height: canvas.height });
		}
		const [first, ...rest] = pages;
		if (!first) throw new Error("Empty PDF.");
		return {
			...first,
			pages: rest,
			pdf: await uri(file.slice(0, file.size, "application/pdf")),
		};
	} catch (error) {
		if (
			error instanceof Error &&
			/^(Choose a PDF|Use a smaller)/.test(error.message)
		)
			throw error;
		throw new Error("Choose a readable, unlocked PDF.");
	} finally {
		await task.destroy();
	}
}
async function readImage(file: File) {
	const mime = (
		{
			png: "png",
			jpg: "jpeg",
			jpeg: "jpeg",
			webp: "webp",
			svg: "svg+xml",
		} as Record<string, string>
	)[format(file)];
	if (!mime) throw new Error("Choose a PNG, JPEG, WebP, SVG or PDF.");
	const raster = mime !== "svg+xml";
	const src = await uri(file.slice(0, file.size, `image/${mime}`));
	const image = new Image();
	image.src = src;
	await image.decode().catch(() => {
		throw new Error("Choose a readable image.");
	});
	const w = image.naturalWidth;
	const h = image.naturalHeight;
	if (!w || !h || w * h > 64_000_000)
		throw new Error("Choose an image of up to 64 megapixels.");
	if (raster) return { data_uri: src, width: w, height: h };
	// Render SVG inside an isolated image. Never insert a user's XML into the DOM.
	const canvas = document.createElement("canvas");
	const scale = 2048 / Math.max(w, h);
	canvas.width = Math.max(1, Math.round(w * scale));
	canvas.height = Math.max(1, Math.round(h * scale));
	const ctx = canvas.getContext("2d");
	if (!ctx) throw new Error("This browser could not open the SVG.");
	ctx.drawImage(image, 0, 0, canvas.width, canvas.height);
	return {
		data_uri: canvas.toDataURL("image/png"),
		width: canvas.width,
		height: canvas.height,
	};
}
export async function readReferences(
	current: Reference[],
	files: File[],
): Promise<Reference[]> {
	if (current.length + files.length > 8)
		throw new Error("Use up to eight files per brand.");
	const added: Reference[] = [];
	let pdfBytes = current.reduce((n, f) => n + (f.pdf ? f.bytes : 0), 0);
	let total = current.reduce(
		(n, f) =>
			n +
			(f.pages ?? []).reduce((sum, p) => sum + p.data_uri.length, 0) +
			f.data_uri.length +
			(f.pdf?.length ?? 0),
		0,
	);
	for (const file of files) {
		const pdf = format(file) === "pdf";
		if (pdf) pdfBytes += file.size;
		if (pdfBytes > maxPDF)
			throw new Error("PDFs may total up to 20 MB per import.");
		if (file.size > 32 * MB) throw new Error("Use images under 32 MB each.");
		const name = pdf ? file.name : file.name.replace(/\.[^.]+$/, "");
		const item: Reference = {
			...(await (pdf ? readPDF(file) : readImage(file))),
			name,
			logo: !pdf && /logo|wordmark/i.test(name),
			key: crypto.randomUUID(),
			bytes: file.size,
		};
		total +=
			(item.pages ?? []).reduce((sum, p) => sum + p.data_uri.length, 0) +
			item.data_uri.length +
			(item.pdf?.length ?? 0);
		if (total > 124 * MB)
			throw new Error("Choose smaller files for this project.");
		added.push(item);
	}
	return [...current, ...added];
}
export async function packAsset(media: Media, file: Attachment) {
	const { width, height, name, logo, pdf } = file;
	const pages: PageImage[] = [];
	for (const page of file.pages ?? [])
		pages.push({ ...page, data_uri: await media.pack(page.data_uri) });
	return {
		name,
		width,
		height,
		logo,
		data_uri: await media.pack(file.data_uri),
		pdf: pdf ? await media.pack(pdf) : undefined,
		pages: file.pages ? pages : undefined,
	};
}
export async function brand(
	engine: Engine,
	media: Media,
	name: string,
	files: Reference[],
	brief: string,
) {
	const assets: Attachment[] = [];
	for (const file of files) {
		assets.push(await packAsset(media, file));
	}
	return engine(null, { type: "brand", name, assets, brief }).document;
}
export async function imported(
	engine: Engine,
	media: Media,
	file: File,
): Promise<CanvasDoc> {
	if (file.size > 128 * MB) throw new Error("Choose a project under 128 MB.");
	const data = JSON.parse(await file.text());
	const packed = await media.compact(data);
	return engine(packed, { type: "validate" }).document;
}
