import {
	AlignCenter,
	AlignLeft,
	AlignRight,
	AppWindow,
	ArrowDown,
	ArrowUp,
	BookOpen,
	Check,
	ChevronsUp,
	Copy,
	createLucideIcon,
	ExternalLink,
	FileImage,
	FileText,
	GalleryHorizontalEnd,
	Link2,
	Link2Off,
	type LucideIcon,
	Minus,
	Plus,
	Presentation,
	RectangleVertical,
	Settings2,
	Shirt,
	Smartphone,
	Square,
	Ticket,
	Trash2,
	X,
} from "lucide-react";
import { useState } from "react";
import { Flags, LayerIcon } from "./layers";
import { Checks } from "./rules";
import { Surfaces } from "./surfaces";
import {
	hex,
	type Ink,
	type Layer,
	type Product,
	paint,
	products,
	set,
	type TextStyle,
} from "./types";
import {
	IconButton,
	Numeric,
	Section,
	Segments,
	Select,
	useEditor,
} from "./ui";

// Lucide has no hoodie. This is the same drawing the Mac app uses.
const Hoodie = createLucideIcon("hoodie", [
	[
		"path",
		{
			d: "M7 6C7 0.5 17 0.5 17 6L21 8L22 19L18 20L17 13V21H7V13L6 20L2 19L3 8ZM7 6L12 9L17 6M10 10V13M14 10V13M9 18L10 16H14L15 18",
			key: "body",
		},
	],
]);
const productIcons: Record<Product, LucideIcon> = {
	deck: Presentation,
	carousel: GalleryHorizontalEnd,
	pdf: FileText,
	poster: FileImage,
	social: Square,
	story: RectangleVertical,
	website: AppWindow,
	mobile: Smartphone,
	t_shirt: Shirt,
	hoodie: Hoodie,
	brochure: BookOpen,
	pass: Ticket,
};
export function ProductList() {
	const { e } = useEditor();
	function add(product: Product) {
		if (e.edit({ op: "add_product", product })) {
			e.ui({
				dialog: undefined,
				side: undefined,
				tool: "select",
				agent: undefined,
			});
			e.fit(true);
		}
	}
	return (
		<div className="product-list">
			{products.map(([id, name, w, h]) => {
				const Icon = productIcons[id];
				return (
					<button key={id} type="button" onClick={() => add(id)}>
						<Icon size={16} strokeWidth={1.6} aria-hidden="true" />
						<span>{name}</span>
						<span>
							{w} × {h}
						</span>
					</button>
				);
			})}
		</div>
	);
}
function Color({
	ink,
	onChange,
	label,
}: {
	ink: Ink;
	onChange: (v: Ink) => void;
	label: string;
}) {
	const { s } = useEditor();
	const rgb = paint(s.doc, ink);
	const link =
		"swatch" in ink
			? s.doc.swatches.find((c) => c.id === ink.swatch)
			: undefined;
	const [draft, write] = useState<string>();
	return (
		<div className="paint-field">
			<input
				aria-label={label}
				type="color"
				value={rgb}
				onChange={(ev) =>
					onChange({ rgb: Number.parseInt(ev.target.value.slice(1), 16) })
				}
			/>
			<input
				aria-label={`${label} hex`}
				value={draft ?? (link?.name || rgb.toUpperCase())}
				onFocus={(event) => {
					write(rgb);
					event.target.select();
				}}
				onChange={(event) => write(event.target.value)}
				onBlur={() => {
					const value = draft?.trim().replace(/^#/, "");
					if (
						value &&
						/^[0-9a-f]{6}$/i.test(value) &&
						value.toLowerCase() !== rgb.slice(1)
					)
						onChange({ rgb: Number.parseInt(value, 16) });
					write(undefined);
				}}
				onKeyDown={(event) => {
					if (event.key === "Enter") event.currentTarget.blur();
				}}
			/>
			<label className="link-swatch">
				{link ? (
					<Link2 aria-hidden="true" size={15} />
				) : (
					<Link2Off aria-hidden="true" size={15} />
				)}
				<select
					aria-label={`Link ${label.toLowerCase()} color`}
					value={link?.id ?? ""}
					onChange={(ev) =>
						onChange(
							ev.target.value
								? { swatch: Number(ev.target.value) }
								: { rgb: Number.parseInt(rgb.slice(1), 16) },
						)
					}
				>
					<option value="">Unlinked</option>
					{s.doc.swatches.map((c) => (
						<option key={c.id} value={c.id}>
							{c.name}
						</option>
					))}
				</select>
			</label>
		</div>
	);
}
function BrandColors() {
	const { s, e } = useEditor();
	const ink = s.primary?.fill;
	return (
		<Section
			title="Brand colors"
			tools={
				<IconButton
					icon={Settings2}
					label="Edit brand colors"
					onClick={() => e.dialog({ kind: "swatches" })}
				/>
			}
		>
			{!s.doc.swatches.length && (
				<button type="button" onClick={() => e.dialog({ kind: "swatches" })}>
					<Plus size={14} />
					Add a color
				</button>
			)}
			<div className="swatches" hidden={!s.doc.swatches.length}>
				{s.doc.swatches.map((color) => (
					<button
						type="button"
						key={color.id}
						title={color.name}
						aria-label={`Use ${color.name}`}
						style={{
							backgroundColor: hex(color.rgb),
							color: color.rgb > 0xaaaaaa ? "#141418" : "white",
						}}
						onClick={() => {
							if (!s.selection.length) {
								e.dialog({ kind: "swatches" });
								return;
							}
							e.edit(
								s.selection.map((id) => set(id, "fill", { swatch: color.id })),
							);
						}}
					>
						{ink && "swatch" in ink && ink.swatch === color.id && (
							<Check size={15} />
						)}
					</button>
				))}
			</div>
		</Section>
	);
}
export function ExportPanel() {
	const { e, s } = useEditor();
	const [format, change] = useState("png");
	const [factor, scale] = useState("1");
	const [busy, working] = useState(false);
	return (
		<Section title="Export">
			<div className="pair">
				<Select
					label="Export scale"
					options={[
						["0.5", "0.5×"],
						["1", "1×"],
						["2", "2×"],
						["3", "3×"],
						["4", "4×"],
					]}
					value={factor}
					onChange={scale}
				/>
				<Select
					label="Export format"
					options={[
						["png", "PNG"],
						["jpeg", "JPEG"],
						["webp", "WebP"],
						["svg", "SVG"],
					]}
					value={format}
					onChange={change}
				/>
			</div>
			<button
				type="button"
				disabled={busy}
				onClick={async () => {
					working(true);
					try {
						await e.export(format, Number(factor));
					} finally {
						working(false);
					}
				}}
			>
				{busy
					? "Exporting…"
					: s.selection.length
						? "Export selection"
						: "Export page"}
			</button>
		</Section>
	);
}
function Position({ n }: { n: Layer }) {
	const { e, s } = useEditor();
	const ratio = s.constrain;
	const lock = (locked: boolean) => e.ui({ ratio: { id: n.id, locked } });
	const group = ["frame", "component", "section", "group"].includes(
		n.kind.type,
	);
	return (
		<Section
			title="Position"
			tools={
				<IconButton
					icon={ratio ? Link2 : Link2Off}
					label="Lock aspect ratio"
					active={ratio}
					size={15}
					onClick={() => lock(!ratio)}
				/>
			}
		>
			<div className="pair">
				{(["x", "y", "w", "h"] as const).map((k) => (
					<Numeric
						key={k}
						value={n.bounds[k]}
						label={k.toUpperCase()}
						min={k === "w" || k === "h" ? 0.1 : undefined}
						onCommit={(value) => {
							const bounds = { ...n.bounds, [k]: value };
							if (ratio && k === "w")
								bounds.h = (n.bounds.h * value) / n.bounds.w;
							if (ratio && k === "h")
								bounds.w = (n.bounds.w * value) / n.bounds.h;
							e.apply("set_bounds", {
								id: n.id,
								bounds,
								scale: ratio && (k === "h" || k === "w"),
							});
						}}
					/>
				))}
				<Numeric
					label="Opacity"
					min={0}
					max={100}
					value={n.opacity * 100}
					onCommit={(value) => e.set(n.id, "opacity", value / 100)}
				/>
				<Numeric
					label="Radius"
					min={0}
					value={n.radius}
					onCommit={(value) => e.set(n.id, "radius", value)}
				/>
			</div>
			{group ? (
				<label className="check-row">
					<input
						type="checkbox"
						checked={n.clip}
						onChange={(ev) => e.set(n.id, "clip", ev.target.checked)}
					/>
					Clip content
				</label>
			) : (
				<Numeric
					label="Rotation"
					value={n.rotation}
					onCommit={(value) => e.set(n.id, "rotation", value)}
				/>
			)}
		</Section>
	);
}
function TextProperties({ n }: { n: Layer }) {
	const { e } = useEditor();
	if (n.kind.type !== "text") return null;
	const { type: _, ...t } = n.kind;
	const change = (patch: Partial<TextStyle>) =>
		e.set(n.id, "type", { ...t, ...patch });
	return (
		<Section
			title="Typography"
			tools={
				<IconButton
					icon={FileText}
					label="Edit text"
					onClick={() => e.dialog({ kind: "text", id: n.id })}
				/>
			}
		>
			<button
				type="button"
				className="text-preview"
				onClick={() => e.dialog({ kind: "text", id: n.id })}
			>
				{t.text || "Edit text"}
			</button>
			<Select
				label="Font family"
				value={t.family}
				onChange={(family) => change({ family })}
				options={[
					...new Set([
						t.family,
						"Helvetica Neue",
						"Arial",
						"Georgia",
						"Times New Roman",
						"Courier New",
						"Avenir Next",
						"Verdana",
						"system-ui",
					]),
				].map((name) => [name, name])}
			/>
			<div className="pair">
				<Numeric
					label="Size"
					min={1}
					max={4096}
					value={t.size}
					onCommit={(size) => change({ size })}
				/>
				<Numeric
					label="Weight"
					step={100}
					min={1}
					max={1000}
					value={t.weight}
					onCommit={(weight) => change({ weight: Math.round(weight) })}
				/>
				<Numeric
					label="Line"
					step={0.05}
					min={0.5}
					max={6}
					value={t.line_height}
					onCommit={(line_height) => change({ line_height })}
				/>
				<Numeric
					label="Track"
					step={0.1}
					min={-4096}
					max={4096}
					value={t.tracking}
					onCommit={(tracking) => change({ tracking })}
				/>
			</div>
			<div className="row">
				<IconButton
					icon={AlignLeft}
					label="Left"
					active={t.align === "start"}
					onClick={() => change({ align: "start" })}
				/>
				<IconButton
					icon={AlignCenter}
					label="Center"
					active={t.align === "center"}
					onClick={() => change({ align: "center" })}
				/>
				<IconButton
					icon={AlignRight}
					label="Right"
					active={t.align === "end"}
					onClick={() => change({ align: "end" })}
				/>
				<div className="spacer" />
				<label className="check-row">
					<input
						type="checkbox"
						checked={t.italic}
						onChange={(ev) => change({ italic: ev.target.checked })}
					/>
					Italic
				</label>
			</div>
		</Section>
	);
}
function LayoutSection({ n }: { n: Layer }) {
	const { e } = useEditor();
	if (!["frame", "group", "component", "section"].includes(n.kind.type))
		return null;
	const layout = n.layout;
	return (
		<Section
			title="Auto layout"
			compact={!layout}
			tools={
				<IconButton
					icon={layout ? Minus : Plus}
					label={layout ? "Remove auto layout" : "Add auto layout"}
					onClick={() => e.edit({ op: "auto_layout" })}
				/>
			}
		>
			{layout && (
				<>
					<Segments
						label="Direction"
						options={[
							["row", "Row"],
							["column", "Column"],
							["grid", "Grid"],
						]}
						current={layout.flow}
						set={(flow) => e.set(n.id, "layout", { ...layout, flow })}
					/>
					<div className="pair">
						<Numeric
							label="Gap"
							min={0}
							value={layout.gap}
							onCommit={(gap) => e.set(n.id, "layout", { ...layout, gap })}
						/>
						<Numeric
							label="Padding"
							min={0}
							value={layout.padding}
							onCommit={(padding) =>
								e.set(n.id, "layout", { ...layout, padding })
							}
						/>
						{layout.flow === "grid" && (
							<Numeric
								label="Columns"
								min={1}
								max={64}
								value={layout.columns}
								onCommit={(columns) =>
									e.set(n.id, "layout", {
										...layout,
										columns: Math.round(columns),
									})
								}
							/>
						)}
					</div>
					<Segments
						label="Alignment"
						options={[
							["start", "Start"],
							["center", "Center"],
							["end", "End"],
						]}
						current={layout.align}
						set={(align) => e.set(n.id, "layout", { ...layout, align })}
					/>
					<label className="check-row">
						<input
							type="checkbox"
							checked={layout.hug}
							onChange={(ev) =>
								e.set(n.id, "layout", { ...layout, hug: ev.target.checked })
							}
						/>
						Hug contents
					</label>
				</>
			)}
		</Section>
	);
}
function Appearance({ n }: { n: Layer }) {
	const { e } = useEditor();
	const g = n.gradient;
	const st = n.stroke;
	const d = n.shadow;
	return (
		<>
			{!["image", "instance", "line"].includes(n.kind.type) && (
				<Section
					title="Fill"
					compact={!n.fill}
					tools={
						<IconButton
							icon={n.fill ? Minus : Plus}
							label={n.fill ? "Remove fill" : "Add fill"}
							onClick={() =>
								e.set(n.id, "fill", n.fill ? null : { rgb: 0xdcdde5 })
							}
						/>
					}
				>
					{n.fill && (
						<>
							<Segments
								label="Fill type"
								options={[
									["solid", "Solid"],
									["linear", "Linear"],
									["radial", "Radial"],
								]}
								current={g ? (g.radial ? "radial" : "linear") : "solid"}
								set={(choice) =>
									e.set(
										n.id,
										"gradient",
										choice === "solid"
											? null
											: {
													radial: choice === "radial",
													angle: g?.angle ?? 90,
													end: g?.end ?? { rgb: 0x6488ff },
												},
									)
								}
							/>
							<Color
								ink={n.fill}
								label="Fill"
								onChange={(v) => e.set(n.id, "fill", v)}
							/>
							{g && (
								<Color
									ink={g.end}
									label="Gradient end"
									onChange={(end) => e.set(n.id, "gradient", { ...g, end })}
								/>
							)}
							{g && !g.radial && (
								<Numeric
									label="Angle"
									value={g.angle}
									onCommit={(angle) => e.set(n.id, "gradient", { ...g, angle })}
								/>
							)}
						</>
					)}
				</Section>
			)}
			<Section
				title="Stroke"
				compact={!st}
				tools={
					<IconButton
						icon={st ? Minus : Plus}
						label={st ? "Remove stroke" : "Add stroke"}
						onClick={() =>
							e.set(
								n.id,
								"stroke",
								st ? null : { ink: { rgb: 0x19191d }, width: 2 },
							)
						}
					/>
				}
			>
				{st && (
					<>
						<Color
							ink={st.ink}
							label="Stroke"
							onChange={(ink) => e.set(n.id, "stroke", { ...st, ink })}
						/>
						<Numeric
							label="Width"
							value={st.width}
							min={0.01}
							max={10000}
							onCommit={(width) => e.set(n.id, "stroke", { ...st, width })}
						/>
					</>
				)}
			</Section>
			<Section
				title="Drop shadow"
				compact={!d}
				tools={
					<IconButton
						icon={d ? Minus : Plus}
						label={d ? "Remove shadow" : "Add shadow"}
						onClick={() =>
							e.set(
								n.id,
								"shadow",
								d
									? null
									: {
											ink: { rgb: 0 },
											blur: 12,
											opacity: 0.2,
											offset: { x: 0, y: 4 },
										},
							)
						}
					/>
				}
			>
				{d && (
					<>
						<Color
							ink={d.ink}
							label="Shadow"
							onChange={(ink) => e.set(n.id, "shadow", { ...d, ink })}
						/>
						<div className="pair">
							<Numeric
								label="X"
								title="Shadow X"
								value={d.offset.x}
								onCommit={(x) =>
									e.set(n.id, "shadow", { ...d, offset: { ...d.offset, x } })
								}
							/>
							<Numeric
								label="Y"
								title="Shadow Y"
								value={d.offset.y}
								onCommit={(y) =>
									e.set(n.id, "shadow", { ...d, offset: { ...d.offset, y } })
								}
							/>
							<Numeric
								label="Blur"
								min={0}
								max={1000}
								value={d.blur}
								onCommit={(blur) => e.set(n.id, "shadow", { ...d, blur })}
							/>
							<Numeric
								label="Opacity"
								title="Shadow opacity"
								min={0}
								max={100}
								value={d.opacity * 100}
								onCommit={(opacity) =>
									e.set(n.id, "shadow", { ...d, opacity: opacity / 100 })
								}
							/>
						</div>
					</>
				)}
			</Section>
		</>
	);
}

function Instance({ n }: { n: Layer }) {
	const { s, e } = useEditor();
	if (n.kind.type !== "instance") return null;
	const source = n.kind.source;
	const logo = s.doc.logos?.find((l) =>
		l.variants.some((v) => v.source === source),
	);
	return (
		<Section
			title={logo ? logo.name : "Component"}
			tools={
				<IconButton
					icon={ExternalLink}
					label="Show source"
					onClick={() => e.focus(source)}
				/>
			}
		>
			{logo && (
				<Select
					label="Logo variant"
					options={logo.variants.map((v) => [String(v.source), v.name])}
					value={String(source)}
					onChange={(id) =>
						e.edit({ op: "switch_logo", id: n.id, source: Number(id) })
					}
				/>
			)}
			<button type="button" onClick={() => e.edit({ op: "detach", id: n.id })}>
				Detach instance
			</button>
		</Section>
	);
}
function Arrange() {
	const { e, s } = useEditor();
	return (
		<Section title="Arrange">
			{s.selection.length > 1 && (
				<>
					<div className="row">
						{(["start", "center", "end"] as const).map((alignment, i) => (
							<IconButton
								key={alignment}
								icon={[AlignLeft, AlignCenter, AlignRight][i]}
								label={`Align ${alignment}`}
								onClick={() =>
									e.edit({ op: "align", horizontal: true, alignment })
								}
							/>
						))}
						<button
							type="button"
							onClick={() => e.edit({ op: "distribute", horizontal: true })}
						>
							Distribute
						</button>
					</div>
					<button
						type="button"
						onClick={() => e.edit({ op: "wrap", kind: { type: "group" } })}
					>
						Group selection
					</button>
				</>
			)}
			<div className="row">
				<IconButton
					icon={ChevronsUp}
					label="Bring to front"
					onClick={() => e.edit({ op: "order", direction: "front" })}
				/>
				<IconButton
					icon={ArrowUp}
					label="Bring forward"
					onClick={() => e.edit({ op: "order", direction: "forward" })}
				/>
				<IconButton
					icon={ArrowDown}
					label="Send backward"
					onClick={() => e.edit({ op: "order", direction: "backward" })}
				/>
				<div className="spacer" />
				<IconButton
					icon={Copy}
					label="Duplicate"
					onClick={() => e.edit({ op: "duplicate" })}
				/>
				<IconButton
					icon={Trash2}
					label="Delete selection"
					onClick={() => e.edit({ op: "delete" })}
				/>
			</div>
			{s.primary?.kind.type === "group" && (
				<button type="button" onClick={() => e.edit({ op: "ungroup" })}>
					Ungroup
				</button>
			)}
			<button type="button" onClick={() => e.dialog({ kind: "logo" })}>
				Create logo variant
			</button>
		</Section>
	);
}
function Design() {
	const { e, s } = useEditor();
	const n = s.selection.length === 1 ? s.primary : undefined;
	return (
		<>
			{n ? (
				<>
					<Surfaces selection={n} />
					<div className="current-layer">
						<button
							type="button"
							title="Rename layer"
							onClick={() => e.dialog({ kind: "layer", id: n.id })}
						>
							<LayerIcon layer={n} size={16} />
							<span>{n.name}</span>
						</button>
						<Flags layer={n} />
					</div>
				</>
			) : s.selection.length ? (
				<Section title={`${s.selection.length} layers`} />
			) : (
				<>
					<Section
						title="Add product"
						tools={
							<IconButton
								icon={Plus}
								label="Choose product"
								onClick={() => e.dialog({ kind: "products" })}
							/>
						}
					>
						<ProductList />
					</Section>
					<Section title="Canvas">
						<label className="check-row">
							<input
								type="checkbox"
								checked={s.grid}
								onChange={(ev) => e.ui({ grid: ev.target.checked })}
							/>
							Dot grid
						</label>
						<label className="check-row">
							<input
								type="checkbox"
								checked={s.showPins}
								onChange={(ev) => e.ui({ showPins: ev.target.checked })}
							/>
							Show comments
						</label>
					</Section>
				</>
			)}
			{n && (
				<fieldset disabled={s.index.get(n.id)?.locked} key={n.id}>
					<Position n={n} />
					<Instance n={n} />
					<TextProperties n={n} />
					<LayoutSection n={n} />
					<Appearance n={n} />
				</fieldset>
			)}
			<BrandColors />
			<ExportPanel />
			{!!s.selection.length && <Arrange />}
		</>
	);
}
export function Inspector() {
	const { s, e } = useEditor();
	return (
		<aside className="inspector panel" aria-label="Inspector">
			<div className="panel-tabs">
				<Segments
					label="Inspector panel"
					current={s.right}
					set={(right) => e.ui({ right })}
					options={[
						["design", "Design"],
						["checks", "Checks"],
					]}
				/>
				<IconButton
					className="phone-only"
					icon={X}
					label="Close design panel"
					onClick={() => e.ui({ side: undefined })}
				/>
			</div>
			<div className="inspector-scroll" key={s.right}>
				{s.right === "design" ? <Design /> : <Checks />}
			</div>
		</aside>
	);
}
