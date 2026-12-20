import {
	Check,
	ChevronDown,
	ChevronRight,
	ChevronsDownUp,
	ChevronsUpDown,
	Circle,
	Component as ComponentIcon,
	Diamond,
	Eye,
	EyeOff,
	File,
	Frame,
	Group,
	ImageIcon,
	Lock,
	LockOpen,
	Minus,
	PenTool,
	Plus,
	Search,
	Shapes,
	Square,
	SquareDashed,
	Triangle,
	Type,
	X,
} from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { Artwork } from "./art";
import type { Layer } from "./types";
import { paint } from "./types";
import { IconButton, Section, Segments, useEditor } from "./ui";

const kinds = {
	frame: Frame,
	group: Group,
	page: File,
	instance: Diamond,
	component: ComponentIcon,
	text: Type,
	vector: PenTool,
	rectangle: Square,
	line: Minus,
	ellipse: Circle,
	section: SquareDashed,
	polygon: Triangle,
	image: ImageIcon,
};
export function LayerIcon({
	layer,
	size = 14,
}: {
	layer: Layer;
	size?: number;
}) {
	const Glyph = kinds[layer.kind.type] ?? Shapes;
	return <Glyph size={size} strokeWidth={1.65} aria-hidden="true" />;
}
export function Flags({ layer: n }: { layer: Layer }) {
	const { e } = useEditor();
	return (
		<div className="flags">
			<IconButton
				size={14}
				icon={n.locked ? Lock : LockOpen}
				label={n.locked ? "Unlock layer" : "Lock layer"}
				onClick={() => e.set(n.id, "locked", !n.locked)}
			/>
			<IconButton
				size={15}
				icon={n.hidden ? EyeOff : Eye}
				label={n.hidden ? "Show layer" : "Hide layer"}
				onClick={() => e.set(n.id, "hidden", !n.hidden)}
			/>
		</div>
	);
}

function Tree() {
	const { s, e } = useEditor();
	const [expanded, expand] = useState(() => new Set(s.selection));
	const [search, openSearch] = useState(false);
	const [query, filter] = useState("");
	useEffect(() => {
		const reveal = () => openSearch(true);
		window.addEventListener("canvas-find", reveal);
		return () => window.removeEventListener("canvas-find", reveal);
	}, []);
	useEffect(() => {
		expand((old) => {
			const next = new Set(old);
			for (const id of s.selection) {
				let parent = s.index.get(id)?.parent;
				while (parent && parent.id !== s.page) {
					next.add(parent.id);
					parent = s.index.get(parent.id)?.parent;
				}
			}
			return next;
		});
	}, [s.selection, s.index, s.page]);
	const visible = (n: Layer): boolean =>
		!query ||
		n.name.toLowerCase().includes(query.toLowerCase()) ||
		!!n.children?.some(visible);
	function node(n: Layer, depth: number): ReactNode {
		if (!visible(n)) return null;
		const isOpen = expanded.has(n.id) || !!query;
		const folder = !!n.children?.length;
		return (
			<div className="tree-branch" key={n.id}>
				<div
					style={{ paddingLeft: Math.min(8, depth) * 15 }}
					className={`tree-item ${s.selection.includes(n.id) ? "chosen" : ""} ${n.hidden ? "hidden-layer" : ""} ${n.locked ? "locked-layer" : ""}`}
					data-layer={n.id}
				>
					{folder ? (
						<IconButton
							className="branch-marker"
							icon={isOpen ? ChevronDown : ChevronRight}
							size={11}
							label={`${isOpen ? "Collapse" : "Expand"} ${n.name}`}
							onClick={() => {
								const keys = new Set(expanded);
								if (isOpen) keys.delete(n.id);
								else keys.add(n.id);
								expand(keys);
							}}
						/>
					) : (
						<span className="branch-marker" />
					)}
					<button
						type="button"
						className="layer-name"
						draggable
						onDragOver={(ev) => {
							if (n.kind.type === "frame" || n.kind.type === "group")
								ev.preventDefault();
						}}
						onDrop={(ev) => {
							const id = Number(
								ev.dataTransfer.getData("application/x-canvas-layer"),
							);
							if (id && id !== n.id && s.index.has(id)) {
								ev.stopPropagation();
								e.edit({ op: "reparent", id, parent: n.id });
							}
						}}
						onDragStart={(ev) =>
							ev.dataTransfer.setData(
								"application/x-canvas-layer",
								String(n.id),
							)
						}
						aria-pressed={s.selection.includes(n.id)}
						onClick={(ev) => {
							e.select(n.id, ev.shiftKey || ev.metaKey);
							if (s.side) {
								e.ui({ side: undefined });
								if (depth === 0) e.fit(true);
							}
						}}
						onDoubleClick={() => e.dialog({ kind: "layer", id: n.id })}
					>
						<LayerIcon layer={n} />
						<span className={folder ? "bold" : ""}>{n.name}</span>
					</button>
					<Flags layer={n} />
				</div>
				{isOpen &&
					n.children
						?.slice()
						.reverse()
						.map((child) => node(child, depth + 1))}
			</div>
		);
	}
	const entities = [...s.index.values()].filter(
		(i) => i.page === s.page && i.node.children?.length,
	);
	return (
		<div className="layer-scroll">
			<section className="page-list">
				<div className="section-head">
					<h3>Pages</h3>
					<IconButton
						icon={Plus}
						label="Add page"
						onClick={() => {
							e.edit({ op: "add_page" });
							e.ui({ side: undefined });
						}}
					/>
				</div>
				{s.doc.pages.map((page) => (
					<button
						type="button"
						key={page.id}
						aria-pressed={page.id === s.page}
						onClick={() => e.go(page.id)}
						onDoubleClick={() => e.dialog({ kind: "layer", id: page.id })}
					>
						<File size={13} strokeWidth={1.6} />
						<span>{page.name}</span>
						{page.id === s.page && <Check size={14} />}
					</button>
				))}
			</section>
			<section className="layer-list">
				<div className="section-head">
					<h3>Layers</h3>
					<IconButton
						icon={search ? X : Search}
						label={search ? "Close layer search" : "Search layers"}
						size={15}
						onClick={() => {
							openSearch(!search);
							filter("");
						}}
					/>
					<IconButton
						icon={expanded.size ? ChevronsDownUp : ChevronsUpDown}
						label={expanded.size ? "Collapse layers" : "Expand layers"}
						size={16}
						onClick={() =>
							expand(
								expanded.size
									? new Set()
									: new Set(entities.map((i) => i.node.id)),
							)
						}
					/>
				</div>
				{search && (
					<input
						type="search"
						placeholder="Find a layer"
						aria-label="Find a layer"
						value={query}
						onChange={(ev) => filter(ev.target.value)}
					/>
				)}
				{s.currentPage.children
					?.slice()
					.reverse()
					.map((n) => node(n, 0))}
				{!s.currentPage.children?.length && (
					<p className="subtle">Draw a layer or add a product.</p>
				)}
			</section>
		</div>
	);
}
function Asset({ name, source }: { name: string; source: number }) {
	const { e, s } = useEditor();
	const layer = s.index.get(source)?.node;
	if (!layer) return null;
	const { x, y, w, h } = layer.bounds;
	const ink = layer.children?.find((n) => n.fill)?.fill;
	const value = ink ? paint(s.doc, ink) : "";
	const light = value && Number.parseInt(value.slice(1, 3), 16) > 210;
	return (
		<button
			type="button"
			className="resource"
			title={`Place ${name}`}
			onClick={() => e.place(source)}
		>
			<span className={light ? "resource-preview dark" : "resource-preview"}>
				<svg
					width="100%"
					height="100%"
					viewBox={`${x} ${y} ${w} ${h}`}
					aria-hidden="true"
				>
					<Artwork
						node={layer}
						doc={s.doc}
						media={e.media}
						prefix={`preview-${source}`}
						flat
						mediaVersion={s.mediaVersion}
					/>
				</svg>
			</span>
			<span className="resource-name">{name}</span>
			<span className="resource-action">
				<Plus size={15} />
			</span>
		</button>
	);
}
function Assets() {
	const { e, s } = useEditor();
	const masters = new Set(
		s.doc.logos?.flatMap((l) => l.variants.map((v) => v.source)),
	);
	const components = [...s.index.values()]
		.map((i) => i.node)
		.filter((n) => n.kind.type === "component" && !masters.has(n.id));
	return (
		<div className="layer-scroll assets">
			<Section
				title="Brand assets"
				tools={
					<IconButton
						icon={Plus}
						label="Register logo"
						disabled={!s.selection.length}
						onClick={() => e.dialog({ kind: "logo" })}
					/>
				}
			>
				{s.doc.logos?.map((logo) => (
					<div key={logo.id}>
						<h4>{logo.name}</h4>
						{logo.variants.map((v) => (
							<Asset key={v.source} source={v.source} name={v.name} />
						))}
					</div>
				))}
				{!s.doc.logos?.length && (
					<p className="subtle">
						Select artwork and register a logo to reuse it here.
					</p>
				)}
				<button
					type="button"
					disabled={!s.selection.length}
					onClick={() => e.dialog({ kind: "logo" })}
				>
					Create logo variant
				</button>
			</Section>
			<Section title="Components">
				{components.map((layer) => (
					<Asset key={layer.id} source={layer.id} name={layer.name} />
				))}
				<button
					type="button"
					disabled={!s.selection.length}
					onClick={() => e.edit({ op: "wrap", kind: { type: "component" } })}
				>
					Create component
				</button>
			</Section>
			<Section title="Project guide">
				<button type="button" onClick={() => e.dialog({ kind: "guide" })}>
					Edit DESIGN.md
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "swatches" })}>
					Brand colors
				</button>
			</Section>
		</div>
	);
}
export function LayersPanel() {
	const { s, e } = useEditor();
	return (
		<aside className="layers-panel panel" aria-label="Layer explorer">
			<div className="panel-tabs">
				<Segments
					label="Library panel"
					current={s.left}
					set={(left) => e.ui({ left })}
					options={[
						["layers", "Layers"],
						["assets", "Assets"],
					]}
				/>
				<IconButton
					className="phone-only"
					icon={X}
					label="Close layers"
					onClick={() => e.ui({ side: undefined })}
				/>
			</div>
			{s.left === "layers" ? <Tree /> : <Assets />}
		</aside>
	);
}
