import { readFileSync } from "node:fs";
import { join } from "node:path";
import {
	CanvasError,
	type Engine,
	engine,
	MAX_MANIFEST,
} from "@agent-canvas/runner/canvas";
import { HttpError } from "./errors";

export {
	type Agent,
	type Canvas,
	type Layer,
	MAX_CHUNK,
	MAX_DOCUMENT,
	MAX_MANIFEST,
	type Note,
} from "@agent-canvas/runner/canvas";

let cached: Engine | undefined;
export const agentCanvas: Engine = (document, action) => {
	cached ??= engine(readFileSync(join(process.cwd(), "public/canvas.wasm")));
	return cached(document, action);
};

export const canvas: Engine = (document, action) => {
	try {
		return agentCanvas(document, action);
	} catch (e) {
		if (e instanceof CanvasError) {
			if (e.message === "Another editor changed the same property.")
				throw new HttpError(409, e.message);
			throw new HttpError(422, e.message);
		}
		throw e;
	}
};

export function validate(input: unknown) {
	if (Buffer.byteLength(JSON.stringify(input)) > MAX_MANIFEST)
		throw new HttpError(
			413,
			"Cloud layer data exceeds 3.8 MB. Keep a local copy.",
		);
	const info = canvas(input, { type: "validate" });
	const doc = info.document;
	if (
		!doc ||
		!Number.isSafeInteger(doc.next_id) ||
		!info.name ||
		info.name.length > 256 ||
		info.name.includes("\0")
	) {
		throw new HttpError(422, "Use a shorter name and valid layer identifiers.");
	}
	// Persist the same defaults as the desktop, including arrays in old files.
	const encoded = JSON.stringify(doc);
	const size = Buffer.byteLength(encoded);
	if (size > MAX_MANIFEST)
		throw new HttpError(
			413,
			"Cloud layer data exceeds 3.8 MB. Keep a local copy.",
		);
	return { encoded, size, name: info.name, assets: info.assets ?? [], doc };
}
