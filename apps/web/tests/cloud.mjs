// Live, opt-in integration test. Only two fresh random test accounts are
// touched. Secrets and auth response bodies are deliberately never printed.

import { strict as assert } from "node:assert";
import { spawnSync } from "node:child_process";
import { createHash, randomBytes, randomUUID } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { parseEnv } from "node:util";
import { engine } from "@agent-canvas/runner/canvas";
import sharp from "sharp";
import { closeSockets, roomScenario, watchRun } from "./room.mjs";

const testRoom = process.argv.includes("--socket");
const { neon } = createRequire(
	new URL("../../../packages/db/package.json", import.meta.url),
)("@neondatabase/serverless");

const production = process.argv.includes("--production");
const runDesigner = process.argv.includes("--agent");
const testTrainer = process.argv.includes("--train");
const env = {
	...parseEnv(readFileSync(".env", "utf8")),
	...(existsSync(".env.local")
		? parseEnv(readFileSync(".env.local", "utf8"))
		: {}),
};
const base = production
	? "https://agent-canvas.maxw.app"
	: "http://127.0.0.1:4301";
const invite = production
	? readFileSync("../../.vercel/invite.txt", "utf8").trim()
	: env.CANVAS_INVITE;
const document = JSON.parse(
	readFileSync("../../target/cloud-fixture.json", "utf8"),
);
const accounts = [];
const sql = neon(env.DATABASE_URL);
let stage = "setup";

async function request(
	path,
	method = "GET",
	body = undefined,
	token = undefined,
	extra = {},
) {
	const headers = {
		"Content-Type": "application/json",
		Origin: base,
		...extra,
	};
	if (token) headers.Authorization = `Bearer ${token}`;
	return fetch(base + path, {
		method,
		headers,
		redirect: "error",
		body: typeof body === "string" ? body : JSON.stringify(body),
		signal: AbortSignal.timeout(290000),
	});
}
async function expect(response, status) {
	const r = await response;
	if (r.status !== status) {
		let message;
		try {
			const problem = await r.json();
			message = problem.code ?? problem.error ?? "unexpected response";
		} catch {}
		throw new Error(
			stage +
				" expected " +
				status +
				" but received " +
				r.status +
				" (" +
				String(message ?? "no error code").slice(0, 120) +
				")",
		);
	}
	return r;
}
async function createUser(boundary = false) {
	const account = {
		name: "Canvas API test",
		email: `ac-test-${randomUUID()}@example.com`,
		password: randomBytes(boundary ? 6 : 24).toString("base64url"),
	};
	if (boundary) {
		assert.equal(account.password.length, 8);
		await expect(
			request(
				"/api/auth/sign-up/email",
				"POST",
				{ ...account, password: account.password.slice(1) },
				null,
				{ "x-canvas-invite": invite },
			),
			400,
		);
	}
	const response = await expect(
		request("/api/auth/sign-up/email", "POST", account, null, {
			"x-canvas-invite": invite,
		}),
		200,
	);
	accounts.push(account.email);
	const signed = response.headers.get("set-auth-token");
	if (!signed) throw new Error("Missing signed desktop session");
	await expect(request("/api/projects", "GET", undefined, signed), 200);
	return { token: signed, account };
}
// A separate invocation tests the production iOS client with a disposable
// login. No invite code, database URL or developer session goes to Xcode.
async function testIOS() {
	assert.ok(production, "The iOS client targets production. Use --production.");
	const simulator = process.env.CANVAS_SIMULATOR_ID;
	assert.match(simulator ?? "", /^[0-9a-f-]{36}$/i, "Set CANVAS_SIMULATOR_ID");
	stage = "iOS smoke account";
	const { account } = await createUser(true);
	stage = "iOS cloud tests";
	const run = spawnSync(
		"xcodebuild",
		[
			"-project",
			"apps/ios/AgentCanvas.xcodeproj",
			"-scheme",
			"AgentCanvas",
			"-destination",
			`platform=iOS Simulator,id=${simulator}`,
			"-derivedDataPath",
			"target/ios-xcode",
			"-parallel-testing-enabled",
			"NO",
			"-only-testing:AgentCanvasTests/CloudTests",
			"test",
		],
		{
			cwd: "../..",
			env: {
				HOME: process.env.HOME,
				PATH: process.env.PATH,
				TMPDIR: process.env.TMPDIR,
				USER: process.env.USER,
				TEST_RUNNER_AC_TEST_EMAIL: account.email,
				TEST_RUNNER_AC_TEST_PASSWORD: account.password,
			},
			encoding: "utf8",
			maxBuffer: 16 * 1024 * 1024,
			timeout: 180_000,
		},
	);
	const lines = `${run.stdout}\n${run.stderr}`.split("\n");
	for (const line of lines
		.filter((row) =>
			/error:|issue at|syncTwoViews.*(passed|failed)|timed out waiting/i.test(
				row,
			),
		)
		.slice(-12)) {
		console.log(line.replaceAll(account.password, "[redacted]").slice(0, 320));
	}
	assert.equal(run.status, 0);
	assert.ok(
		lines.some((line) => /syncTwoViews.*passed/i.test(line)),
		"iOS cloud test was skipped",
	);
	console.log(
		"PASS native sign-in, live edits, background disconnect, catch-up and pinned comment sync",
	);
}

async function test() {
	stage = "public surface";
	const home = await expect(request("/"), 200);
	assert.ok((await home.text()).includes("Agent Canvas"));
	await expect(request("/api/projects"), 401);
	await expect(request("/api/internal/canvas", "POST", {}), 404);
	await expect(request("/eve/v1/session", "POST", {}), 404);
	await expect(
		request("/api/auth/sign-up/email", "POST", {
			name: "Refused",
			email: `rejected-${randomUUID()}@example.com`,
			password: randomUUID(),
		}),
		403,
	);
	console.log("PASS guest and invite enforcement");
	stage = "approved invite";
	const a = await createUser(true);
	console.log("PASS 7-character password rejected, 8 accepted");
	const b = await createUser();
	stage = "sign-in";
	const entered = await expect(
		request("/api/auth/sign-in/email", "POST", a.account),
		200,
	);
	const token = entered.headers.get("set-auth-token");
	if (!token) throw new Error("Missing bearer");
	await expect(
		request("/api/projects", "GET", undefined, token.slice(0, -5)),
		401,
	);
	console.log("PASS register, sign in and reject invalid bearer");
	const id = randomUUID();
	const path = `/api/projects/${id}`;
	const save = (baseRevision, name, doc = document) => ({
		baseRevision,
		mutationId: randomUUID(),
		document: { ...doc, name },
	});
	stage = "project create";
	const first = save(0, "Smoke test");
	const head = await (
		await expect(request(path, "PUT", first, token), 200)
	).json();
	assert.equal(head.revision, 1);
	assert.equal(
		(await (await expect(request(path, "PUT", first, token), 200)).json())
			.revision,
		1,
	);
	await expect(request(path, "GET", undefined, b.token), 404);
	await expect(request(path, "PUT", save(1, "Foreign"), b.token), 404);
	await expect(
		request(path, "PUT", save(1, "Unexpected origin"), token, {
			Origin: "https://invalid.example",
		}),
		403,
	);
	const list = await (
		await expect(request("/api/projects", "GET", undefined, b.token), 200)
	).json();
	assert.equal(list.projects.length, 0);
	console.log("PASS owner isolation, origin checks, idempotent create");
	await libraryTest(path, token, b.token);
	if (process.argv.includes("--brand")) await brandTest(token);
	stage = "invalid and concurrent saves";
	await expect(
		request(path, "PUT", save(1, "Broken", { ...document, pages: [] }), token),
		422,
	);
	const race = await Promise.all(
		["alpha", "beta"].map((name) => request(path, "PUT", save(1, name), token)),
	);
	assert.deepEqual(race.map((r) => r.status).sort(), [200, 409]);
	const next = save(2, "Current");
	await expect(request(path, "PUT", next, token), 200);
	assert.equal(
		(await (await expect(request(path, "PUT", next, token), 200)).json())
			.revision,
		3,
	);
	const fetched = await (
		await expect(request(path, "GET", undefined, token), 200)
	).json();
	assert.equal(fetched.document.name, "Current");
	assert.equal(fetched.document.agents[0].notes[0].pin.anchor.layer, 21);
	console.log(
		"PASS Rust validation, revision race, retry, anchored comment round trip",
	);
	stage = "asset ownership";
	const content =
		"iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
	const hash = createHash("sha256").update(content).digest("hex");
	const assetPath = `/api/assets/${hash}`;
	await expect(request(assetPath, "PUT", "AAAA", token), 422);
	const doc = structuredClone(document);
	const node = doc.pages[0].children[0].children[0];
	node.kind = { type: "image", data_uri: `data:image/png;base64,~${hash}` };
	const withImage = save(3, "With image", doc);
	await expect(request(path, "PUT", withImage, token), 422);
	await expect(request(assetPath, "PUT", content, token), 200);
	await expect(request(assetPath, "GET", undefined, b.token), 404);
	assert.equal(
		await (
			await expect(request(assetPath, "GET", undefined, token), 200)
		).text(),
		content,
	);
	await expect(request(path, "PUT", withImage, token), 200);
	console.log("PASS asset integrity, authorization and missing part handling");
	stage = "agent authorization";
	const input = { baseRevision: 4, agentId: document.agents[0].id, note: 0 };
	await expect(request(`${path}/runs`, "POST", input, b.token), 404);
	await expect(
		request(`${path}/runs`, "POST", { ...input, baseRevision: 2 }, token),
		409,
	);

	stage = "independent and overlapping edits";
	const edit = (field, before, after) => ({
		mutationId: randomUUID(),
		baseRevision: 4,
		changes: [
			{
				path: ["pages", { id: 1 }, "children", { id: 20 }, "bounds", field],
				before,
				after,
			},
		],
	});
	const x = edit("x", 0, 12);
	const y = edit("y", 0, 17);
	await expect(request(path, "PATCH", x, b.token), 404);
	await expect(request(`${path}?after=3`, "GET", undefined, b.token), 404);
	stage = "joint field changes";
	const revisions = await Promise.all(
		[x, y].map(
			async (d) =>
				(await (await expect(request(path, "PATCH", d, token), 200)).json())
					.revision,
		),
	);
	assert.deepEqual([...revisions].sort(), [5, 6]);
	stage = "duplicate edit";
	assert.equal(
		(await (await expect(request(path, "PATCH", x, token), 200)).json())
			.revision,
		revisions[0],
	);
	await expect(request(path, "PATCH", edit("x", 0, 21), token), 409);
	const catchup = await (
		await expect(request(`${path}?after=4`, "GET", undefined, token), 200)
	).json();
	assert.deepEqual(
		catchup.entries.map((e) => e.revision),
		[5, 6],
	);
	assert.equal(catchup.entries[0].changes.length, 1);
	stage = "checkpoint reconstruction";
	const historical = await (
		await expect(request(`${path}?revision=6`, "GET", undefined, token), 200)
	).json();
	const live = await (
		await expect(request(path, "GET", undefined, token), 200)
	).json();
	assert.deepEqual(historical.document, live.document);
	assert.equal(live.document.pages[0].children[2].bounds.x, 12);
	assert.equal(live.document.pages[0].children[2].bounds.y, 17);
	assert.equal(live.document.logos[0].variants.length, 3);
	console.log(
		"PASS ordered journal, replay, duplicate ACK, independent edits and same-property conflict",
	);
	stage = "model routing";
	const local = structuredClone(live.document);
	local.agents[0].model = { provider: "chatgpt", model: "subscription" };
	await expect(request(path, "PUT", save(6, "Local model", local), token), 200);
	await expect(
		request(`${path}/runs`, "POST", { ...input, baseRevision: 7 }, token),
		422,
	);
	await expect(
		request(path, "PUT", save(7, "Cloud model", live.document), token),
		200,
	);
	console.log("PASS subscription credentials stay off the hosted runner");
	let revision = 8;
	if (testRoom) {
		stage = "live project room";
		revision = await roomScenario(base, path, token, b.token, revision);
	}
	for (const training of [false, true]) {
		if (training ? !testTrainer : !runDesigner) continue;
		stage = training ? "Workflow trainer" : "Workflow designer";
		const start = {
			...input,
			baseRevision: revision,
			agentId: document.agents[training ? 1 : 0].id,
		};
		const run = await (
			await expect(request(`${path}/runs`, "POST", start, token), 202)
		).json();
		const stream = testRoom
			? watchRun(base, path, token, revision, run.id).catch((e) => e)
			: null;
		const retry = await (
			await expect(request(`${path}/runs`, "POST", start, token), 202)
		).json();
		assert.equal(retry.id, run.id);
		const statusPath = `${path}/runs?id=${run.id}`;
		await expect(request(statusPath, "GET", undefined, b.token), 404);
		let status = run;
		let moves = 0;
		if (!training && status.status === "running") {
			const move = { ...edit("x", 12, 37), baseRevision: revision };
			await expect(request(path, "PATCH", move, token), 200);
			moves = 1;
		}
		const until = Date.now() + 400000;
		let last = -1;
		while (status.status === "running" && Date.now() < until) {
			if (last !== status.step) {
				console.log("Agent checkpoint", status.step, status.phase);
				last = status.step;
			}
			await new Promise((resolve) => setTimeout(resolve, 1200));
			status = await (
				await expect(request(statusPath, "GET", undefined, token), 200)
			).json();
		}
		assert.equal(status.status, "complete");
		if (stream) {
			const err = await stream;
			if (err) throw err;
			await watchRun(base, path, token, revision, run.id);
		}
		revision += 1 + moves;
		const result = await (
			await expect(request(path, "GET", undefined, token), 200)
		).json();
		assert.equal(result.revision, revision);
		const [designer, trainer] = result.document.agents;
		if (training) {
			console.log("Trainer result", trainer.notes[0].answer?.slice(0, 200));
			assert.ok(result.document.rules.length > document.rules.length);
			assert.ok(
				result.document.pages[0].children.length >
					document.pages[0].children.length,
			);
		} else {
			const pin = designer.notes[0].pin;
			const frame = result.document.pages[0].children.find((n) => n.id === 20);
			if (moves) assert.equal(frame.bounds.x, 37);
			const target = frame.children.find((n) => n.id === 21);
			console.log(
				"Designer result",
				target.name,
				pin.replies.at(-1)?.text?.slice(0, 150),
			);
			assert.ok(pin.replies.at(-1)?.from_agent);
			assert.equal(target.name, "Orbit Study");
		}
		console.log(`PASS live ${stage} and atomic revision`);
	}
	if (process.argv.includes("--cache")) await testCache(token);
	if (process.argv.includes("--desktop")) {
		if (!production) throw Error("The native test requires --production");
		stage = "native WebSocket sync";
		const desktop = spawnSync(
			"cargo",
			[
				"test",
				"--locked",
				"--offline",
				"-p",
				"agent-canvas",
				"desktop_live_round_trip",
				"--",
				"--ignored",
				"--nocapture",
			],
			{
				input: token,
				encoding: "utf8",
				timeout: 180000,
				stdio: ["pipe", "inherit", "inherit"],
			},
		);
		assert.equal(desktop.status, 0);
		console.log(
			"PASS desktop create, live edit, replay over HTTPS, 60-second idle cutoff",
		);
	}
	stage = "sign out";
	await expect(request("/api/auth/sign-out", "POST", {}, token), 200);
	await expect(request("/api/projects", "GET", undefined, token), 401);
	console.log("PASS agent authorization and session revocation");
}
try {
	if (process.argv.includes("--ios")) await testIOS();
	else await test();
} catch (e) {
	console.error("FAIL", stage, e.name, e.message?.slice(0, 200));
	process.exitCode = 1;
} finally {
	closeSockets();
	for (const email of accounts) {
		try {
			const rows =
				await sql`delete from "user" where email=${email} and name='Canvas API test' returning id`;
			if (rows.length !== 1) {
				console.error("Test account cleanup mismatch");
				process.exitCode = 1;
			}
		} catch {
			console.error("Test account cleanup failed");
			process.exitCode = 1;
		}
	}
	if (accounts.length) console.log("Test accounts processed", accounts.length);
}
async function libraryTest(path, token, other) {
	stage = "library isolation";
	const shot = `${path}/preview`;
	await expect(request(shot, "GET", undefined, other), 404);
	await expect(request(shot), 401);
	const jpeg = await expect(request(shot, "GET", undefined, token), 200);
	assert.equal(jpeg.headers.get("content-type"), "image/jpeg");
	assert.equal(
		(await sharp(Buffer.from(await jpeg.arrayBuffer())).metadata()).format,
		"jpeg",
	);
	const headers = { "If-None-Match": jpeg.headers.get("etag") };
	await expect(request(shot, "GET", undefined, token, headers), 304);
	await expect(request(shot, "GET", undefined, other, headers), 404);
	const list = async () =>
		(
			await (
				await expect(request("/api/projects", "GET", undefined, token), 200)
			).json()
		).projects;
	assert.equal((await list())[0].openedAt, null);
	const edit = {
		name: "Copy",
		mutationId: randomUUID(),
		baseRevision: 1,
		action: "duplicate",
		target: randomUUID(),
	};
	for (const action of ["open", "rename", "duplicate"]) {
		const data = { ...edit, action };
		if (action === "rename") delete data.target;
		await expect(
			request(path, "POST", action === "open" ? { action } : data, other),
			404,
		);
	}
	stage = "library management";
	await expect(request(path, "POST", edit, token), 200);
	const copy = `/api/projects/${edit.target}`;
	const opened = await (
		await expect(request(path, "POST", { action: "open" }, token), 200)
	).json();
	assert.equal(opened.revision, 1);
	const rename = {
		action: "rename",
		name: "Second project",
		baseRevision: 1,
		mutationId: randomUUID(),
	};
	await expect(request(copy, "POST", rename, token), 200);
	const cards = await list();
	assert.equal(cards.length, 2);
	assert.ok(cards[0].openedAt);
	assert.equal(cards[1].name, rename.name);
	const saved = await (
		await expect(request(copy, "GET", undefined, token), 200)
	).json();
	assert.equal(saved.document.name, rename.name);
	assert.equal(saved.revision, 2);
	await expect(
		request(copy, "POST", { ...rename, mutationId: randomUUID() }, token),
		409,
	);
	await expect(request(copy, "DELETE", { baseRevision: 2 }, other), 404);
	await expect(request(copy, "DELETE", { baseRevision: 1 }, token), 409);
	await expect(request(copy, "DELETE", { baseRevision: 2 }, token), 200);
	await expect(request(copy, "GET", undefined, token), 404);
	assert.equal((await list()).length, 1);
	console.log(
		"PASS private thumbnails and Recents, duplicate, rename, conditional delete",
	);
}

async function testCache(token) {
	assert.ok(production, "The native app uses the production API.");
	stage = "media cache";
	async function attach(bytes, type) {
		const data = bytes.toString("base64");
		const hash = createHash("sha256").update(data).digest("hex");
		await expect(request(`/api/assets/${hash}`, "PUT", data, token), 200);
		return `data:${type};base64,~${hash}`;
	}
	const assets = [];
	for (let i = 0; i < 7; i++) {
		const image = await sharp(randomBytes(640 * 480 * 3), {
			raw: { width: 640, height: 480, channels: 3 },
		})
			.jpeg()
			.toBuffer();
		assets.push({
			name: `Photo ${i}`,
			width: 640,
			height: 480,
			logo: false,
			data_uri: await attach(image, "image/jpeg"),
		});
	}
	assets[0].pdf = await attach(
		readFileSync("tests/fixtures/brand.pdf"),
		"application/pdf",
	);
	const canvas = engine(readFileSync("public/canvas.wasm"));
	const doc = canvas(null, {
		type: "brand",
		name: "Cache test",
		assets,
		brief: "",
	}).document;
	const id = randomUUID();
	await expect(
		request(
			`/api/projects/${id}`,
			"PUT",
			{ baseRevision: 0, mutationId: randomUUID(), document: doc },
			token,
		),
		200,
	);
	const desktop = spawnSync(
		"cargo",
		[
			"test",
			"--offline",
			"--locked",
			"-p",
			"agent-canvas",
			"desktop_live_media_cache",
			"--",
			"--ignored",
			"--nocapture",
		],
		{
			input: `${id}\n${token}`,
			encoding: "utf8",
			timeout: 180000,
			stdio: ["pipe", "inherit", "inherit"],
		},
	);
	assert.equal(desktop.status, 0);
}
async function brandTest(token) {
	stage = "brand import";
	const image = await sharp(
		Buffer.from(
			'<svg xmlns="http://www.w3.org/2000/svg" width="500" height="280"><rect width="500" height="280" fill="#4800d5"/><circle cx="250" cy="140" r="97" fill="#ffcf11"/></svg>',
		),
	)
		.png()
		.toBuffer();
	const bytes = image.toString("base64");
	const hash = createHash("sha256").update(bytes).digest("hex");
	const upload = await request(`/api/assets/${hash}`, "PUT", bytes, token);
	assert.ok(upload.ok, "upload image");
	const withPDF = process.argv.includes("--pdf");
	let pdf;
	if (withPDF) {
		const data = readFileSync("tests/fixtures/brand.pdf").toString("base64");
		const sum = createHash("sha256").update(data).digest("hex");
		assert.ok((await request(`/api/assets/${sum}`, "PUT", data, token)).ok);
		pdf = `data:application/pdf;base64,~${sum}`;
	}
	const canvas = engine(readFileSync("public/canvas.wasm"));
	const doc = canvas(null, {
		type: "brand",
		name: "Onda",
		brief:
			"Describe the shape and its colors for a new designer. Preserve any stated minimum clearance, in pixels. Write in English.",
		assets: [
			{
				name: "Mark",
				width: 500,
				height: 280,
				logo: !pdf,
				pdf,
				data_uri: `data:image/png;base64,~${hash}`,
			},
		],
	}).document;
	const project = `/api/projects/${randomUUID()}`;
	await expect(
		request(
			project,
			"PUT",
			{ baseRevision: 0, mutationId: randomUUID(), document: doc },
			token,
		),
		200,
	);
	const start = { agentId: doc.agents[0].id, note: 0, baseRevision: 1 };
	const path = `${project}/runs`;
	let run = await (
		await expect(request(path, "POST", start, token), 202)
	).json();
	const until = Date.now() + 240000;
	while (run.status === "running" && Date.now() < until) {
		await new Promise((resolve) => setTimeout(resolve, 1400));
		run = await (
			await expect(
				request(`${path}?id=${run.id}`, "GET", undefined, token),
				200,
			)
		).json();
	}
	assert.equal(run.status, "complete");
	const result = await (
		await expect(request(project, "GET", undefined, token), 200)
	).json();
	const trace = result.document.agents[0].notes[0].trace;
	assert.ok(
		trace?.some(
			(call) => call.tool === "write_guide" && call.status === "complete",
		),
	);
	for (const call of trace) {
		assert.deepEqual(Object.keys(call).sort(), [
			"detail",
			"status",
			"title",
			"tool",
		]);
	}
	console.log("PASS saved tool activity without raw arguments or results");
	const guide = result.document.design_md;
	assert.ok(guide.length > 150);
	if (withPDF) {
		assert.match(guide, /37\s*(?:px|pixel)/i);
		assert.equal(result.document.pages[0].children[0].kind.pdf, pdf);
		console.log("PASS native PDF attachment, page two clearance");
	}
	assert.ok(/yellow|gold|amber/i.test(guide), "Saw foreground color");
	assert.ok(/violet|purple|indigo/i.test(guide), "Saw background color");
	assert.ok(/circle|disc|disk|orb|round/i.test(guide), "Saw mark shape");
	assert.ok(result.document.swatches.length > 0);
	console.log(
		"PASS guide describes the uploaded mark's shape and colors",
		guide.length,
		"characters,",
		result.document.swatches.length,
		"swatches",
	);
}
