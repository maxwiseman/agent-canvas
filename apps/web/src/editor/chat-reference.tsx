import {
	BookOpen,
	ChevronDown,
	Frame,
	Layers,
	ListChecks,
	File as PageIcon,
	PanelRightClose,
} from "lucide-react";
import { Preview } from "./preview";
import { RuneBoard, useRune } from "./rune-board";
import type { Layer } from "./types";
import { IconButton, useEditor } from "./ui";

function layerOptions(n: Layer, depth: number): React.ReactNode {
	if (n.hidden) return null;
	return [
		<option key={n.id} value={n.id}>
			{"  ".repeat(Math.min(depth, 6))}
			{n.name}
		</option>,
		n.children?.map((k) => layerOptions(k, depth + 1)),
	];
}
export function Reference() {
	const { e, s } = useEditor();
	const target = s.primary ?? s.currentPage;
	const kind = s.primary ? "Layer" : "Page";
	return (
		<div
			className="context-chip"
			title={`Change context · ${kind} · ${target.name}`}
		>
			{s.primary ? (
				<Layers size={14} aria-hidden="true" />
			) : (
				<PageIcon size={14} aria-hidden="true" />
			)}
			<span>{target.name}</span>
			<ChevronDown size={13} aria-hidden="true" />
			<select
				aria-label={`Change context · ${kind} · ${target.name}`}
				value={target.id}
				onChange={(event) => e.setReference(Number(event.target.value))}
			>
				{s.doc.pages.map((page) => (
					<optgroup key={page.id} label={page.name}>
						<option value={page.id}>{`Entire page · ${page.name}`}</option>
						{page.children?.map((n) => layerOptions(n, 1))}
					</optgroup>
				))}
			</select>
		</div>
	);
}

function ReferenceArt({ root }: { root: number }) {
	const { visible, failure, ready, onFailure } = useRune();
	return (
		<span
			style={{
				position: "relative",
				display: "block",
				width: "100%",
				height: "100%",
			}}
		>
			{!failure && (
				<RuneBoard
					reference={root}
					visible={visible}
					ready={ready}
					onFailure={onFailure}
				/>
			)}
			{!visible && <Preview root={root} edge={600} />}
		</span>
	);
}
function resolve(root: Layer, id: number): Layer | undefined {
	if (root.id === id) return root;
	for (const child of root.children ?? []) {
		const node = resolve(child, id);
		if (node) return node;
	}
}
export function ChatSummary({ close }: { close: () => void }) {
	const { s, e } = useEditor();
	const node = s.primary && resolve(s.view.page, s.primary.id);
	const bounds = node?.bounds ?? s.view.bounds;
	const layers = node ? [node] : (s.view.page.children ?? []);
	const flagged = e.checks(s.doc).reduce((n, r) => n + r.issues, 0);
	return (
		<aside className="chat-summary" aria-label="Summary">
			<div className="summary-top">
				<strong>Summary</strong>
				<IconButton
					icon={PanelRightClose}
					label="Close summary"
					onClick={close}
				/>
			</div>
			<h4>Reference</h4>
			<button
				type="button"
				className="reference-art"
				title="Show reference on canvas"
				aria-label="Show reference on canvas"
				onClick={() => e.focus(node?.id ?? s.page)}
			>
				{bounds ? <ReferenceArt root={node?.id ?? s.page} /> : "Empty page"}
			</button>
			<Reference />
			{node ? (
				<div className="subtle">
					{Math.round(node.bounds.w)} × {Math.round(node.bounds.h)}
				</div>
			) : (
				layers
					.filter((n) => n.product && !n.hidden)
					.slice(0, 5)
					.map((n) => (
						<button
							key={n.id}
							type="button"
							className="reference-link"
							onClick={() => e.setReference(n.id)}
						>
							<Frame size={13} /> <span>{n.name}</span>
							<small>
								{Math.round(n.bounds.w)} × {Math.round(n.bounds.h)}
							</small>
						</button>
					))
			)}
			<hr />
			<h4>Brand</h4>
			<button
				type="button"
				className="reference-link"
				onClick={() => e.dialog({ kind: "guide" })}
			>
				<BookOpen size={16} />
				<span>Design guide</span>
			</button>
			<button
				type="button"
				className="reference-link"
				onClick={() =>
					e.ui({
						agent: undefined,
						right: "checks",
						side: window.innerWidth < 860 ? "checks" : undefined,
						inspector: true,
					})
				}
			>
				<ListChecks size={17} />
				<span>Brand rules</span>
				<small>
					{flagged ? `${flagged} flagged` : (s.doc.rules?.length ?? 0)}
				</small>
			</button>
		</aside>
	);
}
