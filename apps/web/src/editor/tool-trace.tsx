"use client";
import type { ToolActivity } from "@agent-canvas/runner/canvas";
import {
	Trace,
	TraceCollapsible,
	TraceCollapsibleContent,
	TraceCollapsibleTrigger,
	TraceDescription,
	TraceIcon,
	TraceLine,
	TraceTitle,
} from "@agent-canvas/ui/components/trace";
import {
	BookOpen,
	CircleAlert,
	CircleCheck,
	Ellipsis,
	Frame,
	GraduationCap,
	Image as ImageIcon,
	Layers,
	ListChecks,
	type LucideIcon,
	Search,
	Spline,
} from "lucide-react";

const icons: Record<string, LucideIcon> = {
	inspect_canvas: Search,
	inspect_vector: Spline,
	edit_vector: Spline,
	preview_artwork: ImageIcon,
	edit_layers: Layers,
	design_product: Frame,
	write_guide: BookOpen,
	train_style: GraduationCap,
};

function Call({ item }: { item: ToolActivity }) {
	const failed = item.status === "failed";
	const running = item.status === "running";
	const Glyph = Object.hasOwn(icons, item.tool) ? icons[item.tool] : ListChecks;
	const line = (
		<TraceLine status={failed ? "error" : running ? "running" : undefined}>
			<TraceIcon>
				<Glyph />
			</TraceIcon>
			<TraceTitle>{item.title}</TraceTitle>
			{item.detail && <TraceDescription>{item.detail}</TraceDescription>}
		</TraceLine>
	);
	if (running) return line;
	return (
		<TraceCollapsible>
			<TraceCollapsibleTrigger>{line}</TraceCollapsibleTrigger>
			<TraceCollapsibleContent>
				<TraceLine status={failed ? "error" : undefined}>
					<TraceIcon>{failed ? <CircleAlert /> : <CircleCheck />}</TraceIcon>
					<TraceTitle>
						<code>{item.tool}</code>
					</TraceTitle>
					<TraceDescription>{failed ? "Failed" : "Completed"}</TraceDescription>
				</TraceLine>
			</TraceCollapsibleContent>
		</TraceCollapsible>
	);
}

export function ToolTrace({
	items,
	compact = false,
}: {
	items: ToolActivity[];
	compact?: boolean;
}) {
	if (!items.length) return null;
	const fold =
		items.length > (compact ? 3 : 4) ? items.length - (compact ? 1 : 2) : 0;
	const lines = items.map((item, i) => (
		<Call key={`${i}-${item.tool}`} item={item} />
	));
	return (
		<Trace aria-label="Tool activity">
			{fold > 0 && (
				<TraceCollapsible>
					<TraceCollapsibleTrigger>
						<TraceLine>
							<TraceIcon>
								<Ellipsis />
							</TraceIcon>
							<TraceTitle>{fold} earlier tool calls</TraceTitle>
						</TraceLine>
					</TraceCollapsibleTrigger>
					<TraceCollapsibleContent>
						<Trace>{lines.slice(0, fold)}</Trace>
					</TraceCollapsibleContent>
				</TraceCollapsible>
			)}
			{lines.slice(fold)}
		</Trace>
	);
}
