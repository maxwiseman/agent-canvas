import type { ToolActivity } from "@agent-canvas/runner/canvas";
import { action, type Mood } from "./activity";
import { diff, merge, patch } from "./engine";
import { api, Problem } from "./io";
import type { CanvasDoc, Change, Engine, Head, Remote, Run } from "./types";

export type RoomOwner = {
	doc: CanvasDoc;
	engine: Engine;
	notify: () => void;
	receive: (next: CanvasDoc) => void;
};
type Upload = {
	document: CanvasDoc;
	body: {
		baseRevision: number;
		mutationId: string;
		changes?: Change[];
		document?: CanvasDoc;
	};
};
type Entry = {
	revision: number;
	changes: Change[];
	actor: string;
	mutationId: string;
};
type Chunk = {
	type: string;
	delta?: string;
	data?: {
		reset?: boolean;
		tool?: string;
		phase?: string;
		traceLength?: number;
		item?: ToolActivity;
		index?: number;
	};
};
type Frame =
	| { type: "ack"; mutationId: string; head: Head }
	| { type: "rejected"; mutationId: string; status: number; error: string }
	| { type: "snapshot" | "synced"; head: Head }
	| { type: "edits"; entries: Entry[] }
	| { type: "runs"; runs: Run[] }
	| {
			type: "chat";
			frame: {
				requestId: string;
				type: string;
				sequence?: number;
				chunk?: Chunk;
			};
	  };

export class StreamText {
	next = 0;
	text = "";
	label = "";
	trace: ToolActivity[] = [];
	mood?: Mood;
	accept(sequence: number, chunk: Chunk) {
		if (sequence < this.next) return;
		this.next = sequence + 1;
		if (chunk.type === "text-delta" && this.text.length < 32_768) {
			this.text += chunk.delta ?? "";
			this.mood = "reply";
		}
		if (chunk.type === "data-activity") {
			if (chunk.data?.reset) {
				this.text = "";
				this.trace = this.trace.slice(0, chunk.data.traceLength ?? 0);
			}
			const { index, item } = chunk.data ?? {};
			if (
				item &&
				index !== undefined &&
				index >= 0 &&
				index <= this.trace.length &&
				index < 128
			) {
				const copy = this.trace.slice();
				copy[index] = item;
				this.trace = copy;
			}
			[this.mood, this.label] = action(chunk.data?.tool, chunk.data?.phase);
		}
	}
}
export const idleMs = 60_000;
const localEvents = [
	"pointerdown",
	"pointermove",
	"keydown",
	"wheel",
	"touchstart",
	"input",
] as const;

// All cloud mutations are serialized against the acknowledged snapshot.
// In-flight newer local edits stay in the editor and form the following patch.
export class Room {
	private base: CanvasDoc;
	private socket?: WebSocket;
	private synced = false;
	private closed = true;
	private saveTimer?: number;
	private idleTimer?: number;
	private retryTimer?: number;
	private pollTimer?: number;
	private attempts = 0;
	private lastInput = 0;
	private lastHeartbeat = 0;
	private active = false;
	private pending?: Upload;
	private saving?: Promise<void>;
	private refresh?: Promise<void>;
	private wantSnapshot = false;
	private queued: Entry[] = [];
	private subscriptions = new Set<string>();
	private receipt?: {
		key: string;
		resolve: (value: Head | undefined) => void;
		reject: (error: Error) => void;
	};
	private feed = new Map<string, StreamText>();
	private queuedPrompts = new Set<string>();
	private failures = 0;
	private started = new Map<string, number>();
	readonly url: string;
	revision: number;
	runs: Run[] = [];
	error = "";
	conflict = false;
	constructor(
		private owner: RoomOwner,
		data: Remote,
	) {
		this.base = data.document;
		this.revision = data.revision;
		this.url = `/api/projects/${data.id}`;
	}
	get dirty() {
		return !!this.pending || this.owner.doc !== this.base;
	}
	get connected() {
		return this.synced;
	}
	get status() {
		if (this.conflict) return "Conflict";
		if (this.error) return "Check sync";
		if (this.dirty) return "Saving…";
		return "Saved";
	}

	start() {
		if (!this.closed) return;
		this.closed = false;
		for (const event of localEvents)
			window.addEventListener(event, this.input, {
				passive: true,
				capture: true,
			});
		window.addEventListener("focus", this.enter);
		window.addEventListener("pageshow", this.enter);
		window.addEventListener("blur", this.leave);
		window.addEventListener("pagehide", this.leave);
		window.addEventListener("online", this.enter);
		window.addEventListener("beforeunload", this.warn);
		document.addEventListener("visibilitychange", this.visibility);
		this.enter();
	}
	stop() {
		this.leave();
		this.closed = true;
		for (const event of localEvents)
			window.removeEventListener(event, this.input, true);
		window.removeEventListener("focus", this.enter);
		window.removeEventListener("pageshow", this.enter);
		window.removeEventListener("blur", this.leave);
		window.removeEventListener("pagehide", this.leave);
		window.removeEventListener("online", this.enter);
		window.removeEventListener("beforeunload", this.warn);
		document.removeEventListener("visibilitychange", this.visibility);
		window.clearTimeout(this.saveTimer);
	}
	private warn = (event: BeforeUnloadEvent) => {
		if (!this.dirty) return;
		event.preventDefault();
		event.returnValue = true;
	};
	private visibility = () => {
		if (document.hidden) this.leave();
		else this.enter();
	};
	private input = () => {
		if (this.closed || document.hidden) return;
		const now = Date.now();
		if (!this.active && !document.hasFocus()) return;
		this.lastInput = now;
		if (!this.active) {
			this.enter();
			return;
		}
		if (this.synced && now - this.lastHeartbeat >= 15_000) {
			this.send({ type: "active" });
			this.lastHeartbeat = now;
		}
	};
	private enter = () => {
		if (this.closed || document.hidden) return;
		this.lastInput = Date.now();
		this.active = true;
		this.checkIdle();
		this.connect();
		if (this.dirty && !this.conflict) this.changed();
	};
	private leave = () => {
		this.active = false;
		window.clearTimeout(this.idleTimer);
		window.clearTimeout(this.retryTimer);
		window.clearTimeout(this.pollTimer);
		this.disconnect();
		if (this.dirty && !this.conflict) this.flush().catch(() => {});
	};
	private checkIdle = () => {
		window.clearTimeout(this.idleTimer);
		const remain = idleMs - (Date.now() - this.lastInput);
		if (remain <= 0) {
			this.leave();
			return;
		}
		this.idleTimer = window.setTimeout(this.checkIdle, remain);
	};
	private disconnect() {
		const old = this.socket;
		this.socket = undefined;
		this.synced = false;
		this.subscriptions.clear();
		this.receipt?.resolve(undefined);
		old?.close();
		this.owner.notify();
	}
	private connect() {
		if (!this.active || this.socket || this.closed || this.conflict) return;
		if (
			location.hostname === "127.0.0.1" ||
			location.hostname === "localhost"
		) {
			this.poll();
			return;
		}
		const url = new URL(`${this.url}/room`, location.href);
		url.protocol = location.protocol === "https:" ? "wss:" : "ws:";
		const socket = new WebSocket(url);
		this.socket = socket;
		socket.onopen = () => {
			if (socket !== this.socket) return;
			this.lastHeartbeat = Date.now();
			this.send({ type: "sync", after: this.revision });
		};
		socket.onmessage = (event) => {
			if (socket !== this.socket) return;
			try {
				this.take(JSON.parse(String(event.data)));
			} catch {
				socket.close(1000);
			}
		};
		socket.onclose = () => {
			if (socket !== this.socket) return;
			this.disconnect();
			if (!this.active || this.closed || this.conflict) return;
			this.attempts = Math.min(this.attempts + 1, 6);
			this.retryTimer = window.setTimeout(
				() => this.connect(),
				Math.min(30000, 500 * 2 ** this.attempts),
			);
			if (this.attempts >= 2) this.poll();
		};
	}
	private send(packet: unknown) {
		if (this.socket?.readyState !== WebSocket.OPEN) return false;
		this.socket.send(JSON.stringify(packet));
		return true;
	}
	private poll() {
		if (this.synced || this.closed || !this.active || this.conflict) return;
		window.clearTimeout(this.pollTimer);
		const ms = this.runs.some((r) => r.status === "running") ? 2500 : 9000;
		this.pollTimer = window.setTimeout(() => this.poll(), ms);
		void Promise.all([
			api<Head>(`${this.url}?head`),
			api<{ runs: Run[] }>(`${this.url}/runs`),
		])
			.then(([head, r]) => {
				if (this.synced || this.closed || !this.active) return;
				if (head.revision > this.revision) this.snapshot();
				this.observe(r.runs);
			})
			.catch((e) => {
				if (e instanceof Problem && e.status === 401) this.problem(e);
			});
	}
	private take(frame: Frame) {
		switch (frame.type) {
			case "ack":
				if (frame.mutationId === this.receipt?.key)
					this.receipt.resolve(frame.head);
				break;
			case "rejected":
				if (frame.mutationId === this.receipt?.key)
					this.receipt.reject(new Problem(frame.error, frame.status));
				break;
			case "synced":
			case "snapshot":
				this.synced = true;
				this.attempts = 0;
				window.clearTimeout(this.pollTimer);
				if (
					frame.head.revision > this.revision &&
					frame.head.revision > (this.queued.at(-1)?.revision ?? 0)
				)
					this.snapshot();
				this.owner.notify();
				break;
			case "edits":
				this.queued.push(...frame.entries);
				this.drain();
				break;
			case "runs":
				this.observe(frame.runs);
				break;
			case "chat": {
				const { requestId, sequence, chunk } = frame.frame;
				if (sequence !== undefined && chunk) {
					this.feed.get(requestId)?.accept(sequence, chunk);
					this.owner.notify();
				}
			}
		}
	}
	private observe(runs: Run[]) {
		this.runs = runs;
		for (const r of runs) {
			if (r.status === "running") {
				if (this.synced && !this.subscriptions.has(r.id)) {
					this.subscriptions.add(r.id);
					if (!this.feed.has(r.id)) this.feed.set(r.id, new StreamText());
					this.send({
						type: "chat",
						frame: {
							type: "resume",
							id: r.id,
							requestId: r.id,
							headers: {},
							body: {},
						},
					});
				}
			} else {
				this.subscriptions.delete(r.id);
				this.feed.delete(r.id);
				if (r.revision && r.revision > this.revision) this.snapshot();
			}
		}
		this.owner.notify();
	}
	private drain() {
		if (this.pending || this.refresh || this.conflict || this.closed) return;
		if (this.wantSnapshot) {
			this.snapshot();
			return;
		}
		let latest = this.base;
		let revision = this.revision;
		try {
			for (const entry of this.queued) {
				if (entry.revision <= revision) continue;
				if (entry.revision !== revision + 1) {
					this.snapshot();
					return;
				}
				latest = patch(this.owner.engine, latest, entry.changes);
				revision = entry.revision;
			}
		} catch {
			this.snapshot();
			return;
		}
		this.queued = [];
		if (revision > this.revision) this.install(latest, revision);
	}
	private install(doc: CanvasDoc, revision: number) {
		try {
			const combined = merge(this.owner.engine, this.base, this.owner.doc, doc);
			this.base = doc;
			this.revision = revision;
			this.failures = 0;
			this.error = "";
			this.owner.receive(combined);
			if (this.dirty) this.changed();
		} catch {
			this.problem(
				new Problem(
					"An edit changed the same property on another device. Save a copy to keep both versions.",
					409,
				),
			);
		}
	}
	private snapshot() {
		this.wantSnapshot = true;
		if (this.pending || this.refresh || this.conflict || this.closed) return;
		this.wantSnapshot = false;
		this.refresh = api<Remote>(this.url)
			.then((data) => {
				if (!this.closed && data.revision >= this.revision)
					this.install(data.document, data.revision);
			})
			.catch((e) => {
				this.wantSnapshot = true;
				this.problem(e);
			})
			.finally(() => {
				this.refresh = undefined;
				if (!this.wantSnapshot) this.drain();
			});
	}
	changed(delay = 420) {
		if (this.closed || this.conflict) return;
		window.clearTimeout(this.saveTimer);
		this.saveTimer = window.setTimeout(() => {
			this.flush().catch(() => {});
		}, delay);
	}
	private problem(e: unknown) {
		this.error = e instanceof Error ? e.message : "Unable to save. Try again.";
		if (
			e instanceof Problem &&
			(e.status === 409 || e.status === 401 || e.status === 404)
		) {
			this.conflict = true;
			this.disconnect();
		} else if (!(e instanceof Problem) || e.status >= 500 || e.status === 429) {
			this.failures = Math.min(this.failures + 1, 5);
			if (this.active) this.changed(Math.min(30000, 1000 * 2 ** this.failures));
		}
		this.owner.notify();
	}
	private async submit(upload: Upload) {
		const { body } = upload;
		if (
			body.changes &&
			this.synced &&
			new Blob([JSON.stringify(body)]).size < 380_000
		) {
			const head = await new Promise<Head | undefined>((resolve, reject) => {
				const delay = window.setTimeout(() => receipt.resolve(undefined), 4500);
				const receipt = {
					key: body.mutationId,
					resolve: (head: Head | undefined) => {
						window.clearTimeout(delay);
						this.receipt = undefined;
						resolve(head);
					},
					reject: (err: Error) => {
						window.clearTimeout(delay);
						this.receipt = undefined;
						reject(err);
					},
				};
				this.receipt = receipt;
				if (!this.send({ type: "edit", ...body })) receipt.resolve(undefined);
			});
			if (head) return head;
		}
		return api<Head>(this.url, body.changes ? "PATCH" : "PUT", body);
	}
	private async commit() {
		if (!this.pending) {
			const document = this.owner.doc;
			const changes = diff(this.owner.engine, this.base, document);
			if (!changes.length) {
				this.base = document;
				this.owner.notify();
				return;
			}
			const full =
				changes.length > 10000 ||
				new Blob([JSON.stringify(changes)]).size > 3_800_000;
			this.pending = {
				document,
				body: {
					baseRevision: this.revision,
					mutationId: crypto.randomUUID(),
					...(full ? { document } : { changes }),
				},
			};
		}
		const sent = this.pending;
		const receipt = await this.submit(sent);
		this.pending = undefined;
		this.revision = receipt.revision;
		this.base = sent.document;
		this.failures = 0;
		this.error = "";
		if (receipt.revision !== sent.body.baseRevision + 1) this.snapshot();
		else this.drain();
		this.owner.notify();
	}

	async flush() {
		if (this.closed) return;
		if (this.saving) return this.saving;
		window.clearTimeout(this.saveTimer);
		const save = async () => {
			do {
				if (this.conflict) throw new Problem(this.error, 409);
				if (this.refresh) await this.refresh;
				if (this.wantSnapshot && !this.pending) {
					this.snapshot();
					if (this.refresh) await this.refresh;
					if (this.wantSnapshot)
						throw new Error("Could not load the latest revision.");
				}
				if (this.conflict) throw new Problem(this.error, 409);
				if (this.dirty) await this.commit();
			} while (!this.closed && (this.dirty || this.refresh));
		};
		this.saving = save()
			.catch((e) => {
				if (e instanceof Problem && [413, 422, 400].includes(e.status))
					this.pending = undefined;
				this.problem(e);
				throw e;
			})
			.finally(() => {
				this.saving = undefined;
			});
		return this.saving;
	}

	display() {
		const messages = new Map<string, ReturnType<Room["message"]>>();
		for (const run of this.runs) {
			const key = `${run.agentId}.${run.note}`;
			if (!messages.has(key))
				messages.set(key, this.message(Number(run.agentId), run.note));
		}
		for (const key of this.queuedPrompts) {
			const [agent, note] = key.split(".").map(Number);
			messages.set(key, this.message(agent, note));
		}
		return {
			revision: this.revision,
			status: this.status,
			dirty: this.dirty,
			connected: this.connected,
			conflict: this.conflict,
			error: this.error,
			messages,
		};
	}
	message(agentId: number, note: number) {
		const r = this.runs.find(
			(r) => r.agentId === String(agentId) && r.note === note,
		);
		const status = this.queuedPrompts.has(`${agentId}.${note}`)
			? "starting"
			: r?.status;
		const live = r && status === "running" ? this.feed.get(r.id) : undefined;
		const progress =
			live?.label ||
			(status === "starting"
				? "Starting…"
				: r?.phase === "trial"
					? "Testing a fresh design…"
					: r?.phase === "trainer"
						? "Reviewing your guide…"
						: "Designing…");
		const mood: Mood =
			status === "starting"
				? "inspect"
				: status === "running"
					? (live?.mood ?? action(undefined, r?.phase)[0])
					: status === "failed" || status === "conflict" || status === "paused"
						? "paused"
						: "idle";
		return { status, progress, reply: live?.text, trace: live?.trace, mood };
	}
	async agent(agentId: number, note: number) {
		const key = `${agentId}.${note}`;
		if (
			this.queuedPrompts.has(key) ||
			this.message(agentId, note).status === "running"
		)
			return;
		const prior = this.runs.find(
			(r) => r.agentId === String(agentId) && r.note === note,
		);
		this.queuedPrompts.add(key);
		this.owner.notify();
		try {
			await this.flush();
			if (this.closed) return;
			const baseRevision =
				prior?.status === "failed"
					? prior.baseRevision
					: (this.started.get(key) ?? this.revision);
			this.started.set(key, baseRevision);
			const run = await api<Run>(`${this.url}/runs`, "POST", {
				baseRevision,
				agentId,
				note,
			});
			this.started.delete(key);
			if (this.closed) return;
			this.observe([run, ...this.runs.filter((r) => r.id !== run.id)]);
			if (!this.synced) this.poll();
		} catch (e) {
			if (e instanceof Problem && e.status === 409) {
				this.started.delete(key);
				this.snapshot();
			}
			throw e;
		} finally {
			this.queuedPrompts.delete(key);
			this.owner.notify();
		}
	}
}
