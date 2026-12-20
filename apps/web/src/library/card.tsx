import {
	Cloud,
	CloudUpload,
	Copy,
	Download,
	Ellipsis,
	File,
	HardDrive,
	PenLine,
	Trash2,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { Project } from "./local";
import { type Action, path } from "./projects";

function time(when: string, now: number) {
	const d = new Date(when);
	const minutes = Math.floor((now - d.getTime()) / 60000);
	if (!now || minutes >= 7 * 1440)
		return d.toLocaleDateString("en-US", {
			timeZone: "UTC",
			month: "short",
			day: "numeric",
			year: "numeric",
		});
	if (minutes < 1) return "just now";
	if (minutes < 60) return `${minutes}m ago`;
	if (minutes < 1440) return `${Math.floor(minutes / 60)}h ago`;
	return `${Math.floor(minutes / 1440)}d ago`;
}

export default function ProjectCard({
	item,
	now,
	signed,
	act,
}: {
	item: Project;
	now: number;
	signed: boolean;
	act: (kind: Action | "download") => void;
}) {
	const toggle = useRef<HTMLButtonElement>(null);
	const panel = useRef<HTMLDivElement>(null);
	const [popup, set] = useState<{ top: number; left: number }>();
	const [empty, blank] = useState(false);
	const Location = item.local ? HardDrive : Cloud;
	useEffect(() => {
		if (!popup) return;
		const dismiss = () => set(undefined);
		const press = (ev: Event) => {
			if (
				ev.target instanceof Node &&
				!panel.current?.contains(ev.target) &&
				!toggle.current?.contains(ev.target)
			)
				dismiss();
		};
		const closeOnEscape = (ev: KeyboardEvent) => {
			if (ev.key === "Escape") {
				dismiss();
				toggle.current?.focus();
			}
		};
		panel.current?.querySelector("button")?.focus({ preventScroll: true });
		window.addEventListener("pointerdown", press);
		window.addEventListener("focusin", press);
		window.addEventListener("keydown", closeOnEscape);
		window.addEventListener("resize", dismiss);
		window.addEventListener("scroll", dismiss, true);
		return () => {
			window.removeEventListener("pointerdown", press);
			window.removeEventListener("focusin", press);
			window.removeEventListener("keydown", closeOnEscape);
			window.removeEventListener("resize", dismiss);
			window.removeEventListener("scroll", dismiss, true);
		};
	}, [popup]);
	function show(el: HTMLElement) {
		const box = el.getBoundingClientRect();
		const height = item.local && signed ? 215 : 174;
		const top =
			box.bottom + 6 + height <= window.innerHeight
				? box.bottom + 6
				: Math.max(5, box.top - 5 - height);
		set({
			left: Math.max(8, Math.min(box.right - 200, window.innerWidth - 208)),
			top,
		});
	}
	function choose(kind: Action | "download") {
		set(undefined);
		toggle.current?.focus();
		act(kind);
	}
	const stamp = item.openedAt || item.updatedAt;
	return (
		<article className="project-card">
			<a
				href={path(item)}
				onContextMenu={(ev) => {
					if (toggle.current) {
						ev.preventDefault();
						show(toggle.current);
					}
				}}
			>
				<div className="project-preview">
					{empty || (item.local && !item.preview) ? (
						<File size={30} strokeWidth={1.4} />
					) : (
						// biome-ignore lint/performance/noImgElement: Private previews require the same-origin session and cannot use a shared image optimizer.
						<img
							loading="lazy"
							alt=""
							src={
								item.local
									? item.preview
									: `/api/projects/${item.id}/preview?v=${item.revision}`
							}
							onError={() => blank(true)}
						/>
					)}
				</div>
				<div className="project-caption">
					<strong title={item.name}>{item.name}</strong>
					<small>
						<Location size={14} />
						{item.local ? "This device" : "Cloud"} <span>·</span>
						<time dateTime={stamp}>
							{item.openedAt ? "Opened" : "Edited"} {time(stamp, now)}
						</time>
					</small>
				</div>
			</a>
			<button
				className="plain-icon project-more"
				type="button"
				aria-label={`Actions for ${item.name}`}
				aria-expanded={!!popup}
				ref={toggle}
				onClick={(e) => (popup ? set(undefined) : show(e.currentTarget))}
			>
				<Ellipsis size={19} />
			</button>
			{popup &&
				createPortal(
					<div className="project-popup" ref={panel} style={popup}>
						<button type="button" onClick={() => choose("rename")}>
							<PenLine /> Rename
						</button>
						<button type="button" onClick={() => choose("duplicate")}>
							<Copy /> Duplicate
						</button>
						{item.local && signed && (
							<button type="button" onClick={() => choose("upload")}>
								<CloudUpload /> Copy to Cloud
							</button>
						)}
						<button type="button" onClick={() => choose("download")}>
							<Download /> Download .canvas
						</button>
						<hr />
						<button
							className="destructive"
							type="button"
							onClick={() => choose("delete")}
						>
							<Trash2 /> Delete
						</button>
					</div>,
					document.body,
				)}
		</article>
	);
}
