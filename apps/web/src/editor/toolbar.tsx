import {
	ArrowUpRight,
	ChevronDown,
	Circle,
	createLucideIcon,
	Frame,
	Hand,
	ImagePlus,
	Layers,
	type LucideIcon,
	MessageSquare,
	Minus,
	MoveDiagonal,
	Pencil,
	PenTool,
	Plus,
	SlidersHorizontal,
	Square,
	SquareDashed,
	Star,
	Triangle,
	Type,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { HistoryButtons } from "./header";
import type { Tool } from "./types";
import { IconButton, useEditor } from "./ui";

const Pointer = createLucideIcon("MoveTool", [
	[
		"path",
		{
			d: "M3.15 5.7C2.57 3.68 4.06 2.44 5.93 3.3L20.05 9.79C21.86 10.62 21.67 12.78 19.71 13.23L14.82 14.34C14.03 14.52 13.61 14.92 13.3 15.68L11.55 20.03C10.83 21.83 8.82 21.8 8.18 19.97Z",
			fill: "currentColor",
			stroke: "none",
			key: "tip",
		},
	],
]);
const icons: Record<Tool, [LucideIcon, string]> = {
	select: [Pointer, "Move (V)"],
	frame: [Frame, "Frame (F)"],
	section: [SquareDashed, "Section (Shift S)"],
	rectangle: [Square, "Rectangle (R)"],
	ellipse: [Circle, "Ellipse (O)"],
	polygon: [Triangle, "Polygon"],
	star: [Star, "Star"],
	line: [MoveDiagonal, "Line (L)"],
	arrow: [ArrowUpRight, "Arrow (Shift L)"],
	pen: [PenTool, "Pen (P)"],
	pencil: [Pencil, "Pencil (Shift P)"],
	text: [Type, "Text (T)"],
	image: [ImagePlus, "Place image"],
	hand: [Hand, "Hand (H)"],
	comment: [MessageSquare, "Comment (C)"],
};
function ToolGroup({ group }: { group: Tool[] }) {
	const [open, setOpen] = useState(false);
	const el = useRef<HTMLDivElement>(null);
	const { e, s } = useEditor();
	const active = group.includes(s.tool);
	const primary = active ? s.tool : group[0];
	const [Icon, label] = icons[primary];
	useEffect(() => {
		if (!open) return;
		const dismiss = (event: PointerEvent) => {
			if (!el.current?.contains(event.target as Node)) setOpen(false);
		};
		const cancel = (event: KeyboardEvent) => {
			if (event.key === "Escape") setOpen(false);
		};
		window.addEventListener("pointerdown", dismiss, true);
		window.addEventListener("keydown", cancel);
		return () => {
			window.removeEventListener("pointerdown", dismiss, true);
			window.removeEventListener("keydown", cancel);
		};
	}, [open]);
	return (
		<div className="tool-group" ref={el}>
			{open && (
				<div className="tool-list floating">
					{group.map((tool) => {
						const [Glyph, name] = icons[tool];
						return (
							<button
								type="button"
								key={tool}
								onClick={() => {
									e.choose(tool);
									setOpen(false);
								}}
							>
								<Glyph size={16} />
								{name}
							</button>
						);
					})}
					{group.includes("frame") && (
						<button
							type="button"
							onClick={() => {
								e.dialog({ kind: "products" });
								setOpen(false);
							}}
						>
							<Layers size={16} />
							Add product
						</button>
					)}
				</div>
			)}
			<IconButton
				icon={Icon}
				label={label}
				active={active}
				onClick={() => {
					e.choose(primary);
					setOpen(false);
				}}
			/>
			{group.length > 1 && (
				<IconButton
					label={`More ${group[0]} tools`}
					icon={ChevronDown}
					size={11}
					className="tool-more"
					onClick={() => setOpen(!open)}
				/>
			)}
		</div>
	);
}

export function Toolbar({
	zoom,
	change,
	image,
}: {
	zoom: number;
	change: (z: number) => void;
	image: () => void;
}) {
	const { e } = useEditor();
	return (
		<>
			<div className="phone-controls phone-only">
				<button
					type="button"
					className="floating"
					onClick={() => e.ui({ side: "layers", left: "layers" })}
				>
					<Layers size={17} />
					Layers
				</button>
				<button
					type="button"
					className="floating"
					onClick={() => e.ui({ side: "design", right: "design" })}
				>
					<SlidersHorizontal size={17} />
					Design
				</button>
				<div className="spacer" />
				<HistoryButtons />
			</div>
			<div
				className="floating toolbar"
				role="toolbar"
				aria-label="Drawing tools"
			>
				<ToolGroup group={["select"]} />
				<ToolGroup group={["frame", "section"]} />
				<ToolGroup
					group={["rectangle", "ellipse", "polygon", "star", "line", "arrow"]}
				/>
				<ToolGroup group={["pen", "pencil"]} />
				<ToolGroup group={["text"]} />
				<IconButton icon={ImagePlus} label="Place image" onClick={image} />
				<ToolGroup group={["hand"]} />
				<ToolGroup group={["comment"]} />
			</div>
			<div className="zoom floating">
				<IconButton
					icon={Minus}
					size={15}
					label="Zoom out"
					onClick={() => change(zoom / 1.25)}
				/>
				<button
					type="button"
					title="Fit page · Shift 1"
					onClick={() => e.fit(false)}
				>
					{Math.round(zoom * 100)}%
				</button>
				<IconButton
					icon={Plus}
					size={15}
					label="Zoom in"
					onClick={() => change(zoom * 1.25)}
				/>
			</div>
		</>
	);
}
