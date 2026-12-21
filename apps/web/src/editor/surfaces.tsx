import {
	ArrowDown,
	ArrowLeft,
	ArrowRight,
	ArrowUp,
	Copy,
	FilePlus2,
	Grid2X2,
	LayoutTemplate,
	Play,
	Printer,
	Trash2,
	X,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Preview } from "./preview";
import type { Layer } from "./types";
import { IconButton, Section, Select, useEditor } from "./ui";

function Presentation({
	frames,
	close,
}: {
	frames: Layer[];
	close: () => void;
}) {
	const [at, set] = useState(0);
	const ref = useRef<HTMLDialogElement>(null);
	const current = Math.min(at, frames.length - 1);
	const f = frames[current];
	useEffect(() => {
		const dialog = ref.current;
		dialog?.showModal();
		return () => dialog?.close();
	}, []);
	useEffect(() => {
		function key(e: KeyboardEvent) {
			e.stopPropagation();
			if (e.key === "Escape") close();
			if (["ArrowRight", "ArrowDown", " "].includes(e.key)) {
				e.preventDefault();
				set(Math.min(frames.length - 1, current + 1));
			}
			if (["ArrowLeft", "ArrowUp"].includes(e.key))
				set(Math.max(0, current - 1));
		}
		window.addEventListener("keydown", key, true);
		return () => window.removeEventListener("keydown", key, true);
	}, [current, close, frames.length]);
	return (
		<dialog className="present-product" ref={ref} onCancel={close}>
			<div key={f.id} data-effect={f.surface?.transition}>
				<Preview root={f.id} edge={1536} />
			</div>
			<footer>
				<IconButton
					icon={ArrowLeft}
					label="Previous"
					disabled={!current}
					onClick={() => set(current - 1)}
				/>
				<span>
					{current + 1} / {frames.length}
				</span>
				<IconButton
					icon={ArrowRight}
					label="Next"
					disabled={current === frames.length - 1}
					onClick={() => set(current + 1)}
				/>
				<IconButton icon={X} label="End presentation" onClick={close} />
			</footer>
		</dialog>
	);
}

export function Surfaces({ selection }: { selection: Layer }) {
	const { e, s } = useEditor();
	const [playing, play] = useState(false);
	const [printing, print] = useState(false);
	let node: Layer | undefined = selection;
	let child: Layer | undefined;
	while (node && !node.collection) {
		child = node;
		node = s.index.get(node.id)?.parent;
	}
	if (!node?.collection) return null;
	const root = node;
	const frames =
		root.children?.filter((f) => f.product === root.collection) ?? [];
	const visible = frames.filter((f) => !f.hidden && !f.surface?.skipped);
	const index = frames.findIndex((f) => f.id === child?.id);
	const frame = frames[index];
	const unit =
		(
			{
				deck: "Slides",
				carousel: "Cards",
				mobile: "Screens",
				website: "Screens",
				t_shirt: "Sides",
				hoodie: "Sides",
			} as Record<string, string>
		)[node.collection] ?? "Pages";
	function edit(action: string, args: Record<string, unknown> = {}) {
		if (
			e.edit({ op: "surface", root: root.id, edit: { action, ...args } }) &&
			action !== "update"
		)
			e.fit(true);
	}
	function focus(id: number) {
		e.select(id);
		e.fit(true);
	}
	async function printPages() {
		print(true);
		const host = document.createElement("iframe");
		host.style.cssText =
			"position:fixed;width:1px;height:1px;bottom:0;right:0;border:none";
		document.body.append(host);
		try {
			const doc = host.contentDocument;
			if (!doc || !host.contentWindow) throw Error("Printing unavailable");
			const style = doc.createElement("style");
			doc.head.append(style);
			style.textContent =
				"body{margin:0} img{display:block;break-after:page;width:100%;height:100%;object-fit:contain} img:last-child{break-after:auto}";
			await e.media.preload(s.doc);
			for (const f of visible) {
				const img = doc.createElement("img");
				const page = `sheet${f.id}`;
				style.textContent += `@page ${page}{size:${f.bounds.w}px ${f.bounds.h}px;margin:0}`;
				img.style.page = page;
				img.src = URL.createObjectURL(
					e.media.preview(e.engine, s.doc, f.id, 1536),
				);
				doc.body.append(img);
				await img.decode();
			}
			host.contentWindow.print();
		} catch (err) {
			e.warn(err);
		} finally {
			print(false);
			const images = Array.from(host.contentDocument?.images ?? []);
			window.setTimeout(() => {
				for (const img of images) URL.revokeObjectURL(img.src);
				host.remove();
			}, 60000);
		}
	}
	return (
		<Section
			title={`${unit} · ${frames.length}`}
			tools={
				<>
					<IconButton
						label="Show all"
						icon={Grid2X2}
						onClick={() => focus(root.id)}
					/>
					<IconButton
						label="Arrange in order"
						icon={LayoutTemplate}
						onClick={() => edit("arrange")}
					/>
					<IconButton
						label="Add blank"
						icon={FilePlus2}
						onClick={() => edit("add", { after: frame?.id })}
					/>
				</>
			}
		>
			<div className="surface-strip">
				{frames.map((f, i) => (
					<button
						key={f.id}
						type="button"
						aria-pressed={i === index}
						onClick={() => focus(f.id)}
					>
						<small>{i + 1}</small>
						<span className="surface-thumb">
							<Preview root={f.id} edge={192} />
						</span>
						<span className="surface-name">
							<strong>{f.name}</strong>
							{(f.surface?.section || f.hidden || f.surface?.skipped) && (
								<small>
									{[
										f.surface?.section,
										(f.hidden || f.surface?.skipped) && "Skipped",
									]
										.filter(Boolean)
										.join(" · ")}
								</small>
							)}
						</span>
					</button>
				))}
			</div>
			{frame && (
				<>
					<div className="surface-tools">
						<IconButton
							icon={ArrowUp}
							label="Move earlier"
							disabled={index === 0}
							onClick={() => edit("move", { id: frame.id, index: index - 1 })}
						/>
						<IconButton
							icon={ArrowDown}
							label="Move later"
							disabled={index === frames.length - 1}
							onClick={() => edit("move", { id: frame.id, index: index + 1 })}
						/>
						<IconButton
							icon={Copy}
							label="Duplicate"
							onClick={() => edit("duplicate", { id: frame.id })}
						/>
						<IconButton
							icon={LayoutTemplate}
							label="Reuse layout"
							onClick={() =>
								edit("add", { template: frame.id, after: frame.id })
							}
						/>
						<IconButton
							icon={Trash2}
							label="Remove"
							disabled={frames.length === 1}
							onClick={() => edit("remove", { id: frame.id })}
						/>
					</div>
					<label className="check-row">
						<input
							type="checkbox"
							checked={!!frame.surface?.skipped}
							onChange={(ev) =>
								edit("update", { id: frame.id, skipped: ev.target.checked })
							}
						/>
						Skip in presentation and PDF
					</label>
					{root.collection === "deck" && (
						<div className="slide-meta" key={frame.id}>
							<input
								aria-label="Section"
								placeholder="Section"
								key={frame.surface?.section}
								defaultValue={frame.surface?.section}
								onBlur={(ev) => {
									if (ev.target.value !== (frame.surface?.section ?? ""))
										edit("update", { id: frame.id, section: ev.target.value });
								}}
							/>
							<textarea
								aria-label="Speaker notes"
								placeholder="Speaker notes"
								key={frame.surface?.notes}
								defaultValue={frame.surface?.notes}
								onBlur={(ev) => {
									if (ev.target.value !== (frame.surface?.notes ?? ""))
										edit("update", { id: frame.id, notes: ev.target.value });
								}}
							/>
							<div className="slide-transition">
								<span className="subtle">Transition</span>
								<Select
									label="Transition"
									value={frame.surface?.transition ?? "cut"}
									onChange={(transition) =>
										edit("update", { id: frame.id, transition })
									}
									options={[
										["cut", "Cut"],
										["fade", "Fade"],
										["push", "Push"],
									]}
								/>
							</div>
						</div>
					)}
				</>
			)}
			<div className="surface-actions">
				<button
					type="button"
					className="accent"
					disabled={!visible.length}
					onClick={() => play(true)}
				>
					<Play size={14} />
					Present
				</button>
				<button
					type="button"
					disabled={!visible.length || printing}
					onClick={printPages}
				>
					<Printer size={14} />
					{printing ? "Preparing…" : "Print / PDF"}
				</button>
			</div>
			{playing && visible.length > 0 && (
				<Presentation frames={visible} close={() => play(false)} />
			)}
		</Section>
	);
}
