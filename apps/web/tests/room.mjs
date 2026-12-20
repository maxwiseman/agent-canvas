import { strict as assert } from "node:assert";
import { WebSocket } from "ws";

// Only synthetic accounts and data. Never log a handshake or the project body.
const sockets = new Set();
export function closeSockets() {
	for (const ws of sockets) ws.terminate();
	sockets.clear();
}

export async function connect(base, path, token, after, fail = false) {
	const ws = new WebSocket(`${base.replace(/^http/, "ws") + path}/room`, {
		origin: base,
		headers: { Authorization: `Bearer ${token}` },
		handshakeTimeout: 12_000,
	});
	sockets.add(ws);
	const incoming = [];
	const pending = new Set();
	function dispatch() {
		for (const request of pending) {
			const i = incoming.findIndex(request.test);
			if (i < 0) continue;
			pending.delete(request);
			clearTimeout(request.timer);
			request.resolve(incoming.splice(i, 1)[0]);
		}
	}
	ws.on("message", (payload) => {
		incoming.push(JSON.parse(payload.toString()));
		dispatch();
	});
	ws.on("close", (code) => {
		sockets.delete(ws);
		for (const p of pending) {
			clearTimeout(p.timer);
			p.reject(new Error(`Socket closed ${code} awaiting ${p.label}`));
		}
		pending.clear();
	});
	const result = await new Promise((resolve) => {
		ws.on("error", (e) =>
			resolve(
				Number(e.message.match(/response: (\d+)/)?.[1]) || "handshake error",
			),
		);
		ws.once("open", () => resolve("open"));
	});
	if (fail) {
		assert.notEqual(result, "open", "Unauthorized connection accepted");
		return;
	}
	assert.equal(result, "open", `Upgrade failed (${result})`);
	const send = (data) => ws.send(JSON.stringify(data));
	function take(label, test = (m) => m.type === label, timeout = 16_000) {
		if (ws.readyState !== 1) throw Error(`Closed before ${label}`);
		return new Promise((resolve, reject) => {
			const entry = {
				test,
				resolve,
				reject,
				label,
				timer: setTimeout(() => {
					pending.delete(entry);
					reject(
						Error(
							"No " +
								label +
								" frame. Received " +
								incoming
									.map((f) => f.type)
									.slice(-10)
									.join(" "),
						),
					);
				}, timeout),
			};
			pending.add(entry);
			dispatch();
		});
	}
	send({ type: "sync", after });
	return { send, take, close: () => ws.close() };
}

export async function roomScenario(base, path, a, b, revision) {
	await connect(base, path, b, revision, true);
	const first = await connect(base, path, a, revision);
	const second = await connect(base, path, a, revision);
	for (const s of [first, second]) {
		assert.equal((await s.take("synced")).head.revision, revision);
		await s.take("runs");
	}
	const edit = {
		type: "edit",
		mutationId: crypto.randomUUID(),
		baseRevision: revision,
		changes: [{ path: ["name"], before: "Cloud model", after: "Live room" }],
	};
	first.send(edit);
	const ack = await first.take("ack");
	assert.equal(ack.head.revision, revision + 1);
	assert.equal(ack.mutationId, edit.mutationId);
	const data = await second.take("edits");
	assert.equal(data.entries[0].mutationId, edit.mutationId);
	assert.equal(data.entries[0].changes[0].after, "Live room");
	first.send(edit);
	assert.equal((await first.take("ack")).head.revision, revision + 1);
	second.close();
	const replay = await connect(base, path, a, revision);
	assert.equal((await replay.take("edits")).entries[0].revision, revision + 1);
	assert.equal((await replay.take("synced")).head.revision, revision + 1);
	replay.close();
	first.close();
	console.log(
		"PASS authenticated WebSocket, broadcast, owner isolation, deduplication and catch-up",
	);
	return revision + 1;
}

export async function watchRun(base, path, token, revision, id) {
	const room = await connect(base, path, token, revision);
	await room.take("synced");
	const requestId = crypto.randomUUID();
	room.send({
		type: "chat",
		frame: { type: "resume", id, requestId, body: {}, headers: {} },
	});
	const get = async () => {
		const msg = await room.take(
			"chat",
			(m) => m.type === "chat" && m.frame.requestId === requestId,
			65000,
		);
		return msg.frame;
	};
	assert.equal((await get()).type, "start");
	let sequence = 0;
	let text = "";
	while (true) {
		const frame = await get();
		if (frame.type === "end") break;
		assert.equal(frame.type, "chunk");
		assert.equal(frame.sequence, sequence++);
		if (frame.chunk.type === "text-delta") text += frame.chunk.delta;
		assert.ok(
			["data-activity", "text-start", "text-delta", "text-end"].includes(
				frame.chunk.type,
			),
		);
	}
	room.close();
	assert.ok(sequence > 0);
	console.log(
		"PASS AI SDK replay",
		sequence,
		"chunks",
		text.length,
		"visible characters",
	);
}
