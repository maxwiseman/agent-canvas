"use client";
import "./editor.css";
import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { readLocal } from "@/library/local";
import { Chat } from "./agents";
import { Dialogs } from "./dialogs";
import { Editor } from "./editor";
import { loadEngine } from "./engine";
import { Header } from "./header";
import { Inspector } from "./inspector";
import { api, Media, openProject } from "./io";
import { LayersPanel } from "./layers";
import { Stage } from "./stage";
import { describe, type Tool } from "./types";
import { IconButton, useEditor, Workspace } from "./ui";

const tools: Record<string, Tool> = {
	v: "select",
	f: "frame",
	r: "rectangle",
	o: "ellipse",
	p: "pen",
	c: "comment",
	h: "hand",
	l: "line",
	t: "text",
};
const more: Record<string, Tool> = { s: "section", l: "arrow", p: "pencil" };
function useShortcuts(e: Editor) {
	useEffect(() => {
		function key(ev: KeyboardEvent) {
			const s = e.snapshot();
			if (ev.defaultPrevented || ev.isComposing || s.dialog || ev.altKey)
				return;
			if (
				ev.target instanceof HTMLElement &&
				(ev.target.matches("input,textarea,select") ||
					ev.target.isContentEditable)
			)
				return;
			if (e.canvasEditing) return;
			const cmd = ev.metaKey || ev.ctrlKey;
			const k = ev.key.toLowerCase();
			const shift = ev.shiftKey;
			const selected = !!s.selection.length;
			if (k === "escape") {
				if (s.error) e.ui({ error: "" });
				else if (s.side) e.ui({ side: undefined });
				else if (e.active) e.openAgent();
				else if (e.canvasCommand) e.canvasCommand("escape");
				else if (s.tool !== "select") e.choose("select");
				else e.select();
			} else if (cmd && k === "s") void e.save();
			else if (s.agent) return;
			else if (cmd) {
				if (k === "z") e.history(shift);
				else if (k === "y") e.history(true);
				else if (k === "f") {
					e.ui({
						sidebar: true,
						left: "layers",
						side: window.innerWidth < 860 ? "layers" : undefined,
					});
					window.requestAnimationFrame(() =>
						window.dispatchEvent(new Event("canvas-find")),
					);
				} else if (k === "d" && selected) e.edit({ op: "duplicate" });
				else if (k === "a")
					e.ui({
						selection:
							e
								.viewPage()
								.children?.filter((n) => !n.hidden && !n.locked)
								.map((n) => n.id) ?? [],
					});
				else if (k === "g" && selected)
					e.edit(
						shift ? { op: "ungroup" } : { op: "wrap", kind: { type: "group" } },
					);
				else if (k === "e" && shift) e.dialog({ kind: "export" });
				else if (k === "r" && selected && !shift)
					e.dialog({ kind: "layer", id: s.selection[s.selection.length - 1] });
				else return;
			} else if (k === "?") e.dialog({ kind: "help" });
			else if (shift && ev.code === "Digit1") e.fit(false);
			else if (shift && ev.code === "Digit2") e.fit(true);
			else if (shift && k === "a" && selected) e.edit({ op: "auto_layout" });
			else if (k === "tab" && !shift && ev.target === document.body)
				e.ui({ sidebar: !s.sidebar, inspector: !s.sidebar });
			else if (
				e.canvasCommand &&
				k === "enter" &&
				!(ev.target instanceof HTMLButtonElement)
			)
				e.canvasCommand("enter");
			else if (e.canvasCommand && (k === "delete" || k === "backspace"))
				e.canvasCommand("delete");
			else if (selected && k.startsWith("arrow")) {
				const by = shift ? 10 : 1;
				e.edit(
					{
						op: "translate",
						by: {
							x: k === "arrowleft" ? -by : k === "arrowright" ? by : 0,
							y: k === "arrowup" ? -by : k === "arrowdown" ? by : 0,
						},
					},
					"nudge",
				);
			} else if ((shift ? more : tools)[k]) e.choose((shift ? more : tools)[k]);
			else return;
			ev.preventDefault();
			// The same Enter must not also insert a newline into a newly focused Rune field.
			if (ev.target instanceof HTMLCanvasElement && ev.target.id === "rune-art")
				ev.stopPropagation();
		}
		window.addEventListener("keydown", key, true);
		return () => window.removeEventListener("keydown", key, true);
	}, [e]);
}
function Shell() {
	const { e, s } = useEditor();
	useShortcuts(e);
	const agent = s.doc.agents?.find((a) => a.id === (s.agent ?? s.floating));
	const left = s.side === "layers" || s.side === "assets";
	const right = s.side === "design" || s.side === "checks";
	useEffect(() => {
		document.title = `${s.doc.name} · Agent Canvas`;
	}, [s.doc.name]);
	return (
		<main className="studio">
			<Header />
			<div className="work-area">
				<div
					className="workspace"
					data-left={s.sidebar}
					data-right={s.inspector}
					data-sheet={left ? "left" : right ? "right" : ""}
					inert={!!s.agent}
				>
					<LayersPanel />
					<Stage />
					<Inspector />
					{s.side && (
						<button
							className="dismiss-sheet phone-only"
							type="button"
							aria-label="Dismiss panel"
							onClick={() => e.ui({ side: undefined })}
						/>
					)}
				</div>
				{agent && <Chat agent={agent} key={agent.id} floating={!!s.floating} />}
			</div>
			{!s.dialog && (s.error || s.notice) && (
				<div className="floating toast" role={s.error ? "alert" : "status"}>
					{s.error || s.notice}
					<IconButton
						icon={X}
						size={14}
						label="Dismiss"
						onClick={() => e.ui({ notice: "", error: "" })}
					/>
				</div>
			)}
			{s.dialog && <Dialogs key={s.dialog.kind} />}
		</main>
	);
}

export default function EditorApp({
	id,
	localId,
}: {
	id?: string;
	localId?: string;
}) {
	const [editor, ready] = useState<Editor>();
	const [error, fail] = useState("");
	useEffect(() => {
		let disposed = false;
		let current: Editor | undefined;
		async function boot() {
			const [engine, project, local] = await Promise.all([
				loadEngine(),
				id ? openProject(id) : undefined,
				localId ? readLocal(localId, true) : undefined,
			]);
			if (disposed) return;
			const media = new Media(false);
			const doc = local
				? engine(await media.compact(local.document), { type: "validate" })
						.document
				: (project?.document ??
					engine(null, { type: "new", sample: true }).document);
			if (disposed) return;
			current = new Editor(
				engine,
				doc,
				project,
				local ? { entry: local.entry, media } : undefined,
			);
			current.start();
			if (id)
				void api(`/api/projects/${id}`, "POST", { action: "open" }).catch(
					() => {},
				);
			if (["#guide", "#guide-paused"].includes(window.location.hash)) {
				const agent = doc.agents?.[0];
				if (agent) current.openAgent(agent.id);
				if (window.location.hash === "#guide-paused")
					current.warn(
						new Error(
							"Your files are saved. The guide may not have started. Retry the request here.",
						),
					);
				window.history.replaceState(
					window.history.state,
					"",
					window.location.pathname,
				);
			}
			ready(current);
		}
		boot().catch((e) => {
			if (!disposed) fail(describe(e));
		});
		return () => {
			disposed = true;
			current?.stop();
		};
	}, [id, localId]);
	if (!editor)
		return (
			<main className="studio loading">
				{error ? (
					<>
						<p className="failure" role="alert">
							{error}
						</p>
						<button type="button" onClick={() => window.location.reload()}>
							Retry
						</button>
						<button type="button" onClick={() => window.location.assign("/")}>
							Go back
						</button>
					</>
				) : (
					<p role="status">Opening canvas…</p>
				)}
			</main>
		);
	return (
		<Workspace value={editor}>
			<Shell />
		</Workspace>
	);
}
