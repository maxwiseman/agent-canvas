import {
	ArrowLeft,
	BookOpen,
	Check,
	ChevronRight,
	Cloud,
	FileText,
	HardDrive,
	PenTool,
	Plus,
	Upload,
	X,
} from "lucide-react";
import {
	type ReactNode,
	useCallback,
	useEffect,
	useRef,
	useState,
} from "react";
import { describe } from "@/editor/types";
import { fileTypes, type Reference, readReferences } from "./import";
import { type Kind, type Modal, manage, startProject } from "./projects";

export function Choices({
	choose,
}: {
	choose: (kind: "blank" | "brand") => void;
}) {
	return (
		<div className="project-choices">
			<button type="button" onClick={() => choose("blank")}>
				<span className="choice-symbol">
					<PenTool size={20} />
				</span>
				<span>
					Start from scratch<small>Open a blank canvas</small>
				</span>
				<ChevronRight size={16} />
			</button>
			<button type="button" onClick={() => choose("brand")}>
				<span className="choice-symbol">
					<BookOpen size={20} />
				</span>
				<span>
					Import a brand<small>Build a guide from images and PDFs</small>
				</span>
				<ChevronRight size={16} />
			</button>
		</div>
	);
}

function Frame({
	children,
	dismiss,
	busy,
}: {
	children: ReactNode;
	dismiss: () => void;
	busy: boolean;
}) {
	const dialog = useRef<HTMLDialogElement>(null);
	useEffect(() => {
		const el = dialog.current;
		el?.showModal();
		return () => el?.close();
	}, []);
	return (
		<dialog
			ref={dialog}
			className="project-dialog"
			aria-labelledby="dialog-name"
			onCancel={(e) => {
				e.preventDefault();
				if (!busy) dismiss();
			}}
		>
			{children}
		</dialog>
	);
}

const headings = {
	choose: "New project",
	blank: "Start from scratch",
	brand: "Import a brand",
	sample: "Use the example",
	file: "Open a project",
	rename: "Rename project",
	duplicate: "Duplicate project",
	delete: "Delete project?",
	upload: "Copy to Cloud",
};
export function ProjectDialog({
	modal,
	signed,
	preferLocal,
	close,
	refresh,
}: {
	modal: Modal;
	signed: boolean;
	preferLocal: boolean;
	close: () => void;
	refresh: () => Promise<void>;
}) {
	const project = "project" in modal ? modal.project : undefined;
	const [kind, change] = useState<Modal["kind"]>(modal.kind);
	const [name, rename] = useState(
		project
			? project.name + (kind === "duplicate" ? " copy" : "")
			: kind === "sample"
				? "Forma Festival"
				: "",
	);
	const [brief, write] = useState("");
	const [local, locate] = useState(!signed || preferLocal);
	const [files, update] = useState<Reference[]>([]);
	const [busy, task] = useState("");
	const [error, fail] = useState("");
	const [drag, hover] = useState(false);
	const input = useRef<HTMLInputElement>(null);
	const field = useRef<HTMLInputElement>(null);
	const choosing = kind === "choose";
	const confirm = kind === "delete";
	const file = "files" in modal ? modal.files?.[0] : undefined;
	const named = !choosing && !confirm && kind !== "file";
	const back = kind === "brand" || kind === "blank";
	const action = {
		blank: "Create project",
		sample: "Create project",
		brand: local ? "Save on device" : "Generate guide",
		file: "Import",
		choose: "",
		delete: "Delete",
		duplicate: "Duplicate",
		rename: "Save",
		upload: "Copy to Cloud",
	}[kind];
	function select(next: Kind) {
		change(next);
		fail("");
	}
	const attach = useCallback(async (selected: File[], prior: Reference[]) => {
		if (!selected.length) return;
		try {
			task("Reading files…");
			fail("");
			update(await readReferences(prior, selected));
		} catch (e) {
			fail(describe(e));
		} finally {
			task("");
		}
	}, []);
	const initial = useRef(false);
	useEffect(() => {
		if (named) field.current?.select();
		if (
			!initial.current &&
			"files" in modal &&
			modal.kind === "brand" &&
			modal.files
		) {
			initial.current = true;
			void attach(modal.files, []);
		}
	}, [named, modal, attach]);
	async function submit() {
		if (busy || choosing) return;
		try {
			fail("");
			task(
				confirm
					? "Deleting…"
					: kind === "brand" && !local
						? "Uploading references…"
						: "Saving…",
			);
			if ("project" in modal) {
				await manage(modal.project, modal.kind, name);
				if (modal.kind !== "upload") {
					close();
					await refresh();
				}
			} else if (
				kind === "brand" ||
				kind === "blank" ||
				kind === "sample" ||
				kind === "file"
			) {
				await startProject({ kind, name, local, assets: files, brief, file });
			}
		} catch (e) {
			fail(describe(e));
			task("");
		}
	}
	return (
		<Frame dismiss={close} busy={!!busy}>
			<form
				onSubmit={(e) => {
					e.preventDefault();
					void submit();
				}}
			>
				<div className="dialog-top">
					{back && (
						<button
							type="button"
							aria-label="Back"
							className="plain-icon"
							onClick={() => select("choose")}
							disabled={!!busy}
						>
							<ArrowLeft size={18} />
						</button>
					)}
					<h2 id="dialog-name">{headings[kind]}</h2>
					<button
						type="button"
						aria-label="Close"
						className="plain-icon"
						onClick={close}
						disabled={!!busy}
					>
						<X size={17} />
					</button>
				</div>
				{choosing ? (
					<Choices choose={select} />
				) : (
					<>
						{confirm && project && (
							<p>
								“{project.name}”{" "}
								{project.local
									? "will be removed from this browser."
									: "and its history will be removed from Cloud on every device."}{" "}
								This can’t be undone.
							</p>
						)}
						{kind === "file" && file && (
							<div className="file-name">
								<FileText size={18} />
								{file.name}
							</div>
						)}
						{named && (
							<label>
								Project name
								<input
									ref={field}
									name="name"
									placeholder="Project name"
									maxLength={128}
									value={name}
									onChange={(e) => rename(e.target.value)}
									disabled={!!busy}
									required
								/>
							</label>
						)}
						{!project && signed && (
							<fieldset className="storage" aria-label="Save project to">
								<button
									type="button"
									aria-pressed={!local}
									disabled={!!busy}
									onClick={() => locate(false)}
								>
									<Cloud size={16} />
									Cloud
								</button>
								<button
									type="button"
									aria-pressed={local}
									disabled={!!busy}
									onClick={() => locate(true)}
								>
									<HardDrive size={16} />
									This device
								</button>
							</fieldset>
						)}
						{kind === "upload" && (
							<p>
								The original stays on this device. The copy includes all
								artwork, attachments, and conversations.
							</p>
						)}
						{kind === "brand" && (
							<>
								<input
									hidden
									type="file"
									aria-label="Brand files"
									ref={input}
									multiple
									accept={fileTypes}
									onChange={(ev) => {
										void attach(Array.from(ev.target.files ?? []), files);
										ev.target.value = "";
									}}
								/>
								{files.length < 8 && (
									<button
										type="button"
										className={`attach-zone ${drag ? "dragging" : ""} ${files.length ? "reduced" : ""}`}
										onClick={() => input.current?.click()}
										disabled={!!busy}
										onDragOver={(ev) => {
											ev.preventDefault();
											hover(true);
										}}
										onDragLeave={() => hover(false)}
										onDrop={(ev) => {
											ev.preventDefault();
											hover(false);
											if (!busy)
												void attach(Array.from(ev.dataTransfer.files), files);
										}}
									>
										{files.length ? (
											<>
												<Plus size={16} /> Add more files
											</>
										) : (
											<>
												<Upload size={21} />
												Choose files or drop them here
												<small>
													PNG, JPEG, WebP, SVG or PDF · Up to 8 files
												</small>
											</>
										)}
									</button>
								)}
								{files.length > 0 && (
									<div className="attachments">
										{files.map((ref) => (
											<div className="attachment" key={ref.key}>
												<span
													className="file-cover"
													style={{ backgroundImage: `url("${ref.data_uri}")` }}
												/>
												<span className="file-label" title={ref.name}>
													{ref.name}
												</span>
												{ref.pdf ? (
													<small>PDF · All pages</small>
												) : (
													<button
														type="button"
														className="flag"
														aria-pressed={ref.logo}
														title="Make a reusable logo variant"
														disabled={!!busy}
														onClick={() =>
															update(
																files.map((f) =>
																	f === ref ? { ...f, logo: !f.logo } : f,
																),
															)
														}
													>
														{ref.logo ? (
															<Check size={13} />
														) : (
															<Plus size={13} />
														)}
														Logo
													</button>
												)}
												<button
													type="button"
													aria-label={`Remove ${ref.name}`}
													className="plain-icon"
													onClick={() => update(files.filter((f) => f !== ref))}
													disabled={!!busy}
												>
													<X size={15} />
												</button>
											</div>
										))}
									</div>
								)}
								<label>
									Brand notes{" "}
									<textarea
										maxLength={6000}
										rows={3}
										value={brief}
										disabled={!!busy}
										placeholder="What should Pip know about this brand? (Optional)"
										onChange={(ev) => write(ev.target.value)}
									/>
								</label>
								<p>
									{local
										? "Files stay in this browser. Copy this project to Cloud to generate a guide later."
										: "Pip will use GPT-6.3 Astra to read your files, including all PDF pages, and save the design guide and brand colors."}
								</p>
							</>
						)}
						{local && !project && kind !== "brand" && (
							<p>Changes save in this browser on this device.</p>
						)}
						{error && (
							<p role="alert" className="library-error">
								{error}
							</p>
						)}
						<div className="dialog-bottom">
							<button type="button" onClick={close} disabled={!!busy}>
								Cancel
							</button>
							<button
								type="submit"
								className={confirm ? "danger" : "accent"}
								disabled={
									!!busy ||
									(named && !name.trim()) ||
									(kind === "brand" && !files.length)
								}
							>
								{busy || action}
							</button>
						</div>
					</>
				)}
			</form>
		</Frame>
	);
}
