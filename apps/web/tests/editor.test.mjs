import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { models } from "@agent-canvas/runner/models";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import sharp from "sharp";
import { Editor } from "../src/editor/editor";
import { bind, diff } from "../src/editor/engine";
import { Media } from "../src/editor/io";
import { Markdown } from "../src/editor/markdown";
import { idleMs, StreamText } from "../src/editor/room";
import { renderArtwork, resolvePdf } from "../src/server/render";

const module = new WebAssembly.Module(
	readFileSync(new URL("../public/canvas.wasm", import.meta.url)),
);

function client() {
	const engine = bind(module);
	const doc = engine(null, { type: "new", sample: true }).document;
	return new Editor(engine, doc);
}
test("WebAssembly returns the same model catalog and default as the cloud", () => {
	const e = client();
	expect(e.engine(null, { type: "models" }).models).toEqual(models);
	expect(e.doc.agents[0].model.model).toBe(models[0].id);
});

test("sample joins the browser scene, pin moves with its layer and stays out of SVG", () => {
	const e = client();
	expect(e.doc.pages.length).toBe(3);
	const agent = e.doc.agents[0].id;
	const point = { x: 207, y: 460 };
	expect(e.hit(point, 0).id).toBe(21);
	e.prompt(agent, "Leave breathing room", point, false);
	expect(e.snapshot().view.pins[0].point.x).toBeCloseTo(point.x, 2);
	e.select(21);
	e.edit({ op: "translate", by: { x: 18, y: 7 } });
	expect(e.snapshot().view.pins[0].point.x).toBeCloseTo(point.x + 18, 2);
	const output = e.engine(e.doc, {
		type: "export",
		page: 1,
		selection: [20],
		scale: 1,
	});
	expect(output.svg).toContain("<path");
	expect(output.svg).not.toContain("Leave breathing room");
	expect(output.size).toEqual({ x: 720, y: 1020 });
});
test("undo keeps an agent's independent edit and refuses overlapping reversions", () => {
	const e = client();
	const name = e.primary.name;
	e.set(20, "name", "My poster");
	const remote = structuredClone(e.doc);
	remote.pages[0].children[2].bounds.y = 72;
	e.receive(remote);
	e.history();
	expect(e.primary.name).toBe(name);
	expect(e.primary.bounds.y).toBe(72);
	e.history(true);
	expect(e.primary.name).toBe("My poster");
	const collision = structuredClone(e.doc);
	collision.pages[0].children[2].name = "Agent poster";
	e.receive(collision);
	e.history();
	expect(e.snapshot().error).toContain("overwrite");
	expect(e.primary.name).toBe("Agent poster");
});
test("logo variants remain linked on apparel and the layer can be dragged", () => {
	const e = client();
	const logo = e.doc.logos[0];
	e.go(28);
	e.select(e.viewPage().children.at(-1).id);
	e.place(logo.variants[0].source);
	const id = e.primary.id;
	expect(e.primary.kind.type).toBe("instance");
	const start = e.primary.bounds.x;
	e.edit({ op: "translate", by: { x: 25, y: 0 } });
	expect(e.primary.bounds.x).toBe(start + 25);
	e.edit({ op: "switch_logo", id, source: logo.variants[1].source });
	expect(e.primary.kind.source).toBe(logo.variants[1].source);
	expect(e.snapshot().view.page.children.at(-1).children.at(-1).kind.type).toBe(
		"frame",
	);
});
test("changing a chat reference keeps the draft, switches pages and targets the next prompt", () => {
	const e = client();
	const agent = e.doc.agents[0].id;
	e.openAgent(agent);
	e.drafts.set(agent, "Apply this style");
	e.setReference(35);
	expect(e.page).toBe(28);
	expect(e.primary.name).toBe("Caption");
	expect(e.snapshot().agent).toBe(agent);
	expect(e.drafts.get(agent)).toBe("Apply this style");
	expect(
		e.prompt(agent, "Keep the existing type scale", undefined, false),
	).toBeTruthy();
	expect(e.doc.agents[0].notes.at(-1).layer).toBe(35);
	e.setReference(1);
	expect(e.page).toBe(1);
	expect(e.snapshot().selection).toEqual([]);
	expect(e.snapshot().agent).toBe(agent);
	e.setReference(-1);
	expect(e.page).toBe(1);
});
test("ordered chat chunks only display once after reconnect", () => {
	const preview = new StreamText();
	for (const n of [0, 1, 0, 1, 2])
		preview.accept(n, { type: "text-delta", delta: String(n) });
	expect(preview.text).toBe("012");
	preview.accept(3, {
		type: "data-activity",
		data: { phase: "trial", reset: true },
	});
	expect(preview.text).toBe("");
	expect(preview.label).toContain("fresh design");
	expect(preview.mood).toBe("check");
	preview.accept(4, {
		type: "data-activity",
		data: { tool: "canvas.inspect_canvas" },
	});
	expect(preview.mood).toBe("inspect");
	preview.accept(5, { type: "data-activity", data: { tool: "edit_layers" } });
	expect(preview.mood).toBe("design");
	preview.accept(6, { type: "text-delta", delta: "Result" });
	preview.accept(5, { type: "data-activity", data: { tool: "edit_layers" } });
	expect(preview.mood).toBe("reply");
});

test("tool events replace a running row, ignore replays and roll back interrupted steps", () => {
	const stream = new StreamText();
	const update = (seq, index, status) => {
		const item = {
			tool: "inspect_canvas",
			title: "Layers",
			detail: "",
			status,
		};
		stream.accept(seq, { type: "data-activity", data: { item, index } });
	};
	update(0, 0, "running");
	update(1, 0, "complete");
	update(0, 0, "running");
	update(2, 1, "running");
	update(3, 9, "running");
	expect(stream.trace.map((row) => row.status)).toEqual([
		"complete",
		"running",
	]);
	stream.accept(4, {
		type: "data-activity",
		data: { reset: true, traceLength: 1 },
	});
	expect(stream.trace.map((row) => row.status)).toEqual(["complete"]);
	update(5, 1, "failed");
	expect(stream.trace.map((row) => row.status)).toEqual(["complete", "failed"]);
});

test("room restores missed changes after inactivity and preserves a competing edit", async () => {
	const e = client();
	const sockets = [];
	const globalKeys = ["WebSocket", "location", "window", "document"];
	const originals = Object.fromEntries(
		globalKeys.map((k) => [k, Object.getOwnPropertyDescriptor(globalThis, k)]),
	);
	const now = Date.now;
	let time = 0;
	const clock = new Map();
	const win = new EventTarget();
	win.setTimeout = (fn, ms) => {
		clock.set(fn, time + ms);
		return fn;
	};
	win.clearTimeout = (fn) => clock.delete(fn);
	function advance(ms) {
		time += ms;
		for (const [fn, t] of [...clock])
			if (t <= time) {
				clock.delete(fn);
				fn();
			}
	}
	class FakeSocket {
		static OPEN = 1;
		readyState = 1;
		sent = [];
		constructor() {
			sockets.push(this);
		}
		send(msg) {
			this.sent.push(JSON.parse(msg));
		}
		close() {
			this.readyState = 3;
		}
		receive(data) {
			this.onmessage({ data: JSON.stringify(data) });
		}
	}
	const page = new EventTarget();
	page.hasFocus = () => true;
	const home = {
		WebSocket: FakeSocket,
		location: {
			href: "https://example.com/editor/a",
			hostname: "example.com",
			protocol: "https:",
		},
		window: win,
		document: page,
	};
	const tab = new Editor(e.engine, e.doc, {
		id: "a",
		name: e.doc.name,
		document: e.doc,
		revision: 1,
	});
	try {
		for (const [key, value] of Object.entries(home))
			Object.defineProperty(globalThis, key, { value, configurable: true });
		Date.now = () => time;
		tab.start();
		const s = sockets[0];
		s.onopen();
		s.receive({ type: "synced", head: { revision: 1 } });
		expect(s.sent[0]).toEqual({ type: "sync", after: 1 });
		advance(idleMs - 5);
		s.receive({ type: "runs", runs: [] });
		advance(5);
		expect(s.readyState).toBe(3);
		expect(clock.size).toBe(0);
		win.dispatchEvent(new Event("pointermove"));
		const next = sockets[1];
		next.onopen();
		expect(next.sent[0].after).toBe(1);
		const remote = structuredClone(e.doc);
		remote.name = "Remote update";
		next.receive({
			type: "edits",
			entries: [{ changes: diff(e.engine, e.doc, remote), revision: 2 }],
		});
		next.receive({ type: "synced", head: { revision: 2 } });
		expect(tab.doc.name).toBe("Remote update");
		expect(tab.room.dirty).toBe(false);
		tab.edit({ op: "name", name: "My update" });
		const sent = tab.room.flush();
		const body = next.sent.at(-1);
		expect(body.type).toBe("edit");
		expect(body.baseRevision).toBe(2);
		next.receive({
			type: "ack",
			mutationId: body.mutationId,
			head: { revision: 3 },
		});
		await sent;
		expect(tab.room.status).toBe("Saved");
		tab.edit({ op: "name", name: "Local change" });
		next.receive({
			type: "edits",
			entries: [
				{
					changes: [
						{ path: ["name"], before: "My update", after: "Another change" },
					],
					revision: 4,
				},
			],
		});
		expect(tab.doc.name).toBe("Local change");
		expect(tab.room.conflict).toBe(true);
		expect(next.readyState).toBe(3);
		tab.stop();
	} finally {
		Date.now = now;
		for (const k of globalKeys) {
			if (originals[k]) Object.defineProperty(globalThis, k, originals[k]);
			else Reflect.deleteProperty(globalThis, k);
		}
	}
});
test("Human replies reopen an agent's resolved pin with distinct attribution", () => {
	const e = client();
	const id = e.doc.agents[0].id;
	e.prompt(id, "Try here", { x: 207, y: 460 }, false);
	const pin = e.snapshot().view.pins.at(-1).id;
	expect(e.apply("reply", { id: pin, text: "Here?" })).toBeDefined();
	e.apply("resolve_comment", { id: pin, resolved: true });
	expect(e.snapshot().view.pins.at(-1).resolved).toBe(true);
	expect(e.edit({ op: "reply", id: pin, text: "Yes, exactly." })).toBeDefined();
	const updated = e.doc.agents[0].notes.at(-1).pin;
	expect(updated.resolved).toBe(false);
	expect(updated.replies.map((r) => r.from_agent)).toEqual([true, false]);
});
test("comment targeting follows the last agent, including a closed tab or pinned conversation", () => {
	const e = client();
	const first = e.doc.agents[0].id;
	const second = e.newAgent(false);
	expect(second).toBeDefined();
	e.openAgent(first, true);
	e.openAgent();
	expect(e.commentRecipient).toBe(first);
	e.openAgent(second);
	e.closeAgent(second);
	expect(e.commentRecipient).toBe(second);
	const point = { x: 207, y: 460 };
	expect(e.prompt(first, "Review this mark", point, false)).toBeTrue();
	expect(e.commentRecipient).toBe(first);
	const thread = e.snapshot().view.pins[0].id;
	e.openAgent(second);
	e.dialog({ kind: "comment", point, thread });
	expect(e.commentRecipient).toBe(first);
	const empty = new Editor(e.engine, { ...e.doc, agents: [] });
	expect(empty.commentRecipient).toBeUndefined();
});

test("a reopened project prefers the most recent valid prompt, even when an older run finished later", () => {
	const e = client();
	const a = e.doc.agents[0].id;
	const b = e.newAgent(false);
	e.prompt(a, "Review", undefined, false);
	e.prompt(b, "Design", undefined, false);
	const tab = new Editor(e.engine, e.doc, {
		id: "sample",
		document: e.doc,
		name: e.doc.name,
		revision: 18,
	});
	const run = (id, baseRevision, note = 0) => ({
		id: String(baseRevision),
		agentId: String(id),
		note,
		baseRevision,
		status: "complete",
	});
	tab.room.runs = [run(9999, 18), run(b, 17, 99), run(b, 9), run(a, 15)];
	expect(tab.commentRecipient).toBe(a);
	tab.openAgent(b);
	tab.openAgent();
	expect(tab.commentRecipient).toBe(b);
	tab.room.runs = [run(a, 19)];
	expect(tab.commentRecipient).toBe(b);
});
test("scoped image references render the right pixels for a page, subtree, crop or selected bitmap", async () => {
	const e = client();
	const art = e.doc.pages[0].children
		.find((n) => n.id === 20)
		.children.find((n) => n.id === 21);
	const bytes = await sharp({
		create: { width: 16, height: 16, channels: 3, background: "#f9041a" },
	})
		.png()
		.toBuffer();
	const b64 = bytes.toString("base64");
	const hash = createHash("sha256").update(b64).digest("hex");
	art.kind = { type: "image", data_uri: `data:image/png;base64,~${hash}` };
	art.rotation = 0;
	const loads = [];
	const read = async (key) => {
		loads.push(key);
		return b64;
	};
	const selected = await renderArtwork(
		e.engine,
		e.doc,
		{ id: 21, crop: { x: 20, y: 30, w: 150, h: 75 } },
		192,
		read,
	);
	const { data, info } = await sharp(selected)
		.raw()
		.toBuffer({ resolveWithObject: true });
	expect([info.width, info.height]).toEqual([192, 96]);
	const mid = (96 + 192 * 48) * 3;
	expect(data[mid]).toBeGreaterThan(241);
	expect(data[mid + 1]).toBeLessThan(16);
	expect(data[mid + 2]).toBeLessThan(35);
	for (const id of [20, 1, 22]) {
		const out = await renderArtwork(e.engine, e.doc, { id }, 280, read);
		const meta = await sharp(out).metadata();
		expect(Math.max(meta.width, meta.height)).toBe(280);
		expect(meta.format).toBe("jpeg");
	}
	expect(loads).toEqual([hash, hash, hash]);
	await expect(
		renderArtwork(e.engine, e.doc, { id: 21 }, 128, async () => "bad"),
	).rejects.toThrow("Incomplete image");
	await expect(
		renderArtwork(e.engine, e.doc, { id: 567890 }, 128, read),
	).rejects.toThrow();
});
test("chat renders streamed markdown as inert, accessible elements", () => {
	const { engine } = client();
	const text =
		"## Scale\n**Logo** `24 px`\n\n> Note\n\n| Width | Height |\n|--|--|\n| 8 | 4 |\n\n[Help](https://example.org) ![alt](https://example.org/track) [unsafe](javascript:alert) <script>alert(1)</script>";
	const output = renderToStaticMarkup(
		createElement(Markdown, { engine, text, live: true }),
	);
	for (const item of [
		"<h3>",
		"<strong>Logo</strong>",
		"<code>24 px</code>",
		"<blockquote>",
		"<table>",
		'href="https://example.org"',
		'aria-live="polite"',
	])
		expect(output).toContain(item);
	for (const item of ["<script>", "<img", "/track", "javascript:"])
		expect(output).not.toContain(item);
});
test("PDF cover art stays separate from the original, which round trips through chunks", async () => {
	const e = client();
	const pdf = readFileSync(
		new URL("./fixtures/brand.pdf", import.meta.url),
	).toString("base64");
	const data = `data:application/pdf;base64,${pdf}`;
	const doc = e.engine(null, {
		type: "brand",
		name: "Onda",
		assets: [
			{
				name: "Reference",
				width: 500,
				height: 280,
				data_uri: "data:image/png;base64,AAAA",
				pdf: data,
			},
		],
	}).document;
	const media = new Media(false);
	const packed = await media.compact(doc);
	const ref = packed.pages[0].children[0].kind.pdf;
	const hash = createHash("sha256").update(pdf).digest("hex");
	expect(ref).toContain(hash);
	expect(e.engine(packed, { type: "validate" }).assets).toContain(hash);
	expect(
		e.engine(packed, { type: "preview", root: 1, edge: 256 }).svg,
	).not.toContain(hash);
	expect(await media.unpack(packed)).toEqual(doc);
	expect(await resolvePdf(ref, async () => pdf)).toEqual(pdf);
	await expect(resolvePdf(ref, async () => "bad")).rejects.toThrow(
		"Incomplete PDF",
	);
});
test("cold media loads are bounded, shared copies are deduplicated and bad cache hits are revalidated", async () => {
	const e = client();
	const original = globalThis.fetch;
	const values = new Map();
	const doc = e.engine(null, {
		type: "brand",
		name: "Test",
		assets: Array.from({ length: 7 }, (_, i) => {
			const value = Buffer.from(`Test ${i % 6}`).toString("base64");
			const hash = createHash("sha256").update(value).digest("hex");
			values.set(hash, value);
			return {
				name: "Test",
				width: 40,
				height: 40,
				data_uri: `data:image/png;base64,~${hash}`,
			};
		}),
	}).document;
	const calls = [];
	let count = 0;
	let max = 0;
	const corrupt = [...values.keys()][0];
	globalThis.fetch = async (url, opts) => {
		const key = url.split("/").at(-1);
		count++;
		max = Math.max(count, max);
		calls.push([key, opts.cache]);
		await new Promise((resolve) => setTimeout(resolve, 2));
		count--;
		return new Response(
			key === corrupt && opts.cache !== "reload" ? "bad" : values.get(key),
		);
	};
	try {
		const media = new Media(true);
		await media.preload(doc);
		await media.preload(doc);
		expect(calls.filter(([_, mode]) => mode === "default")).toHaveLength(6);
		expect(calls.filter(([_, mode]) => mode === "reload")).toEqual([
			[corrupt, "reload"],
		]);
		expect(max).toBe(4);
		await expect(
			new Media(true).preload({
				pages: [
					{
						kind: { type: "image", data_uri: "data:image/png;base64,~../bad" },
					},
				],
			}),
		).rejects.toThrow("Invalid image");
	} finally {
		globalThis.fetch = original;
	}
});

test("asset thumbnails use isolated Rust previews and leave the active export alone", async () => {
	const e = client();
	const svg = () => e.media.svg(e.engine, e.doc, e.snapshot().page, [20], 1);
	const before = await svg();
	const logo = e.doc.logos[0].variants[0].source;
	const thumb = e.media.preview(e.engine, e.doc, logo, 96);
	expect(thumb.type).toBe("image/svg+xml");
	const text = await thumb.text();
	expect(text).toContain("<path");
	expect(text).not.toContain("Design Festival");
	expect(await svg()).toEqual(before);
});
test("PDF pages stay ordered and editable through import, undo and media packing", async () => {
	const e = client();
	const pdf = readFileSync(
		new URL("./fixtures/brand.pdf", import.meta.url),
	).toString("base64");
	const file = `data:application/pdf;base64,${pdf}`;
	const a = { width: 500, height: 280, data_uri: "data:image/png;base64,AAAA" };
	const b = { width: 280, height: 500, data_uri: "data:image/png;base64,BBBB" };
	expect(
		e.edit({
			op: "import_pdf",
			asset: { name: "Brand", ...a, pdf: file, pages: [b] },
		}),
	).toBeTruthy();
	const root = e.primary;
	expect(root.collection).toBe("pdf");
	expect(root.children.map((n) => n.bounds.w)).toEqual([500, 280]);
	const id = root.children[1].id;
	e.edit({
		op: "surface",
		root: root.id,
		edit: { action: "move", id, index: 0 },
	});
	expect(e.primary.id).toBe(id);
	expect(e.viewPage().children.at(-1).children[0].id).toBe(id);
	e.history();
	expect(e.viewPage().children.at(-1).children[1].id).toBe(id);
	const media = new Media(false);
	const packed = await media.compact(e.doc);
	const copy = await media.unpack(packed);
	expect(copy.pages[0].children.at(-1).children[0].children[0].kind.pdf).toBe(
		file,
	);
	expect(
		copy.pages[0].children.at(-1).children[1].children[0].kind.data_uri,
	).toBe(b.data_uri);
});
