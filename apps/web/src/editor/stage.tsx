import { MessageSquare, Shirt } from "lucide-react";
import {
	type PointerEvent as Pointer,
	useCallback,
	useEffect,
	useLayoutEffect,
	useRef,
	useState,
} from "react";
import { Artwork } from "./art";
import {
	type Camera,
	dist,
	fit,
	focus,
	type Grip,
	grips,
	mid,
	resize,
	type Size,
	screen,
	within,
	world,
} from "./camera";
import { Toolbar } from "./toolbar";
import {
	bounds,
	defaultKind,
	offset,
	type Point,
	type Rect,
	type Tool,
} from "./types";
import { useEditor } from "./ui";

type Drag = {
	pointer: number;
	start: Point;
	origin: Point;
	camera: Camera;
	kind: "pan" | "move" | "draw" | "resize" | "marquee";
	tool: Tool;
	handle?: Grip;
	box?: Rect;
	points: Point[];
	styles: Map<SVGGElement, string>;
	by?: Point;
	area?: Rect;
	scale?: boolean;
};
type Pinch = { center: Point; distance: number; camera: Camera };
type Feedback = { kind: Drag["kind"]; area?: Rect; path?: Point[] };
function reset(d?: Drag) {
	if (!d) return;
	for (const [g, old] of d.styles) g.setAttribute("transform", old);
	d.styles.clear();
}
function snap(value: number, step: number) {
	return Math.round(value / step) * step;
}

export function Stage() {
	const { e, s } = useEditor();
	const el = useRef<HTMLDivElement>(null);
	const image = useRef<HTMLInputElement>(null);
	const drag = useRef<Drag | undefined>(undefined);
	const pinch = useRef<Pinch | undefined>(undefined);
	const touches = useRef(new Map<number, Point>());
	const [camera, set] = useState<Camera>({ x: 0, y: 0, zoom: 1 });
	const current = useRef(camera);
	const [feedback, show] = useState<Feedback>();
	const [space, hold] = useState(false);
	const size = useRef<Size>({ w: 0, h: 0 });
	const update = useCallback((c: Camera) => {
		current.current = c;
		set(c);
	}, []);
	const center = useCallback(
		() => ({ x: size.current.w / 2, y: size.current.h / 2 }),
		[],
	);
	const change = useCallback(
		(z: number) => update(focus(current.current, z, center())),
		[center, update],
	);
	const local = useCallback(
		(event: { clientX: number; clientY: number }): Point => {
			const rect = el.current?.getBoundingClientRect();
			return {
				x: event.clientX - (rect?.left ?? 0),
				y: event.clientY - (rect?.top ?? 0),
			};
		},
		[],
	);
	const abort = useCallback(() => {
		reset(drag.current);
		drag.current = undefined;
		pinch.current = undefined;
		touches.current.clear();
		show(undefined);
	}, []);
	const nextFit = s.fit;
	useLayoutEffect(() => {
		const node = el.current;
		if (!node) return;
		const mode = nextFit.mode;
		const resizeToNode = () => {
			const previous = size.current;
			const mobile = window.innerWidth < 860;
			const next = { w: node.clientWidth, h: node.clientHeight };
			if (!next.w || !next.h) return;
			size.current = next;
			if (previous.w && previous.h) {
				const c = current.current;
				update({
					...c,
					x: c.x + (next.w - previous.w) / 2,
					y: c.y + (next.h - previous.h) / 2,
				});
			} else {
				const showSelection =
					mode === "selection" || (mobile && mode === "initial");
				const area =
					showSelection && nextFit.area
						? nextFit.area
						: e.snapshot().view.bounds;
				update(fit(next, area, mobile));
			}
		};
		size.current = { w: 0, h: 0 };
		resizeToNode();
		const obs = new ResizeObserver(resizeToNode);
		obs.observe(node);
		return () => obs.disconnect();
	}, [e, nextFit, update]);

	useEffect(() => {
		const node = el.current;
		if (!node) return;
		function wheel(ev: WheelEvent) {
			ev.preventDefault();
			const c = current.current;
			if (ev.ctrlKey || ev.metaKey)
				update(focus(c, c.zoom * Math.exp(-ev.deltaY * 0.01), local(ev)));
			else {
				const step = ev.deltaMode === 1 ? 18 : 1;
				update({ ...c, x: c.x - ev.deltaX * step, y: c.y - ev.deltaY * step });
			}
		}
		function zoom(ev: KeyboardEvent) {
			const state = e.snapshot();
			if (
				state.dialog ||
				state.agent ||
				(ev.target instanceof HTMLElement &&
					(ev.target.matches("input,textarea,select") ||
						ev.target.isContentEditable))
			)
				return;
			if (ev.code === "Space" && !(ev.target instanceof HTMLButtonElement)) {
				ev.preventDefault();
				hold(true);
			}
			if (ev.key === "Escape") abort();
			const mod = ev.metaKey || ev.ctrlKey;
			if (
				(mod && ev.shiftKey && ev.key.toLowerCase() === "k") ||
				(!mod && ev.key === "i")
			) {
				ev.preventDefault();
				image.current?.click();
			}
			if (
				ev.key === "0" ||
				ev.key === "=" ||
				ev.key === "+" ||
				ev.key === "-"
			) {
				ev.preventDefault();
				change(
					ev.key === "0"
						? 1
						: current.current.zoom * (ev.key === "-" ? 0.8 : 1.25),
				);
			}
		}
		function release(ev: KeyboardEvent) {
			if (ev.code === "Space") hold(false);
		}
		function blur() {
			hold(false);
			abort();
		}
		node.addEventListener("wheel", wheel, { passive: false });
		window.addEventListener("keydown", zoom);
		window.addEventListener("keyup", release);
		window.addEventListener("blur", blur);
		return () => {
			node.removeEventListener("wheel", wheel);
			window.removeEventListener("keydown", zoom);
			window.removeEventListener("keyup", release);
			window.removeEventListener("blur", blur);
		};
	}, [e, abort, change, update, local]);
	function start(event: Pointer<HTMLDivElement>) {
		if (event.button > 1) return;
		if (document.activeElement instanceof HTMLElement)
			document.activeElement.blur();
		event.currentTarget.setPointerCapture(event.pointerId);
		const c = current.current;
		const point = local(event);
		touches.current.set(event.pointerId, point);
		if (touches.current.size >= 2) {
			reset(drag.current);
			drag.current = undefined;
			show(undefined);
			const [a, b] = touches.current.values();
			pinch.current = {
				center: mid(a, b),
				distance: Math.max(1, dist(a, b)),
				camera: c,
			};
			return;
		}
		const start = world(point, c);
		const tool = s.tool;
		const d: Drag = {
			pointer: event.pointerId,
			start,
			origin: point,
			camera: c,
			kind: "draw",
			tool,
			points: [start],
			styles: new Map(),
		};
		const handle = (event.target as Element).getAttribute(
			"data-handle",
		) as Grip | null;
		if (space || tool === "hand" || event.button === 1) d.kind = "pan";
		else if (handle && e.area) {
			d.kind = "resize";
			d.handle = handle;
			d.box = e.area;
		} else if (tool === "select") {
			const id = e.hit(
				start,
				(event.pointerType === "touch" ? 6 : 2) / c.zoom,
				event.metaKey || event.ctrlKey,
			).id;
			if (id) {
				if (!e.selected.includes(id) || event.shiftKey)
					e.select(id, event.shiftKey);
				if (!e.selected.includes(id)) return;
				d.kind = "move";
				d.box = e.area;
			} else if (event.pointerType === "touch") {
				d.kind = "pan";
			} else {
				d.kind = "marquee";
				if (!event.shiftKey) e.select();
			}
		}
		drag.current = d;
	}
	function move(event: Pointer<HTMLDivElement>) {
		if (!touches.current.has(event.pointerId)) return;
		const point = local(event);
		touches.current.set(event.pointerId, point);
		if (pinch.current) {
			const [a, b] = touches.current.values();
			if (!a || !b) return;
			const p = pinch.current;
			update(
				focus(
					p.camera,
					(p.camera.zoom * dist(a, b)) / p.distance,
					p.center,
					mid(a, b),
				),
			);
			return;
		}
		const d = drag.current;
		if (
			!d ||
			d.pointer !== event.pointerId ||
			(dist(point, d.origin) < (event.pointerType === "touch" ? 5 : 2) && !d.by)
		)
			return;
		const at = world(point, d.camera);
		const by = offset(at, d.start);
		d.by = by;
		d.scale = event.altKey;
		if (d.kind === "pan") {
			const delta = offset(point, d.origin);
			update({ ...d.camera, x: d.camera.x + delta.x, y: d.camera.y + delta.y });
			return;
		}
		if ((d.kind === "resize" || d.kind === "move") && d.box) {
			const b = d.box;
			if (!event.altKey) {
				by.x = Math.round(by.x);
				by.y = Math.round(by.y);
				if (d.kind === "move" && s.grid && event.ctrlKey) {
					by.x = snap(b.x + by.x, 8) - b.x;
					by.y = snap(b.y + by.y, 8) - b.y;
				}
			}
			if (d.kind === "move" && event.shiftKey) {
				if (Math.abs(by.x) > Math.abs(by.y)) by.y = 0;
				else by.x = 0;
			}
			d.area = d.handle
				? resize(b, d.handle, by, event.shiftKey)
				: { ...b, x: b.x + by.x, y: b.y + by.y };
			for (const id of e.selected) {
				const item = s.index.get(id);
				if (!item || item.locked) continue;
				const node = el.current?.querySelector<SVGGElement>(
					`[data-node="${id}"]`,
				);
				if (!node) continue;
				const original =
					d.styles.get(node) ?? node.getAttribute("transform") ?? "";
				d.styles.set(node, original);
				const scale = { x: d.area.w / b.w, y: d.area.h / b.h };
				const origin = offset(item.world, item.node.bounds);
				const x = b.x - origin.x;
				const y = b.y - origin.y;
				node.setAttribute(
					"transform",
					`translate(${d.area.x - origin.x} ${d.area.y - origin.y}) scale(${scale.x} ${scale.y}) translate(${-x} ${-y}) ${original}`,
				);
			}
		} else if (d.kind === "draw" && (d.tool === "pen" || d.tool === "pencil")) {
			if (dist(d.points.at(-1) ?? at, at) > 2 / d.camera.zoom)
				d.points.push(at);
			show({ kind: "draw", path: [...d.points] });
			return;
		} else {
			if (event.shiftKey && d.kind === "draw") {
				const m = Math.max(Math.abs(by.x), Math.abs(by.y));
				at.x = d.start.x + Math.sign(by.x) * m;
				at.y = d.start.y + Math.sign(by.y) * m;
			}
			d.area = bounds(d.start, at);
		}
		show({ kind: d.kind, area: d.area });
	}
	function finish(event: Pointer<HTMLDivElement>) {
		touches.current.delete(event.pointerId);
		if (touches.current.size === 0) pinch.current = undefined;
		const d = drag.current;
		if (!d || event.pointerId !== d.pointer) return;
		drag.current = undefined;
		reset(d);
		show(undefined);
		if (d.kind === "move" && d.by) e.edit({ op: "translate", by: d.by });
		if (d.kind === "resize" && d.area)
			e.edit({ op: "resize", bounds: d.area, scale: d.scale });
		if (d.kind === "marquee" && d.area) {
			const area = d.area;
			const hits =
				s.view.page.children
					?.filter((n) => !n.locked && !n.hidden && within(n.bounds, area))
					.map((n) => n.id) ?? [];
			e.ui({
				selection: [
					...new Set([...(event.shiftKey ? e.selected : []), ...hits]),
				],
			});
		}
		if (d.kind === "pan" && !d.by && d.tool === "select" && !space) e.select();
		if (d.kind !== "draw") return;
		if (d.tool === "comment") {
			e.choose("select");
			e.dialog({ kind: "comment", point: d.start });
			return;
		}
		if (d.tool === "pencil" || d.tool === "pen") {
			if (d.points.length >= 2) {
				e.edit({
					op: "path",
					points: d.points,
					closed:
						d.tool === "pen" &&
						(event.shiftKey ||
							dist(d.points[0], d.points.at(-1) ?? d.start) <
								8 / d.camera.zoom),
				});
			}
		} else {
			const kind = defaultKind(d.tool, (d.by?.x ?? 0) * (d.by?.y ?? 0) < 0);
			const w = d.tool === "frame" ? 360 : d.tool === "text" ? 220 : 140;
			const h = d.tool === "frame" ? 480 : d.tool === "text" ? 62 : 140;
			const r = d.area ?? {
				x: Math.round(d.start.x),
				y: Math.round(d.start.y),
				w,
				h,
			};
			if (d.tool === "text") {
				r.w = Math.max(54, r.w);
				r.h = Math.max(52, r.h);
			}
			const result = e.edit({ op: "draw", kind, bounds: r });
			if (result && d.tool === "text")
				e.dialog({ kind: "text", id: result.selection[0] });
		}
		e.ui({ tool: "select" });
	}
	const area =
		feedback?.kind === "move" || feedback?.kind === "resize"
			? feedback.area
			: s.area;
	const selected = s.selection.length === 1 ? s.primary : undefined;
	const outline = area
		? {
				...screen(area, camera),
				w: area.w * camera.zoom,
				h: area.h * camera.zoom,
			}
		: null;
	const rotation = selected?.rotation ?? 0;
	const drawings =
		feedback?.kind === "draw" || feedback?.kind === "marquee"
			? feedback
			: undefined;
	const dotted = s.grid && camera.zoom > 0.025;
	let spacing = camera.zoom * 64;
	while (spacing < 17) spacing *= 2;
	while (spacing > 44) spacing /= 2;
	const garment = s.view.page.children?.some(
		(n) => n.product === "hoodie" || n.product === "t_shirt",
	);
	return (
		<div
			className="stage"
			style={
				dotted
					? {
							backgroundSize: `${spacing}px ${spacing}px`,
							backgroundPosition: `${camera.x}px ${camera.y}px`,
						}
					: undefined
			}
			data-grid={dotted}
		>
			<div
				className="surface"
				role="application"
				aria-label="Design canvas"
				ref={el}
				data-tool={space ? "hand" : s.tool}
				onPointerDown={start}
				onPointerMove={move}
				onPointerUp={finish}
				onPointerCancel={abort}
				onDoubleClick={(ev) => {
					if (s.tool !== "select") return;
					const pt = world(local(ev), current.current);
					const { id } = e.hit(pt, 2 / current.current.zoom, true);
					if (!id) return;
					e.select(id);
					if (e.primary?.kind.type === "text") e.dialog({ kind: "text", id });
				}}
				onDragOver={(ev) => {
					if (ev.dataTransfer.types.includes("Files")) ev.preventDefault();
				}}
				onDrop={(ev) => {
					ev.preventDefault();
					const file = ev.dataTransfer.files[0];
					if (file) void e.importImage(file, world(local(ev), current.current));
				}}
			>
				<svg
					width="100%"
					height="100%"
					className="canvas-art"
					aria-label={s.view.page.name}
					role="img"
				>
					<g
						transform={`translate(${camera.x} ${camera.y}) scale(${camera.zoom})`}
					>
						{s.view.page.children?.map((node) => (
							<Artwork
								key={node.id}
								node={node}
								prefix={`art-${node.id}`}
								doc={s.doc}
								media={e.media}
								flat={s.flat}
								mediaVersion={s.mediaVersion}
							/>
						))}
						{drawings?.area && (
							<rect
								x={drawings.area.x}
								y={drawings.area.y}
								width={drawings.area.w}
								height={drawings.area.h}
								fill="#007aff19"
								stroke="#007aff"
								strokeWidth={1 / camera.zoom}
							/>
						)}
						{drawings?.path && (
							<polyline
								points={drawings.path.map((p) => `${p.x},${p.y}`).join(" ")}
								stroke="#007aff"
								strokeWidth={2 / camera.zoom}
								fill="none"
							/>
						)}
					</g>
				</svg>
				{outline && (
					<div
						className="selection-outline"
						style={{
							left: outline.x,
							top: outline.y,
							width: outline.w,
							height: outline.h,
							transform: `rotate(${rotation}deg)`,
						}}
					>
						{s.tool === "select" &&
							s.selection.every((id) => !s.index.get(id)?.locked) &&
							grips.map((g) => (
								<div
									className={`grip ${g}`}
									key={g}
									data-handle={g}
									style={{ cursor: `${g}-resize` }}
								/>
							))}
						{area && (
							<span className="dimensions">
								{Math.round(area.w)} × {Math.round(area.h)}
							</span>
						)}
					</div>
				)}
			</div>
			{s.view.page.children
				?.filter(
					(n) =>
						!n.hidden &&
						["frame", "component", "section"].includes(n.kind.type),
				)
				.map((n) => {
					const chosen = s.selection.includes(n.id);
					const b = chosen && selected?.id === n.id && area ? area : n.bounds;
					const p = screen(b, camera);
					if (b.w * camera.zoom < (chosen ? 56 : 145)) return null;
					return (
						<button
							className="frame-label"
							key={n.id}
							type="button"
							aria-pressed={chosen}
							style={{ left: p.x, top: p.y - 25, width: b.w * camera.zoom }}
							onClick={(ev) => e.select(n.id, ev.shiftKey)}
							onDoubleClick={() => e.dialog({ kind: "layer", id: n.id })}
						>
							<span>{n.name}</span>
							{chosen && b.w * camera.zoom > 144 && (
								<span>
									{Math.round(b.w)} × {Math.round(b.h)}
								</span>
							)}
						</button>
					);
				})}
			{s.showPins &&
				s.view.pins
					.filter((p) => !p.resolved)
					.map((pin) => {
						const p = screen(pin.point, camera);
						return (
							<button
								key={pin.id}
								aria-label={`Open comment · ${pin.text}`}
								title={pin.text}
								type="button"
								className="pin"
								style={{ left: p.x, top: p.y }}
								onClick={() =>
									e.dialog({
										kind: "comment",
										thread: pin.id,
										point: pin.point,
									})
								}
							>
								<MessageSquare size={16} />
							</button>
						);
					})}
			{garment && (
				<button
					type="button"
					className="flat-switch floating"
					onClick={() => e.ui({ flat: !s.flat })}
				>
					<Shirt size={16} />
					{s.flat ? "Preview on fabric" : "Flat artwork"}
				</button>
			)}
			<input
				hidden
				type="file"
				ref={image}
				accept="image/png,image/webp,image/jpeg"
				onChange={(event) => {
					const file = event.currentTarget.files?.[0];
					event.currentTarget.value = "";
					if (file) void e.importImage(file, world(center(), camera));
				}}
			/>
			<Toolbar
				zoom={camera.zoom}
				change={change}
				image={() => image.current?.click()}
			/>
		</div>
	);
}
