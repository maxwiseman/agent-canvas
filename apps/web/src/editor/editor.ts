import { LocalSession, type Project } from "@/library/local";
import { merge } from "./engine";
import { api, create, exportArt, Media } from "./io";
import { Room } from "./room";
import {
	apply,
	box,
	type CanvasDoc,
	type Command,
	center,
	clamp,
	describe,
	type Engine,
	layers,
	type Point,
	type Rect,
	type Remote,
	type Report,
	set,
	type Tool,
	type View,
} from "./types";

export type Dialog =
	| {
			kind:
				| "project"
				| "products"
				| "guide"
				| "rule"
				| "logo"
				| "agents"
				| "help"
				| "sync"
				| "swatches"
				| "export"
				| "history"
				| "open"
				| "name";
	  }
	| { kind: "text" | "layer"; id: number }
	| { kind: "comment"; point: Point; thread?: number };
export type Panel = "layers" | "assets" | "design" | "checks";
type Fit = {
	token: number;
	area?: Rect;
	mode: "page" | "initial" | "selection";
};
type Data = {
	doc: CanvasDoc;
	page: number;
	selection: number[];
	index: ReturnType<typeof layers>;
	view: View;
	fit: Fit;
	tool: Tool;
	dialog?: Dialog;
	side?: Panel;
	left: Panel;
	right: Panel;
	sidebar: boolean;
	inspector: boolean;
	grid: boolean;
	showPins: boolean;
	hoverLayer?: number;
	ratio?: { id: number; locked: boolean };
	flat: boolean;
	agent?: number;
	floating?: number;
	tabs: number[];
	error: string;
	notice: string;
	undo: boolean;
	redo: boolean;
	version: number;
	mediaVersion: number;
};
type Entry = {
	before: CanvasDoc;
	after: CanvasDoc;
	oldPage: number;
	page: number;
	was: number[];
	selection: number[];
	time: number;
	group?: string;
};

export class Editor {
	readonly drafts = new Map<number, string>();
	readonly room?: Room;
	readonly local?: LocalSession;
	readonly media: Media;
	readonly engine: Engine;
	private data: Data;
	private back: Entry[] = [];
	private future: Entry[] = [];
	private listeners = new Set<() => void>();
	private messageTimer?: number;
	private recentAgent?: number;
	private reportCache?: { doc: CanvasDoc; reports: Report[] };
	private loading = 0;
	private canceled = false;
	constructor(
		engine: Engine,
		doc: CanvasDoc,
		remote?: Remote,
		local?: { entry: Project; media: Media },
	) {
		this.engine = engine;
		this.media = local?.media ?? new Media(!!remote);
		if (local)
			this.local = new LocalSession(
				local.entry,
				doc,
				engine,
				this.media,
				this.notify,
			);
		const first = doc.pages[0];
		const poster = first.children?.find((n) => n.product === "poster");
		const selection = poster ? [poster.id] : [];
		this.data = {
			doc,
			page: first.id,
			selection,
			index: layers(doc),
			view: this.render(doc, first.id),
			fit: { token: 0, area: poster?.bounds, mode: "initial" },
			tool: "select",
			left: "layers",
			right: "design",
			grid: true,
			showPins: true,
			flat: false,
			sidebar: true,
			inspector: true,
			tabs: doc.agents?.slice(0, 4).map((a) => a.id) ?? [],
			error: "",
			notice: "",
			version: 0,
			mediaVersion: 0,
			undo: false,
			redo: false,
		};
		if (remote) this.room = new Room(this, remote);
	}
	start() {
		this.canceled = false;
		this.refreshMedia();
		this.room?.start();
		this.local?.start();
	}
	stop() {
		this.room?.stop();
		this.local?.stop();
		this.canceled = true;
		window.clearTimeout(this.messageTimer);
	}
	get doc() {
		return this.data.doc;
	}
	get page() {
		return this.data.page;
	}
	get selected() {
		return this.data.selection;
	}
	get active() {
		return this.data.agent ?? this.data.floating;
	}
	get commentRecipient() {
		const agents = this.doc.agents ?? [];
		const recent = agents.find((a) => a.id === this.recentAgent);
		if (recent) return recent.id;
		if (this.active) return this.active;
		// A run may finish late. The base revision orders requests by when they began.
		let latest: number | undefined;
		let revision = -1;
		for (const run of this.room?.runs ?? []) {
			if (run.baseRevision <= revision) continue;
			const agent = agents.find((a) => a.id === Number(run.agentId));
			if (agent?.notes[run.note]) {
				latest = agent.id;
				revision = run.baseRevision;
			}
		}
		return latest ?? agents.at(-1)?.id;
	}
	get primary() {
		return this.data.index.get(this.selected.at(-1) ?? 0)?.node;
	}
	get area() {
		return box(
			this.selected.flatMap((id) => {
				const item = this.data.index.get(id);
				return item ? [item.world] : [];
			}),
		);
	}
	get reports() {
		return this.checks(this.doc);
	}
	checks(doc: CanvasDoc) {
		if (this.reportCache?.doc !== doc)
			this.reportCache = {
				doc,
				reports: this.engine<{ reports: Report[] }>(doc, { type: "lint" })
					.reports,
			};
		return this.reportCache.reports;
	}
	private render(doc: CanvasDoc, page: number) {
		return this.engine<View>(doc, { type: "view", page });
	}
	// Render from one immutable snapshot, including derived geometry and the live
	// room. The editor itself has stable identity across tab and selection changes.
	private state() {
		return {
			...this.data,
			primary: this.primary,
			constrain:
				this.data.selection.length === 1 &&
				this.primary !== undefined &&
				(this.data.ratio?.id === this.primary.id
					? this.data.ratio.locked
					: this.primary.kind.type === "image" ||
						this.primary.kind.type === "instance"),
			area: this.area,
			currentPage: this.viewPage(),
			cloud: this.room?.display(),
			local: this.local
				? { status: this.local.status, error: this.local.error }
				: undefined,
		};
	}
	private cached?: ReturnType<Editor["state"]>;
	snapshot = () => {
		if (!this.cached || this.cached.version !== this.data.version)
			this.cached = this.state();
		return this.cached;
	};
	subscribe = (listener: () => void) => {
		this.listeners.add(listener);
		return () => {
			this.listeners.delete(listener);
		};
	};
	notify = () => this.ui({});
	ui(next: Partial<Data>) {
		this.data = {
			...this.data,
			...next,
			version: this.data.version + 1,
			undo: !!this.back.length,
			redo: !!this.future.length,
		};
		for (const fn of this.listeners) fn();
	}
	dialog(dialog?: Dialog) {
		if (dialog?.kind === "comment" && dialog.thread) {
			const owner = this.doc.agents?.find((a) =>
				a.notes.some((n) => n.pin?.id === dialog.thread),
			);
			if (owner) this.recentAgent = owner.id;
		}
		this.ui({ dialog, error: "" });
	}
	warn = (error: unknown) => this.ui({ error: describe(error), notice: "" });
	notice(message: string) {
		window.clearTimeout(this.messageTimer);
		this.ui({ error: "", notice: message });
		this.messageTimer = window.setTimeout(() => this.ui({ notice: "" }), 2800);
	}
	private refreshMedia() {
		if (
			![...this.data.index.values()].some(
				(x) =>
					x.node.kind.type === "image" &&
					!this.media.image(x.node.kind.data_uri),
			)
		)
			return;
		const key = ++this.loading;
		this.media
			.preload(this.doc)
			.then(() => {
				if (!this.canceled && key === this.loading)
					this.ui({ mediaVersion: key });
			})
			.catch(this.warn);
	}
	private install(doc: CanvasDoc, page: number, selection: number[]) {
		const index = layers(doc);
		const nextPage = doc.pages.some((n) => n.id === page)
			? page
			: doc.pages[0].id;
		const agent = (id?: number) =>
			doc.agents?.some((a) => a.id === id) ? id : undefined;
		this.recentAgent = agent(this.recentAgent);
		this.ui({
			doc,
			index,
			page: nextPage,
			selection: selection.filter(
				(id) => index.get(id)?.page === nextPage && id !== nextPage,
			),
			view: this.render(doc, nextPage),
			tabs: this.data.tabs.filter((id) => agent(id)),
			agent: agent(this.data.agent),
			floating: agent(this.data.floating),
			error: "",
		});
		this.local?.changed(doc);
		this.refreshMedia();
	}
	receive = (doc: CanvasDoc) => {
		const previous = this.page;
		this.install(doc, this.page, this.selected);
		if (previous !== this.page) this.fit(false);
	};
	edit(commands: Command | Command[], group?: string) {
		try {
			const result = this.engine(this.doc, {
				type: "studio",
				page: this.page,
				selection: this.selected,
				commands: Array.isArray(commands) ? commands : [commands],
			});
			const { page, selection } = result.result;
			this.commitCanvas(result.document, page, selection, group);
			return result.result;
		} catch (e) {
			this.warn(e);
		}
	}
	// Rune and inspector edits share history, conflict-aware undo and persistence.
	commitCanvas(
		doc: CanvasDoc,
		page: number,
		selection: number[],
		group?: string,
	) {
		const last = this.back.at(-1);
		const time = Date.now();
		const coalesce =
			group &&
			last &&
			last.group === group &&
			time - last.time < 550 &&
			last.after === this.doc &&
			this.selected.join() === last.selection.join();
		const entry: Entry = {
			before: this.doc,
			after: doc,
			oldPage: this.page,
			page,
			was: this.selected,
			selection,
			time,
			group,
		};
		if (coalesce) {
			entry.before = last.before;
			entry.was = last.was;
			this.back.pop();
		}
		this.back.push(entry);
		if (this.back.length > 80) this.back.shift();
		this.future = [];
		this.install(doc, page, selection);
		if (entry.oldPage !== page) this.fit(false);
		this.room?.changed();
	}
	canvasCommand?: (key: string, value?: number) => void;
	canvasEditing = false;
	history(redo = false) {
		const from = redo ? this.future : this.back;
		const entry = from.at(-1);
		if (!entry) return;
		try {
			const target = redo ? entry.after : entry.before;
			const source = redo ? entry.before : entry.after;
			// Inverse patches retain any independent agent or remote edits.
			const doc =
				source === this.doc
					? target
					: merge(this.engine, source, target, this.doc);
			from.pop();
			(redo ? this.back : this.future).push(entry);
			const page = redo ? entry.page : entry.oldPage;
			const changePage = this.page !== page;
			this.install(doc, page, redo ? entry.selection : entry.was);
			if (changePage) this.fit(false);
			this.room?.changed();
		} catch {
			this.warn(
				new Error(
					"A newer edit changed the same property. Undo would overwrite it.",
				),
			);
		}
	}
	set(id: number, field: string, value: unknown) {
		return this.edit(set(id, field, value), `${id}.${field}`);
	}
	apply(op: string, data: object) {
		return this.edit(apply(op, data));
	}
	hit(point: Point, tolerance: number, deep = false) {
		return this.engine<{ id: number | null; parent: number }>(this.doc, {
			type: "hit",
			page: this.page,
			point,
			tolerance,
			deep,
		});
	}
	select(id?: number, extend = false) {
		if (!id) {
			this.ui({ selection: [] });
			return;
		}
		const entry = this.data.index.get(id);
		if (!entry || entry.page !== this.page || id === this.page) return;
		const previous = this.selected;
		const selection = extend
			? previous.filter((key) => {
					const ancestor = (child: number, parent: number) => {
						let next = this.data.index.get(child)?.parent;
						while (next) {
							if (next.id === parent) return true;
							next = this.data.index.get(next.id)?.parent;
						}
						return false;
					};
					return key !== id && !ancestor(id, key) && !ancestor(key, id);
				})
			: [];
		if (!extend || !previous.includes(id)) selection.push(id);
		this.ui({ selection });
	}
	go(page: number, selection: number[] = []) {
		if (!this.doc.pages.some((p) => p.id === page)) return;
		this.ui({
			page,
			view: this.render(this.doc, page),
			selection,
			tool: "select",
			agent: undefined,
			side: undefined,
			dialog: undefined,
		});
		this.fit(!!selection.length);
	}
	setReference(id: number) {
		const target = this.data.index.get(id);
		if (!target) return;
		const page = target.page;
		this.ui({
			page,
			view: this.page === page ? this.data.view : this.render(this.doc, page),
			selection: page === id ? [] : [id],
			tool: "select",
			side: undefined,
		});
		this.fit(page !== id);
	}
	focus(id: number) {
		const entry = this.data.index.get(id);
		if (!entry) return;
		this.go(entry.page, id === entry.page ? [] : [id]);
	}
	fit(selected: boolean) {
		const area = selected ? this.area : undefined;
		this.ui({
			fit: {
				token: this.data.fit.token + 1,
				area,
				mode: area ? "selection" : "page",
			},
		});
	}
	choose(tool: Tool) {
		this.ui({
			tool,
			agent: undefined,
			side: undefined,
			dialog: undefined,
			showPins: this.data.showPins || tool === "comment",
		});
	}
	newAgent(trainer: boolean) {
		const names = trainer
			? ["Scout", "Echo", "Rae"]
			: ["Pip", "Ivy", "Kit", "Milo", "Otto"];
		const used = new Set(this.doc.agents?.map((a) => a.name));
		const name = names.find((n) => !used.has(n)) ?? `Agent ${used.size + 1}`;
		const result = this.edit({
			op: "agent",
			name,
			trainer,
			avatar: crypto.getRandomValues(new Uint32Array(1))[0],
		});
		if (result?.agent) this.openAgent(result.agent);
		return result?.agent;
	}
	openAgent(id?: number, floating = false) {
		if (id) this.recentAgent = id;
		const tabs =
			id && !this.data.tabs.includes(id)
				? [...this.data.tabs, id]
				: this.data.tabs;
		this.ui({
			tabs,
			agent: floating ? undefined : id,
			floating: floating ? id : undefined,
			dialog: undefined,
			side: undefined,
		});
	}
	closeAgent(id: number) {
		this.ui({
			tabs: this.data.tabs.filter((t) => t !== id),
			agent: this.data.agent === id ? undefined : this.data.agent,
			floating: this.data.floating === id ? undefined : this.data.floating,
		});
	}
	prompt(agent: number, text: string, point?: Point, send = true) {
		if (!text.trim()) return false;
		const result = this.edit({ op: "prompt", agent, text: text.trim(), point });
		if (result?.note === undefined) return false;
		this.recentAgent = agent;
		if (send) this.run(agent, result.note);
		return true;
	}
	run(agent: number, note: number) {
		if (
			this.doc.agents?.find((a) => a.id === agent)?.model.provider === "chatgpt"
		) {
			this.notice("Open this chat on your Mac to use your subscription.");
			return;
		}
		this.room?.agent(agent, note).catch(this.warn);
	}
	place(source: number) {
		const main = this.primary;
		const parent =
			(main && ["frame", "section"].includes(main.kind.type)
				? main
				: this.data.index.get(main?.id ?? 0)?.parent) ?? this.viewPage();
		const area =
			parent.id !== this.page
				? this.data.index.get(parent.id)?.world
				: this.data.view.bounds;
		const c = area ? center(area) : { x: 0, y: 0 };
		const width = Math.min(
			this.data.index.get(source)?.node.bounds.w ?? 200,
			(area?.w ?? 1000) * 0.5,
		);
		if (this.edit({ op: "place", source, parent: parent.id, center: c, width }))
			this.ui({ side: undefined });
	}
	viewPage() {
		return this.doc.pages.find((n) => n.id === this.page) ?? this.doc.pages[0];
	}
	async importImage(file: File, point: Point) {
		try {
			if (file.size > 20 * 1024 * 1024)
				throw new Error("Choose an image under 20 MB.");
			const page = this.page;
			if (
				file.type === "application/pdf" ||
				file.name.toLowerCase().endsWith(".pdf")
			) {
				const { packAsset, readPDF } = await import("@/library/import");
				const asset = await packAsset(this.media, {
					...(await readPDF(file)),
					name: file.name,
					logo: false,
				});
				if (
					!this.canceled &&
					this.page === page &&
					this.edit({ op: "import_pdf", asset })
				) {
					this.choose("select");
					this.fit(true);
				}
				return;
			}
			const bitmap = await createImageBitmap(file);
			const { width, height } = bitmap;
			bitmap.close();
			if (width > 8192 || height > 8192 || width * height > 32_000_000)
				throw new Error(
					"Choose an image under 32 megapixels and 8192 pixels per edge.",
				);
			const uri = await new Promise<string>((resolve, reject) => {
				const r = new FileReader();
				r.onload = () => resolve(String(r.result));
				r.onerror = () => reject(new Error("Could not read this image."));
				r.readAsDataURL(file);
			});
			const data_uri = await this.media.pack(uri);
			if (this.canceled || this.page !== page) return;
			const scale = clamp(500 / Math.max(width, height), 0, 1);
			const w = width * scale;
			const h = height * scale;
			this.edit({
				op: "draw",
				name: file.name,
				kind: { type: "image", data_uri },
				bounds: { x: point.x - w / 2, y: point.y - h / 2, w, h },
			});
			this.choose("select");
		} catch (e) {
			this.warn(e);
		}
	}
	export(format: string, scale: number) {
		return exportArt(
			this.engine,
			this.media,
			this.doc,
			this.page,
			this.selected,
			format,
			scale,
		).catch(this.warn);
	}
	async fork() {
		try {
			let doc = { ...this.doc, name: `${this.doc.name} copy` };
			if (!this.room) {
				const packed = new Media(true);
				doc = await packed.compact(await this.media.unpack(doc));
			}
			const { id } = await create(doc);
			window.location.assign(`/editor/${id}`);
		} catch (e) {
			this.warn(e);
		}
	}
	async restore(id: string, revision: number) {
		try {
			const current = this.doc;
			const version = await api<Remote>(
				`/api/projects/${id}?revision=${revision}`,
			);
			if (current !== this.doc)
				throw new Error("Another change arrived. Try again.");
			const page =
				version.document.pages.find((p) => p.id === this.page)?.id ??
				version.document.pages[0].id;
			const index = layers(version.document);
			const selection = this.selected.filter(
				(id) => index.get(id)?.page === page,
			);
			this.back.push({
				before: current,
				after: version.document,
				page,
				oldPage: this.page,
				was: this.selected,
				selection,
				time: Date.now(),
			});
			this.future = [];
			this.install(version.document, page, selection);
			this.ui({ dialog: undefined });
			this.fit(false);
			this.room?.changed();
		} catch (e) {
			this.warn(e);
		}
	}
	async save() {
		if (this.local) {
			try {
				await this.local.flush();
				this.notice("Saved on this device");
			} catch (error) {
				this.warn(error);
			}
			return;
		}
		if (!this.room) {
			await this.media.download(this.doc).catch(this.warn);
			return;
		}
		try {
			await this.room.flush();
			this.notice("Saved to cloud");
		} catch (e) {
			this.warn(e);
		}
	}
	async exit() {
		try {
			if (this.room) await this.room.flush();
			await this.local?.flush();
		} catch {
			this.dialog({ kind: "sync" });
			return;
		}
		window.location.assign(this.room ? "/dashboard" : "/");
	}
}
