import { createHash } from "node:crypto";
import {
	type Canvas,
	type Engine,
	MAX_DOCUMENT,
} from "@agent-canvas/runner/canvas";
import type { Preview } from "@agent-canvas/runner/vision";
import sharp from "sharp";

type FetchPart = (hash: string) => Promise<string>;
const inline =
	/<image\s[^>]*?href="(data:image\/(?:png|webp|jpeg);base64,[^"]+)"/g;
const formats = new Set(["png", "webp", "jpeg"]);

// Work from the trusted scene exporter, never SVG or URLs supplied by a model.
// Resolve only images reachable from the requested subtree, under its owner.
export async function renderArtwork(
	canvas: Engine,
	doc: Canvas,
	view: Preview,
	edge: number,
	load: FetchPart,
) {
	const { svg } = canvas(doc, {
		type: "preview",
		root: view.id,
		crop: view.crop,
		edge,
	});
	if (!svg || svg.length > 15_000_000) throw new Error("No preview available.");
	const data = new Map<string, string>();
	let total = 0;
	let reads = 0;
	for (const match of svg.matchAll(inline)) {
		const uri = match[1];
		if (!uri || data.has(uri)) continue;
		const raw = uri.slice(uri.indexOf(",") + 1);
		let bytes = raw;
		if (raw.startsWith("~")) {
			const parts: string[] = [];
			for (const hash of raw.slice(1).split(".")) {
				reads++;
				if (reads > 512 || !/^[a-f0-9]{64}$/.test(hash))
					throw new Error("Invalid asset reference.");
				const part = await load(hash);
				if (createHash("sha256").update(part).digest("hex") !== hash)
					throw new Error("Incomplete image.");
				total += part.length;
				if (total > MAX_DOCUMENT) throw new Error("Too many images.");
				parts.push(part);
			}
			bytes = parts.join("");
		} else total += bytes.length;
		if (total > MAX_DOCUMENT) throw new Error("Too many images.");
		const source = Buffer.from(bytes, "base64");
		if (
			!(
				(source[0] === 137 && source[1] === 80) ||
				(source[0] === 255 && source[1] === 216) ||
				(source.toString("ascii", 0, 4) === "RIFF" &&
					source.toString("ascii", 8, 12) === "WEBP")
			)
		)
			throw new Error("Unsupported image type.");
		const image = sharp(source, { limitInputPixels: 64_000_000 });
		const info = await image.metadata();
		if (!info.format || !formats.has(info.format))
			throw new Error("Invalid image format.");
		const scaled = await image
			.rotate()
			.resize({
				width: edge,
				height: edge,
				fit: "inside",
				withoutEnlargement: true,
			})
			.png()
			.toBuffer();
		data.set(uri, `data:image/png;base64,${scaled.toString("base64")}`);
	}
	let expanded = 0;
	const prepared = svg.replace(inline, (tag: string, key: string) => {
		const value = data.get(key);
		expanded += value?.length ?? 0;
		if (!value || expanded > 64 * 1024 * 1024)
			throw new Error("Image preview too large.");
		return tag.replace(key, () => value);
	});
	return sharp(Buffer.from(prepared), { limitInputPixels: 2_500_000 })
		.resize({ width: edge, height: edge, fit: "inside" })
		.flatten({ background: "#e8e9ed" })
		.jpeg({ quality: 91, chromaSubsampling: "4:4:4" })
		.toBuffer();
}
export async function resolvePdf(uri: string, load: FetchPart) {
	const prefix = "data:application/pdf;base64,";
	if (!uri.startsWith(prefix)) throw new Error("Expected a PDF.");
	const raw = uri.slice(prefix.length);
	let data = raw;
	if (raw.startsWith("~")) {
		const hashes = raw.slice(1).split(".");
		if (hashes.length > 14) throw new Error("PDF is too large.");
		const parts: string[] = [];
		for (const hash of hashes) {
			if (!/^[a-f0-9]{64}$/.test(hash)) throw new Error("Invalid attachment.");
			const part = await load(hash);
			if (createHash("sha256").update(part).digest("hex") !== hash)
				throw new Error("Incomplete PDF.");
			parts.push(part);
		}
		data = parts.join("");
	}
	if (
		!data.startsWith("JVBERi0") ||
		data.length > 27_962_028 ||
		!/^[A-Za-z0-9+/]+=*$/.test(data)
	)
		throw new Error("Invalid PDF.");
	return data;
}
