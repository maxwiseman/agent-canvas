import { useCallback, useEffect, useRef, useState } from "react";
import type { Camera } from "./camera";
import type { CanvasDoc, Point, Tool } from "./types";
import { useEditor } from "./ui";

type Change = {
	generation: number;
	page: number;
	selection: number[];
	tool: Tool;
	camera: Camera;
	editing: boolean;
	comment?: Point;
	document?: CanvasDoc;
	error?: string;
};

type Board = {
	fabric(
		hoodie: boolean,
		width: number,
		height: number,
		rgba: Uint8Array,
	): void;
	reference(id: number, flat: boolean): void;
	sync(chrome: string, doc?: string): void;
	image(id: number, width: number, height: number, rgba: Uint8Array): void;
	command(key: string, value: number): void;
	free(): void;
};

type Module = { default(): Promise<unknown>; Board: new (id: string) => Board };
const materials = new Set<string>();
let shared: Promise<Module> | undefined;

let attempt = 0;
async function load() {
	// A failed dynamic import can stay cached under its original URL.
	const path = attempt ? `/rune/board.js?retry=${attempt}` : "/rune/board.js";
	const wasm: Module = await import(
		/* webpackIgnore: true */ /* turbopackIgnore: true */ path
	);
	await wasm.default();
	return wasm;
}

async function pixels(uri: string) {
	const img = new Image();
	img.src = uri;
	await img.decode();
	const w = img.naturalWidth;
	const h = img.naturalHeight;
	if (w > 8192 || h > 8192) throw new Error("Image exceeds Rune upload limit");
	const ctx = new OffscreenCanvas(w, h).getContext("2d");
	if (!ctx) throw new Error("Image conversion failed.");
	ctx.drawImage(img, 0, 0);
	return {
		w,
		h,
		bytes: new Uint8Array(ctx.getImageData(0, 0, w, h).data.buffer),
	};
}

type Failure = "graphics" | "runtime";
export function useRune() {
	const [status, setStatus] = useState<"loading" | "ready" | Failure>(
		"loading",
	);
	const ready = useCallback(
		() => setStatus((current) => (current === "loading" ? "ready" : current)),
		[],
	);
	return {
		visible: status === "ready",
		failure: status === "graphics" || status === "runtime" ? status : undefined,
		ready,
		onFailure: setStatus,
		retry: () => setStatus("loading"),
	};
}

// Interactive stages receive Rune input directly. The chat preview stays passive.
export function RuneBoard({
	onCamera,
	reference,
	onFailure,
	ready,
	visible,
}: {
	ready: () => void;
	visible: boolean;
	onCamera?: (value: Camera) => void;
	reference?: number;
	onFailure: (reason: Failure) => void;
}) {
	const { s, e } = useEditor();
	const [board, attach] = useState<Board>();
	const surface = useRef<HTMLCanvasElement>(null);
	const loaded = useRef(new Map<number, string>());
	const applied = useRef<CanvasDoc | undefined>(undefined);
	const generation = useRef(0);
	const {
		doc,
		flat,
		page,
		mediaVersion,
		index,
		selection,
		tool,
		grid,
		fit,
		hoverLayer,
		constrain,
		dialog,
		agent,
	} = s;
	const blocked = !!(dialog || agent);
	const [dark, setDark] = useState(
		() =>
			typeof window !== "undefined" &&
			window.matchMedia("(prefers-color-scheme: dark)").matches,
	);
	useEffect(() => {
		const query = window.matchMedia("(prefers-color-scheme: dark)");
		const changed = () => setDark(query.matches);
		query.addEventListener("change", changed);
		return () => query.removeEventListener("change", changed);
	}, []);

	useEffect(() => {
		const canvas = surface.current;
		if (!canvas) return;
		let canceled = false;
		let handle: Board | undefined;
		const fail = (event?: Event) => {
			event?.preventDefault();
			if (!canceled) onFailure(event ? "graphics" : "runtime");
		};
		canvas.addEventListener("runepresent", ready, { once: true });
		canvas.addEventListener("runegpufallback", fail);
		shared ??= load().catch((error) => {
			shared = undefined;
			attempt++;
			throw error;
		});
		shared
			.then(({ Board }) => {
				if (canceled) return;
				handle = new Board(canvas.id);
				attach(handle);
			})
			.catch((err) => {
				console.warn("Rune mount failed", err);
				fail();
			});
		return () => {
			canceled = true;
			canvas.removeEventListener("runepresent", ready);
			canvas.removeEventListener("runegpufallback", fail);
			handle?.free();
		};
	}, [onFailure, ready]);

	useEffect(() => {
		const canvas = surface.current;
		if (!board || !canvas || !onCamera) return;
		e.canvasCommand = (key, value = 0) => board.command(key, value);
		function changed(event: Event) {
			const delta = JSON.parse((event as CustomEvent<string>).detail) as Change;
			if (delta.generation !== generation.current || applied.current !== e.doc)
				return;
			const state = e.snapshot();
			e.canvasEditing = delta.editing;
			onCamera?.(delta.camera);
			if (delta.document) {
				try {
					e.commitCanvas(delta.document, delta.page, delta.selection);
					applied.current = delta.document;
				} catch (error) {
					e.warn(error);
					onFailure("runtime");
					return;
				}
			} else if (delta.page !== state.page) {
				e.go(delta.page, delta.selection);
			} else if (delta.selection.join() !== state.selection.join()) {
				e.ui({ selection: delta.selection });
			}
			if (delta.tool !== state.tool) e.ui({ tool: delta.tool });
			if (delta.comment) e.dialog({ kind: "comment", point: delta.comment });
			if (delta.error) e.ui({ error: delta.error });
		}
		canvas.addEventListener("canvas-change", changed);
		return () => {
			canvas.removeEventListener("canvas-change", changed);
			e.canvasCommand = undefined;
			e.canvasEditing = false;
		};
	}, [board, e, onCamera, onFailure]);

	useEffect(() => {
		if (!board) return;
		try {
			const replace = doc !== applied.current;
			if (replace) generation.current++;
			board.sync(
				JSON.stringify({
					page,
					selection,
					tool,
					grid,
					flat,
					dark,
					blocked,
					hover: hoverLayer,
					constrain,
					generation: generation.current,
					fit: fit.token,
					focus:
						fit.mode === "selection" ||
						(fit.mode === "initial" && window.innerWidth < 860),
				}),
				replace ? JSON.stringify(doc) : undefined,
			);
			applied.current = doc;
			if (reference !== undefined) board.reference(reference, flat);
		} catch (error) {
			console.warn(error);
			onFailure("runtime");
		}
	}, [
		board,
		doc,
		page,
		selection,
		tool,
		grid,
		flat,
		dark,
		fit,
		hoverLayer,
		constrain,
		blocked,
		reference,
		onFailure,
	]);

	// biome-ignore lint/correctness/useExhaustiveDependencies: mediaVersion signals newly downloaded assets in the same cache.
	useEffect(() => {
		if (!board) return;
		let canceled = false;
		for (const id of loaded.current.keys())
			if (index.get(id)?.node.kind.type !== "image") loaded.current.delete(id);
		const pending = new Set<string>();
		for (const [id, { node, page: owner }] of index) {
			const kind = node.product;
			if (
				!flat &&
				owner === page &&
				(kind === "hoodie" || kind === "t_shirt") &&
				!materials.has(kind) &&
				!pending.has(kind)
			) {
				pending.add(kind);
				const hoodie = kind === "hoodie";
				pixels(hoodie ? "/materials/hoodie.png" : "/materials/tee.png")
					.then(({ w, h, bytes }) => {
						if (canceled) return;
						board.fabric(hoodie, w, h, bytes);
						materials.add(kind);
					})
					.catch(() => {
						if (!canceled)
							e.warn(new Error("Couldn’t load the fabric texture."));
					});
			}
			if (node.kind.type !== "image") continue;
			const ref = node.kind.data_uri;
			if (loaded.current.get(id) === ref) continue;
			loaded.current.delete(id);
			const uri = e.media.image(ref);
			if (!uri) continue;
			pixels(uri)
				.then(({ w, h, bytes }) => {
					if (canceled) return;
					board.image(id, w, h, bytes);
					loaded.current.set(id, ref);
				})
				.catch((error) => {
					console.warn(error);
					if (!canceled) e.warn(new Error(`Couldn’t display ${node.name}.`));
				});
		}
		return () => {
			canceled = true;
		};
	}, [index, e, board, mediaVersion, page, flat]);

	return (
		<canvas
			ref={surface}
			id={reference !== undefined ? "rune-reference" : "rune-art"}
			className={reference === undefined ? "canvas-art" : undefined}
			style={{
				position: reference !== undefined ? "absolute" : undefined,
				inset: reference !== undefined ? 0 : undefined,
				pointerEvents: reference === undefined && visible ? "auto" : "none",
				display: visible ? "block" : undefined,
				opacity: visible ? 1 : 0,
				width: "100%",
				height: "100%",
			}}
			aria-label={s.view.page.name}
		/>
	);
}
