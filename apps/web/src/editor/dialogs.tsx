import {
	BookOpen,
	Check,
	Cloud,
	Copy,
	Download,
	Grid3x3,
	History,
	Keyboard,
	Layers,
	MessageSquare,
	Palette,
	PenLine,
	Plus,
	Share,
	Trash2,
} from "lucide-react";
import { useState } from "react";
import { AgentList, Comment } from "./agents";
import { ExportPanel, ProductList } from "./inspector";
import { RuleForm } from "./rules";
import { hex } from "./types";
import { Confirm, IconButton, useEditor, Window } from "./ui";

function Project() {
	const { e, s } = useEditor();
	return (
		<Window title={s.doc.name} from="project">
			<div className="menu">
				<button type="button" onClick={() => e.dialog({ kind: "name" })}>
					<PenLine size={16} />
					Rename project
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "products" })}>
					<Plus size={16} />
					Add product
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "guide" })}>
					<BookOpen size={16} />
					Project guide
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "swatches" })}>
					<Palette size={16} />
					Brand colors
				</button>
				<hr />
				<button type="button" onClick={() => e.ui({ grid: !s.grid })}>
					<Grid3x3 size={16} />
					Dot grid{s.grid && <Check size={15} />}
				</button>
				<button type="button" onClick={() => e.ui({ showPins: !s.showPins })}>
					<MessageSquare size={16} />
					Comments{s.showPins && <Check size={15} />}
				</button>
				<button
					type="button"
					onClick={() => {
						e.ui({ dialog: undefined, agent: undefined, side: undefined });
						e.fit(false);
					}}
				>
					<Layers size={16} />
					Fit page<small>⇧ 1</small>
				</button>
				<hr />
				{e.room && (
					<>
						<button type="button" onClick={() => e.fork()}>
							<Copy size={16} />
							Duplicate project
						</button>
						<button type="button" onClick={() => e.dialog({ kind: "history" })}>
							<History size={16} />
							Version history
						</button>
					</>
				)}
				<button
					type="button"
					onClick={() =>
						e.media
							.download(s.doc)
							.then(() => e.dialog())
							.catch(e.warn)
					}
				>
					<Download size={16} />
					Download .canvas
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "export" })}>
					<Share size={16} />
					Export artwork
				</button>
				<button type="button" onClick={() => e.dialog({ kind: "help" })}>
					<Keyboard size={16} />
					Keyboard shortcuts<small>?</small>
				</button>
			</div>
		</Window>
	);
}

function Sync() {
	const { s, e } = useEditor();
	const room = s.cloud;
	const [busy, busyWith] = useState(false);
	return (
		<Window
			from="sync"
			title={room ? "Cloud sync" : s.local ? "On this device" : "Local example"}
		>
			{room ? (
				<>
					<p className="subtle">
						{room.connected ? "Live" : "Live updates paused"} · Revision{" "}
						{room.revision}
					</p>
					<p className={room.error ? "failure" : "subtle"}>
						{room.error ||
							(!room.dirty
								? "Your changes are saved."
								: "Saving this project…")}
					</p>
					<div className="menu">
						{room.conflict ? (
							<>
								<button type="button" onClick={() => e.fork()}>
									<Copy size={16} />
									Save my changes as a copy
								</button>
								<button type="button" onClick={() => window.location.reload()}>
									<Cloud size={16} />
									Reload cloud version
								</button>
							</>
						) : (
							<button
								type="button"
								disabled={busy}
								onClick={async () => {
									busyWith(true);
									await e.save();
									busyWith(false);
								}}
							>
								<Cloud size={16} />
								Save now
							</button>
						)}
						<button type="button" onClick={() => e.dialog({ kind: "history" })}>
							<History size={16} />
							Version history
						</button>
					</div>
				</>
			) : s.local ? (
				<>
					<p className={s.local.error ? "failure" : "subtle"}>
						{s.local.error ||
							"Changes save in this browser. Clearing site data removes these projects. Download a copy to keep a backup."}
					</p>
					{s.local.error && (
						<div className="menu">
							<button type="button" onClick={() => e.save()}>
								Try saving again
							</button>
						</div>
					)}
				</>
			) : (
				<p className="subtle">
					Changes stay in this tab. Download your design before leaving. You can
					import the file from Projects after you sign in.
				</p>
			)}
			<div className="menu">
				<button
					type="button"
					onClick={() =>
						e.media
							.download(s.doc)
							.then(() => e.dialog())
							.catch(e.warn)
					}
				>
					<Download size={16} />
					Download .canvas
				</button>
			</div>
		</Window>
	);
}

function Versions() {
	const { e, s } = useEditor();
	const [busy, working] = useState(false);
	if (!e.room || !s.cloud) return null;
	const latest = s.cloud.revision;
	const id = e.room.url.split("/").at(-1) ?? "";
	return (
		<Window title="Version history">
			<p className="subtle">
				{latest > 1
					? `You're on revision ${latest}. Restoring adds a new revision and can be undone.`
					: "This is the first revision."}
			</p>
			{latest > 1 && (
				<form
					onSubmit={async (ev) => {
						ev.preventDefault();
						working(true);
						await e.restore(
							id,
							Number(new FormData(ev.currentTarget).get("revision")),
						);
						working(false);
					}}
				>
					<label>
						Earlier revision
						<input
							name="revision"
							type="number"
							min={1}
							max={latest - 1}
							defaultValue={latest - 1}
							step={1}
							required
						/>
					</label>
					<Confirm
						label="Restore revision"
						disabled={busy || s.cloud.conflict}
					/>
				</form>
			)}
		</Window>
	);
}

function Swatches() {
	const { s, e } = useEditor();
	return (
		<Window title="Brand colors">
			<div className="colors-list">
				{s.doc.swatches.map((color) => (
					<div key={color.id}>
						<input
							type="color"
							value={hex(color.rgb)}
							aria-label={color.name}
							onChange={(ev) =>
								e.apply("set_swatch", {
									id: color.id,
									rgb: Number.parseInt(ev.target.value.slice(1), 16),
								})
							}
						/>
						<span>{color.name}</span>
						<small>{hex(color.rgb).toUpperCase()}</small>
						<IconButton
							icon={Trash2}
							size={15}
							label={`Remove ${color.name}`}
							onClick={() => e.edit({ op: "remove_color", id: color.id })}
						/>
					</div>
				))}
			</div>
			<form
				onSubmit={(ev) => {
					ev.preventDefault();
					const form = new FormData(ev.currentTarget);
					if (
						e.edit({
							op: "add_color",
							name: String(form.get("name")).trim(),
							rgb: Number.parseInt(String(form.get("rgb")).slice(1), 16),
						})
					)
						ev.currentTarget.reset();
				}}
			>
				<div className="row">
					<input
						aria-label="New color"
						type="color"
						name="rgb"
						defaultValue="#007aff"
					/>
					<input
						aria-label="New color name"
						name="name"
						required
						placeholder="Color name"
					/>
					<button className="accent" type="submit">
						Add
					</button>
				</div>
			</form>
		</Window>
	);
}

const keys = [
	["Move, hand, comment", "V  H  C"],
	["Frame, section", "F  ⇧S"],
	["Rectangle, ellipse", "R  O"],
	["Line, arrow", "L  ⇧L"],
	["Pen, pencil", "P  ⇧P"],
	["Text, image", "T  I"],
	["Pan", "Space + drag"],
	["Select inside a frame", "⌘ + click"],
	["Fit page, selection", "⇧1  ⇧2"],
	["Toggle panels", "Tab"],
	["Find layer", "⌘F"],
	["Group, ungroup", "⌘G  ⇧⌘G"],
	["Duplicate", "⌘D"],
	["Undo, redo", "⌘Z  ⇧⌘Z"],
	["Save, export", "⌘S  ⇧⌘E"],
];
export function Dialogs() {
	const { e, s } = useEditor();
	const d = s.dialog;
	if (!d) return null;
	switch (d.kind) {
		case "project":
			return <Project />;
		case "agents":
			return <AgentList />;
		case "comment":
			return <Comment point={d.point} thread={d.thread} />;
		case "products":
			return (
				<Window title="Add product">
					<ProductList />
				</Window>
			);
		case "rule":
			return <RuleForm />;
		case "export":
			return (
				<Window title={s.primary?.name ?? s.currentPage.name} from="export">
					<ExportPanel />
				</Window>
			);
		case "sync":
			return <Sync />;
		case "history":
			return <Versions />;
		case "help":
			return (
				<Window title="Keyboard shortcuts">
					<div className="shortcuts">
						{keys.map(([name, key]) => (
							<div key={name}>
								<span>{name}</span>
								<kbd>{key}</kbd>
							</div>
						))}
					</div>
				</Window>
			);
		case "swatches":
			return <Swatches />;
		case "logo":
			return (
				<Window title="Create logo variant">
					<form
						onSubmit={(ev) => {
							ev.preventDefault();
							const form = new FormData(ev.currentTarget);
							if (
								e.edit({
									op: "make_logo",
									family: String(form.get("family")).trim(),
									variant: String(form.get("variant")).trim(),
								})
							) {
								e.ui({ dialog: undefined, left: "assets", sidebar: true });
							}
						}}
					>
						<label>
							Logo family
							<input
								name="family"
								defaultValue={s.primary?.name}
								list="families"
								required
							/>
						</label>
						<datalist id="families">
							{s.doc.logos?.map((l) => (
								<option key={l.id} value={l.name} />
							))}
						</datalist>
						<label>
							Variant
							<input name="variant" placeholder="Light, dark, mark…" required />
						</label>
						<p className="subtle">
							Use an existing family name to add a variant. Changes to the
							source update its linked copies.
						</p>
						<Confirm label="Create variant" />
					</form>
				</Window>
			);
		case "guide":
		case "name":
		case "layer":
		case "text": {
			const node = "id" in d ? s.index.get(d.id)?.node : undefined;
			const title =
				d.kind === "guide"
					? "DESIGN.md"
					: d.kind === "text"
						? "Edit text"
						: d.kind === "layer"
							? "Rename layer"
							: "Rename project";
			const initial =
				d.kind === "guide"
					? s.doc.design_md
					: d.kind === "name"
						? s.doc.name
						: d.kind === "layer"
							? node?.name
							: node?.kind.type === "text"
								? node.kind.text
								: "";
			return (
				<Window title={title} wide={d.kind === "guide"}>
					<form
						onSubmit={(ev) => {
							ev.preventDefault();
							const value = String(new FormData(ev.currentTarget).get("value"));
							const result =
								d.kind === "name"
									? e.edit({ op: "name", name: value.trim() })
									: d.kind === "layer"
										? e.set(d.id, "name", value.trim())
										: d.kind === "text"
											? e.apply("set_text", { id: d.id, text: value })
											: e.apply("set_design_guide", { markdown: value });
							if (result) e.dialog();
						}}
					>
						{d.kind === "name" || d.kind === "layer" ? (
							<input
								aria-label={title}
								required
								name="value"
								defaultValue={initial}
								onFocus={(ev) => ev.currentTarget.select()}
							/>
						) : (
							<textarea
								aria-label={title}
								className={d.kind === "guide" ? "markdown" : ""}
								name="value"
								defaultValue={initial}
								rows={d.kind === "guide" ? 16 : 5}
								placeholder={
									d.kind === "guide"
										? "Describe your brand, voice, and visual language…"
										: "Write something…"
								}
								onKeyDown={(ev) => {
									if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey))
										ev.currentTarget.form?.requestSubmit();
								}}
							/>
						)}
						<Confirm label="Save" />
					</form>
				</Window>
			);
		}
		default:
			return null;
	}
}
