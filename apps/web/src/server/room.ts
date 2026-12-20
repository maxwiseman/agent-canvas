import {
	safeValidateWebSocketChatTransportRequest,
	type WebSocketChatTransportResponse,
} from "ai";
import type { WebSocket } from "ws";
import { z } from "zod";
import { HttpError, uuid } from "./http";
import { subscribe, type Topic } from "./notifications";
import { after, saveProject } from "./projects";
import { readFrames, recentRuns, runAgent, runStatus } from "./runs";

const revision = z.int().min(0).max(2_147_483_646);
const message = z.discriminatedUnion("type", [
	z.strictObject({ type: z.literal("sync"), after: revision }),
	z.strictObject({ type: z.literal("active") }),
	z.strictObject({
		type: z.literal("edit"),
		baseRevision: revision,
		mutationId: uuid,
		changes: z.array(z.unknown()).max(10000),
		localAgent: z.int().positive().optional(),
	}),
	z.strictObject({ type: z.literal("chat"), frame: z.unknown() }),
]);
type Subscription = { id: string; sequence: number };
type User = () => Promise<string>;

// One project per connection. The shared socket carries AI SDK frames inside
// the chat envelope so the SDK parser never receives unrelated canvas events.
export function projectRoom(
	ws: WebSocket,
	project: string,
	user: string,
	verify: User,
) {
	let closed = false;
	let initialized = false;
	let cursor = 0;
	let renewed = Date.now();
	const subscribed = new Map<string, Subscription>();
	const pending = new Set<Topic>();
	let idle: ReturnType<typeof setTimeout>;
	let chain = Promise.resolve();
	let backlog = 0;
	let scheduled = false;
	let release = () => {};

	function close(code: number) {
		if (closed) return;
		closed = true;
		clearTimeout(idle);
		release();
		subscribed.clear();
		if (ws.readyState === 1) ws.close(code);
	}
	function activity() {
		clearTimeout(idle);
		idle = setTimeout(() => close(1000), 75_000);
	}
	function send(payload: unknown) {
		if (closed || ws.readyState !== 1) return;
		if (ws.bufferedAmount > 2_500_000) {
			close(1013);
			return;
		}
		ws.send(JSON.stringify(payload));
	}
	function chat(frame: WebSocketChatTransportResponse) {
		send({ type: "chat", frame });
	}
	function enqueue(work: () => Promise<void>) {
		if (++backlog > 48) {
			close(1008);
			return;
		}
		chain = chain
			.then(async () => {
				if (closed) return;
				if (Date.now() - renewed >= 15_000) {
					if ((await verify()) !== user) {
						close(1008);
						return;
					}
					renewed = Date.now();
				}
				await work();
			})
			.catch((e) =>
				close(e instanceof HttpError && e.status < 500 ? 1008 : 1011),
			)
			.finally(() => {
				backlog--;
			});
	}

	async function catchUp() {
		while (!closed) {
			const batch = await after(user, project, cursor);
			if (batch.reset) {
				send({ type: "snapshot", head: batch.head });
				cursor = batch.head.revision;
				return;
			}
			const last = batch.entries.at(-1);
			if (last) {
				send({ type: "edits", entries: batch.entries });
				cursor = last.revision;
			}
			if (cursor >= batch.head.revision) {
				send({ type: "synced", head: batch.head });
				return;
			}
		}
	}

	async function replay(requestId: string, sub: Subscription, ended?: string) {
		while (!closed && subscribed.get(requestId) === sub) {
			const items = await readFrames(project, sub.id, sub.sequence);
			for (const row of items) {
				if (row.sequence !== sub.sequence + 1) {
					chat({
						type: "error",
						requestId,
						errorText: "Open the saved chat to continue.",
					});
					subscribed.delete(requestId);
					return;
				}
				chat({
					type: "chunk",
					requestId,
					sequence: row.sequence,
					chunk: JSON.parse(row.data),
				});
				sub.sequence = row.sequence;
			}
			if (items.length < 100) break;
		}
		if (ended && ended !== "running") {
			if (ended === "complete" || ended === "paused")
				chat({ type: "end", requestId });
			else
				chat({
					type: "error",
					requestId,
					errorText:
						ended === "conflict"
							? "A newer edit needs review."
							: "Run paused. Retry to resume.",
				});
			subscribed.delete(requestId);
		}
	}
	async function syncRuns(includeList: boolean) {
		const rows = includeList ? await recentRuns(user, project) : [];
		if (includeList) send({ type: "runs", runs: rows });
		for (const [key, sub] of subscribed) {
			const status = includeList
				? (
						rows.find((r) => r.id === sub.id) ??
						(await runStatus(user, project, sub.id))
					).status
				: undefined;
			await replay(key, sub, status);
		}
	}
	function notify(topic: Topic) {
		if (closed || !initialized) return;
		pending.add(topic);
		if (scheduled) return;
		scheduled = true;
		enqueue(async () => {
			const edits = pending.has("project_change");
			const runs = pending.has("agent_run");
			const chunks = pending.has("agent_frame");
			pending.clear();
			scheduled = false;
			if (edits) await catchUp();
			if (runs || chunks) await syncRuns(runs);
		});
	}
	async function receiveChat(value: unknown) {
		const parsed = await safeValidateWebSocketChatTransportRequest({ value });
		if (!parsed.success) {
			close(1008);
			return;
		}
		const frame = parsed.data;
		const requestId = frame.requestId;
		if (frame.type === "abort") {
			subscribed.delete(requestId);
			return;
		}
		if (requestId.length > 128 || subscribed.size >= 12) {
			close(1008);
			return;
		}
		let run: Awaited<ReturnType<typeof runStatus>>;
		if (frame.type === "send") {
			// The stored note and model are authoritative. Never use credentials,
			// prompts or model choices supplied in the transport headers or metadata.
			if ((await verify()) !== user) {
				close(1008);
				return;
			}
			const params = z
				.strictObject({
					baseRevision: z.int().positive(),
					agentId: z.int().positive(),
					note: z.int().nonnegative(),
				})
				.parse(frame.body);
			run = await runAgent(user, project, params);
			send({ type: "started", requestId, run });
		} else {
			try {
				run = await runStatus(user, project, uuid.parse(frame.id));
			} catch {
				chat({ type: "no-active", requestId });
				return;
			}
			chat({ type: "start", requestId });
		}
		const sub = { id: run.id, sequence: -1 };
		subscribed.set(requestId, sub);
		await replay(requestId, sub, run.status);
	}

	activity();
	ws.on("close", () => close(1000));
	ws.on("error", () => close(1011));
	const watch = subscribe({ project, notify, lost: () => close(1011) });
	release = watch.close;
	void watch.attached.catch(() => close(1011));
	ws.on("message", (data, binary) => {
		if (binary) {
			close(1003);
			return;
		}
		enqueue(async () => {
			let parsed: unknown;
			try {
				parsed = JSON.parse(data.toString());
			} catch {
				close(1008);
				return;
			}
			const incoming = message.safeParse(parsed);
			if (!incoming.success) {
				close(1008);
				return;
			}
			const frame = incoming.data;
			if (frame.type === "sync") {
				await watch.attached;
				initialized = true;
				cursor = frame.after;
				await catchUp();
				await syncRuns(true);
				return;
			}
			if (!initialized) {
				close(1008);
				return;
			}
			if (frame.type === "active") {
				activity();
				return;
			}
			if (frame.type === "chat") {
				await receiveChat(frame.frame);
				return;
			}
			activity();
			if ((await verify()) !== user) {
				close(1008);
				return;
			}
			const { type, localAgent, ...edit } = frame;
			try {
				const head = await saveProject(
					user,
					{ id: project, ...edit },
					localAgent ? `local:${localAgent}` : "user",
				);
				send({ type: "ack", mutationId: frame.mutationId, head });
			} catch (e) {
				if (!(e instanceof HttpError)) throw e;
				send({
					type: "rejected",
					mutationId: frame.mutationId,
					status: e.status,
					error: e.message,
				});
			}
		});
	});
}
