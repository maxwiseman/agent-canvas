import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { simulateReadableStream } from "ai";
import { MockLanguageModelV4 } from "ai/test";
import { legacyPause } from "../src/activity";
import { engine } from "../src/canvas";
import { prompt } from "../src/context";
import { defaultModel, models } from "../src/models";
import { advance, continueRun, estimatedMicros, startRun } from "../src/runner";

const canvas = engine(
	readFileSync(
		new URL("../../../apps/web/public/canvas.wasm", import.meta.url),
	),
);
const fixture = () =>
	JSON.parse(
		readFileSync(
			new URL("../../../target/cloud-fixture.json", import.meta.url),
			"utf8",
		),
	);
function message(text: string) {
	return [
		{ type: "text-start", id: "message" },
		{ type: "text-delta", id: "message", delta: text },
		{ type: "text-end", id: "message" },
	];
}
function call(name: string, args: object) {
	return {
		type: "tool-call",
		toolCallId: crypto.randomUUID(),
		toolName: name,
		input: JSON.stringify(args),
	};
}
function step(
	run,
	parts,
	emit = undefined,
	render = undefined,
	capture = undefined,
) {
	const model = new MockLanguageModelV4({
		doStream: async (request) => {
			capture?.(request);
			return {
				stream: simulateReadableStream({
					initialDelayInMs: 0,
					chunkDelayInMs: 0,
					chunks: [
						...parts,
						{
							type: "finish",
							finishReason: {
								unified: parts.some((p) => p.type === "tool-call")
									? "tool-calls"
									: "stop",
							},
							usage: {
								inputTokens: { total: 12, noCache: 12 },
								outputTokens: { total: 15, text: 15 },
							},
						},
					],
				}),
			};
		},
	});
	return advance(JSON.parse(JSON.stringify(run)), {
		canvas,
		model,
		emit,
		render,
	});
}

test("new projects, saved models, and published rates agree with the shared catalog", () => {
	const doc = fixture();
	const bot = doc.agents[0];
	expect(bot.model.model).toBe(defaultModel);
	expect(models[0]?.legacy).toBe(false);
	expect(new Set(models.map((m) => m.id)).size).toBe(models.length);
	for (const { id, input, output } of models) {
		expect(input).toBeGreaterThan(0);
		expect(output).toBeGreaterThan(0);
		bot.model = { provider: "cloud", model: id };
		expect(startRun(doc, bot.id, 0, false).model).toBe(id);
	}
});

test("only the requested host is allowed to run a saved model", () => {
	const doc = fixture();
	const bot = doc.agents[0];
	expect(() => startRun(doc, bot.id, 0, true)).toThrow();
	bot.model = { provider: "chatgpt", model: "user-choice" };
	expect(() => startRun(doc, bot.id, 0, false)).toThrow();
	expect(startRun(doc, bot.id, 0, true).local).toBe(true);
	bot.model = { provider: "cloud", model: "other" };
	expect(() => startRun(doc, bot.id, 0, false)).toThrow();
});

for (const mode of ["cloud", "chatgpt"]) {
	test(
		mode +
			" resumes with the same logo tools, advisory rules and independent exceptions",
		async () => {
			const doc = fixture();
			const bot = doc.agents[0];
			const art = doc.logos[0];
			if (mode === "chatgpt")
				bot.model = { provider: "chatgpt", model: "test-model" };
			const begin = startRun(doc, bot.id, 0, mode === "chatgpt");
			const place = call("edit_layers", {
				edits: [
					{
						op: "insert",
						parent: 20,
						layer: {
							shape: "logo",
							name: "Festival stamp",
							bounds: { x: 2, y: 2, w: 60, h: 60 },
							source: art.variants[0].source,
						},
					},
				],
			});
			const add = call("add_rule", {
				rule: {
					product: "poster",
					rationale: "Give the mark breathing room.",
					check: {
						kind: "logo_clear_space",
						logo: art.id,
						value: 0.5,
						unit: "height",
					},
				},
			});
			const a = await step(begin, [place, add]);
			const replay = await step(begin, [place, add]);
			expect(replay.draft).toEqual(a.draft);
			expect(a.draft.rules.length).toBe(doc.rules.length + 1);
			const layer = a.draft.pages[0].children[2].children.at(-1).id;
			const rule = a.draft.rules.at(-1).id;
			const b = await step(a, [
				call("switch_logo", { id: layer, source: art.variants[2].source }),
				call("ignore_here", { layer, rule, reason: "Intentional edge stamp." }),
			]);
			expect(b.draft.pages[0].children[2].children.at(-1).kind.source).toBe(
				art.variants[2].source,
			);
			expect(b.draft.exceptions[0]).toEqual({
				layer,
				rule,
				reason: "Intentional edge stamp.",
			});
			const report = canvas(b.draft, { type: "lint", root: 20 }).reports.at(-1);
			expect(report.ignored.length).toBe(1);
			expect(report.issues).toBe(0);
			const c = await step(b, [call("restore_check", { layer, rule })]);
			expect(
				canvas(c.draft, { type: "lint", root: 20 }).reports.at(-1).issues,
			).toBe(1);
			const chunks = [];
			const done = await step(
				c,
				message("I chose the reversed variant."),
				(chunk) => chunks.push(chunk),
			);
			expect(chunks.map((c) => c.type)).toEqual([
				"text-start",
				"text-delta",
				"text-end",
			]);
			expect(done.done).toBe(true);
			expect(done.draft.agents[0].notes[0].pin.replies[0].text).toBe(
				"I chose the reversed variant.",
			);
			expect(done.history.length).toBe(0);
			expect(await advance(done, { canvas })).toBe(done);
			expect(doc.agents[0].notes[0].pin.replies.length).toBe(0);
		},
	);
}

const lesson = (guide: string) =>
	call("train_style", {
		example: 20,
		guide,
		brief: "Create a festival poster.",
		rule: {
			product: "poster",
			rationale: "Readable at a distance.",
			check: { kind: "minimum_text", px: 48 },
		},
	});
const trial = (size: number) =>
	call("design_product", {
		design: {
			name: "New poster",
			product: "poster",
			background: "Paper",
			layers: [
				{
					shape: "text",
					bounds: { x: 150, y: 240, w: 700, h: 100 },
					text: "Festival",
					size,
					name: "Title",
					fill: "Ultramarine",
				},
			],
		},
	});

test("fresh trial receives no prior feedback or rejected designs", async () => {
	const doc = fixture();
	const run = startRun(doc, doc.agents[1].id, 0, false);
	const a = await step(run, [lesson("Use readable type.")]);
	expect(a.phase).toBe("trial");
	expect(prompt(a)).not.toContain(doc.agents[1].notes[0].text);
	const b = await step(a, [trial(28)]);
	expect(b.phase).toBe("trainer");
	expect(b.attempt).toBe(2);
	expect(b.draft.pages[0].children.length).toBe(doc.pages[0].children.length);
	expect(b.brief.issues.length).toBeGreaterThan(0);
	const c = await step(b, [lesson("Set every line to 48px or larger.")]);
	expect(c.history).toHaveLength(0);
	expect(prompt(c)).not.toContain("28");
	const done = await step(c, [trial(60)]);
	expect(done.done).toBe(true);
	expect(done.draft.pages[0].children.length).toBe(
		doc.pages[0].children.length + 1,
	);
	expect(done.draft.rules.length).toBe(doc.rules.length + 1);
	expect(done.draft.agents[1].notes[0].answer).toContain("2 trials");
});

test("three imperfect attempts keep only the latest draft with an honest review state", async () => {
	const doc = fixture();
	let run = startRun(doc, doc.agents[1].id, 0, false);
	for (let i = 0; i < 3; i++) {
		run = await step(run, [lesson(`Tip ${i}`)]);
		run = await step(run, [trial(14 + i)]);
	}
	expect(run.done).toBe(true);
	expect(run.draft.pages[0].children.length).toBe(
		doc.pages[0].children.length + 1,
	);
	expect(run.draft.pages[0].children.at(-1).children[0].kind.size).toBe(16);
	expect(run.draft.design_md).toBe("Tip 2");
	expect(run.draft.agents[1].notes[0].answer).toContain("review");
});
for (const local of [true, false]) {
	test(
		(local ? "local" : "hosted") +
			" native previews are scoped to one model step and never copied into checkpoints or events",
		async () => {
			const doc = fixture();
			const bot = doc.agents[0];
			if (local) bot.model = { provider: "chatgpt", model: "example" };
			const events = [];
			const input = [];
			const renders = [];
			const data =
				"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/w8AAgMBApN+jbkAAAAASUVORK5CYII=";
			const stream = (run, parts) =>
				step(
					run,
					parts,
					(chunk) => {
						events.push(chunk);
					},
					async (_, view, edge) => {
						renders.push([view.id, edge]);
						return { data, mediaType: "image/png" };
					},
					(req) => input.push(req.prompt),
				);
			const views = [
				{ id: 1 },
				{ id: 20 },
				{ id: 21, crop: { x: 0, y: 0, w: 84, h: 72 } },
			];
			const start = startRun(doc, bot.id, 0, local);
			const read = await stream(start, [
				call("preview_artwork", { views }),
				call("inspect_vector", { id: 21 }),
			]);
			expect(read.views).toEqual(views);
			expect(JSON.stringify(read.history)).toContain("incoming");
			expect(JSON.stringify(read.history)).not.toContain(data);
			const edit = await stream(read, [
				call("edit_vector", {
					id: 21,
					edits: [{ op: "move", path: 0, index: 0, at: { x: 30, y: 22 } }],
				}),
			]);
			expect(JSON.stringify(edit.history)).not.toContain(data);
			const result = canvas(edit.draft, {
				type: "inspect_vector",
				id: 21,
			}).result;
			expect(result.points[0].at.x).toBeCloseTo(30, 3);
			const end = await stream(edit, message("Verified."));
			expect(end.done).toBe(true);
			expect(renders).toEqual([
				[21, 1024],
				[1, 768],
				[20, 768],
				[21, 768],
			]);
			const images = input.map((messages) =>
				messages.flatMap((m) =>
					Array.isArray(m.content)
						? m.content.filter((c) => c.mediaType === "image/png")
						: [],
				),
			);
			expect(images.map((arr) => arr.length)).toEqual([1, 3, 0]);
			const file = images[0][0];
			expect(file.type).toBe("file");
			expect(file.data.data).toBe(data);
			expect(JSON.stringify(events)).not.toContain(data);
		},
	);
}
test("an invalid preview or vector edit gives actionable feedback without mutating the draft", async () => {
	const doc = fixture();
	const start = startRun(doc, doc.agents[0].id, 0, false);
	const read = await step(start, [
		call("preview_artwork", { views: [{ id: 9999 }] }),
		call("edit_vector", {
			id: 21,
			edits: [
				{ op: "remove", path: 0, index: 1 },
				{ op: "move", path: 9999, index: 1, at: { x: 10, y: 10 } },
			],
		}),
	]);
	expect(read.draft).toEqual(start.draft);
	expect(read.views).toBeUndefined();
	expect(JSON.stringify(read.history)).toContain("Unknown layer ID");
	expect(JSON.stringify(read.history)).toContain("Unknown contour");
});
test("brand onboarding sends every asset, records the guide and keeps logo variants reusable", async () => {
	const asset = {
		name: "Mark",
		width: 360,
		height: 144,
		logo: true,
		data_uri: `data:image/png;base64,~${"a".repeat(64)}`,
	};
	const doc = canvas(null, {
		type: "brand",
		assets: [asset, { ...asset, name: "Reference", logo: false }],
		name: "Redwood",
		brief: "Prefer generous margins.",
	}).document;
	const agent = doc.agents[0];
	expect(agent.model.model).toBe("openai/gpt-6.3-astra");
	const start = startRun(doc, agent.id, 0, false);
	const guide = "## Palette\nRedwood red is the primary accent.";
	const images = [];
	const result = await step(
		start,
		[
			call("write_guide", {
				guide,
				colors: [{ name: "Redwood", hex: "#AE2922" }],
			}),
		],
		undefined,
		async (_, view) => {
			images.push(view.id);
			return { mediaType: "image/png", data: "AAAA" };
		},
		(request) => {
			expect(request.toolChoice.type).toBe("required");
			expect(request.tools.map((t) => t.name)).toEqual(["write_guide"]);
			expect(JSON.stringify(request.prompt)).toContain(
				"Prefer generous margins.",
			);
		},
	);
	expect(images).toEqual(doc.pages[0].children.map((c) => c.id));
	expect(result.done).toBe(true);
	expect(result.draft.design_md).toBe(guide);
	expect(result.draft.swatches[0].rgb).toBe(0xae2922);
	expect(result.draft.logos[0].variants[0].source).toBe(images[0]);
	await expect(
		step(start, message("Done"), undefined, async () => {
			throw new Error("Missing");
		}),
	).rejects.toThrow("brand reference");
	expect(doc.design_md).toBe("");
});
test("brand PDFs use file parts without putting base64 in messages or saved steps", async () => {
	const data = readFileSync(
		new URL("../../../apps/web/tests/fixtures/brand.pdf", import.meta.url),
	).toString("base64");
	const asset = {
		name: "Guide",
		width: 500,
		height: 280,
		data_uri: `data:image/png;base64,~${"a".repeat(64)}`,
		pdf: `data:application/pdf;base64,~${"b".repeat(64)}`,
		pages: [
			{
				width: 280,
				height: 500,
				data_uri: `data:image/png;base64,~${"c".repeat(64)}`,
			},
		],
	};
	const doc = canvas(null, {
		type: "brand",
		assets: [asset],
		name: "Onda",
	}).document;
	const start = startRun(doc, doc.agents[0].id, 0, false);
	let received:
		| { mediaType: string; data: { data: string }; filename: string }
		| undefined;
	const result = await step(
		start,
		[call("write_guide", { guide: "## Voice" })],
		undefined,
		async (_, view) => {
			const pdf = doc.pages[0].children[0];
			expect(pdf.children).toHaveLength(2);
			expect(view.id).toBe(pdf.children[0].children[0].id);
			return { data, mediaType: "application/pdf" };
		},
		(request) => {
			received = request.prompt
				.find((m) => m.role === "user")
				.content.find((p) => p.type === "file");
		},
	);
	expect(received.mediaType).toBe("application/pdf");
	expect(received.data.data).toBe(data);
	expect(received.filename).toEndWith(".pdf");
	expect(JSON.stringify(result)).not.toContain(data);
});
test("Astra can go past the old 25-cent cutoff and Continue preserves work and pending previews", async () => {
	const doc = fixture();
	const id = doc.agents[0].id;
	const old = startRun(doc, id, 0, false);
	old.inputTokens = 32_000;
	const inspected = await step(old, [call("inspect_canvas", { root: 20 })]);
	expect(estimatedMicros(inspected)).toBeGreaterThan(250_000);
	expect(inspected.pause).toBeUndefined();
	inspected.inputTokens = 125_000;
	const events = [];
	const paused = await step(
		inspected,
		[trial(80), call("preview_artwork", { views: [{ id: 20 }] })],
		(e) => events.push(e),
	);
	expect(paused.pause.reason).toBe("budget");
	expect(paused.done).toBe(false);
	expect(await advance(paused, { canvas })).toBe(paused);
	const saved = canvas(paused.draft, { type: "validate" }).document;
	const note = saved.agents[0].notes[0];
	expect(note.pause).toEqual(paused.pause);
	expect(note.pin.replies).toEqual([]);
	expect(note.trace.map((t) => [t.tool, t.status])).toEqual([
		["inspect_canvas", "complete"],
		["design_product", "complete"],
		["preview_artwork", "complete"],
	]);
	expect(events.filter((e) => e.data?.item?.status === "running").length).toBe(
		2,
	);
	expect(events.filter((e) => e.data?.item?.status === "complete").length).toBe(
		2,
	);
	expect(JSON.stringify(events)).not.toContain("Festival");
	expect(JSON.stringify(events)).not.toContain("toolCallId");
	const edited = structuredClone(saved);
	edited.agents[0].notes[0].pin.replies.push({
		from_agent: false,
		text: "Make it twice as wide instead.",
	});
	const current = continueRun(edited, id, 0, false, paused, true);
	expect(current.history.at(-1).content).toContain(
		"Make it twice as wide instead.",
	);
	const resumed = continueRun(saved, id, 0, false, paused);
	expect(resumed.history.length).toBeGreaterThan(2);
	expect(resumed.views).toEqual([{ id: 20 }]);
	expect(resumed.step).toBe(0);
	expect(estimatedMicros(resumed)).toBe(0);
	const answer = await step(resumed, message("Done."), undefined, async () => ({
		data: "iVBORw0KGgo=",
		mediaType: "image/png",
	}));
	expect(answer.done).toBe(true);
	expect(answer.draft.pages).toEqual(saved.pages);
	const answered = answer.draft.agents[0].notes[0];
	expect(answered.pause).toBeUndefined();
	expect(answered.pin.replies[0].text).toBe("Done.");
	expect(answered.trace.length).toBe(3);
	expect(saved.agents[0].notes[0].pause).toEqual(paused.pause);
	expect(
		continueRun(saved, id, 0, false, {
			...paused,
			pause: { ...paused.pause, key: crypto.randomUUID() },
		}).history,
	).toEqual([]);
});
test("trainer spend spans the lesson and trial, with the trial resuming in isolation", async () => {
	const doc = fixture();
	const id = doc.agents[1].id;
	const run = startRun(doc, id, 0, false);
	run.inputTokens = 125_000;
	const paused = await step(run, [lesson("Make this readable")]);
	expect(paused.phase).toBe("trial");
	expect(paused.pause?.reason).toBe("budget");
	const next = continueRun(paused.draft, id, 0, false, paused);
	expect(next.phase).toBe("trial");
	expect(next.history).toEqual([]);
	expect(prompt(next)).not.toContain(doc.agents[1].notes[0].text);
	const done = await step(next, [trial(64)]);
	expect(done.done).toBe(true);
	expect(done.draft.agents[1].notes[0].answer).toContain("verified");
});
test("previous limit replies can continue, real answers cannot be double billed", async () => {
	const doc = fixture();
	const a = doc.agents[0];
	a.notes[0].pin.replies.push({ text: legacyPause, from_agent: true });
	const run = startRun(doc, a.id, 0, false);
	expect(prompt(run)).toContain("partially completed");
	const answer = await step(run, message("Reviewed."));
	expect(answer.draft.agents[0].notes[0].pin.replies).toEqual([
		{ text: "Reviewed.", from_agent: true },
	]);
	expect(() => startRun(answer.draft, a.id, 0, false)).toThrow(
		"Already answered",
	);
});
test("invalid tool arguments and rejected edits are displayed without raw inputs", async () => {
	const doc = fixture();
	const events = [];
	const run = await step(
		startRun(doc, doc.agents[0].id, 0, false),
		[
			call("edit_layers", {
				edits: [{ op: "update", id: 9999, name: "secret" }],
			}),
		],
		(e) => events.push(e),
	);
	expect(run.trace[0].status).toBe("failed");
	expect(JSON.stringify(events)).not.toContain("secret");
});
test("agent creates, inspects and revises an ordered deck in the shared engine", async () => {
	const doc = fixture();
	const first = startRun(doc, doc.agents[0].id, 0, false);
	const surface = (name: string) => ({
		name,
		notes: `Introduce ${name}`,
		background: "Paper",
		layers: [
			{
				shape: "text",
				name: "Heading",
				text: name,
				size: 90,
				fill: "Ultramarine",
				bounds: { x: 100, y: 80, w: 1400, h: 200 },
			},
		],
	});
	const run = await step(first, [
		call("design_product", {
			page: 1,
			design: {
				product: "deck",
				name: "Launch",
				background: "Paper",
				layers: [],
				surfaces: [surface("Cover"), surface("Agenda")],
			},
		}),
	]);
	const deck = run.draft.pages[0].children.at(-1);
	expect(deck.collection).toBe("deck");
	const [a, b] = deck.children;
	const next = await step(run, [
		call("edit_surfaces", {
			root: deck.id,
			edits: [
				{ action: "move", id: b.id, index: 0 },
				{ action: "update", id: a.id, skipped: true },
				{ action: "add", after: b.id, template: b.id },
			],
		}),
	]);
	const revised = next.draft.pages[0].children.at(-1);
	expect(revised.children.map((n) => n.name)).toEqual([
		"Agenda",
		"Slide 3",
		"Cover",
	]);
	expect(revised.children[2].surface.skipped).toBe(true);
	expect(revised.children[1].children[0].id).not.toEqual(b.children[0].id);
	const edited = await step(next, [
		call("edit_layers", {
			edits: [{ op: "update", id: b.children[0].id, text: "Schedule" }],
		}),
	]);
	expect(
		edited.draft.pages[0].children.at(-1).children[0].children[0].kind.text,
	).toBe("Schedule");
	expect(
		canvas(edited.draft, { type: "preview", root: deck.id, edge: 1024 }).svg,
	).toContain("Schedule");
});
