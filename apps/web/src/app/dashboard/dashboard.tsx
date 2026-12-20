"use client";
import {
	Cloud,
	Download,
	FileUp,
	Layers3,
	LogOut,
	Plus,
	RefreshCw,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { loadEngine } from "@/editor/engine";
import { api, create, Media, openProject, Problem } from "@/editor/io";
import { type CanvasDoc, describe } from "@/editor/types";
import { authClient } from "@/lib/auth-client";

type Project = {
	id: string;
	name: string;
	updatedAt: string;
	revision: number;
};
export default function Dashboard({
	email,
	initial,
}: {
	email: string;
	initial: Project[];
}) {
	const [projects, update] = useState(initial);
	const [busy, working] = useState("");
	const [error, fail] = useState("");
	const file = useRef<HTMLInputElement>(null);
	async function task(id: string, run: () => Promise<void>) {
		working(id);
		fail("");
		try {
			await run();
		} catch (err) {
			if (err instanceof Problem && err.status === 401)
				window.location.replace("/");
			else fail(describe(err));
		} finally {
			working("");
		}
	}
	const refresh = useCallback(async () => {
		const result = await api<{ projects: Project[] }>("/api/projects");
		update(result.projects);
	}, []);
	useEffect(() => {
		const show = () => {
			if (!document.hidden && !busy) void refresh().catch(() => {});
		};
		window.addEventListener("focus", show);
		return () => window.removeEventListener("focus", show);
	}, [busy, refresh]);
	async function start(sample: boolean, source?: File) {
		const run = await loadEngine();
		let doc: CanvasDoc;
		if (source) {
			if (source.size > 100 * 1024 * 1024)
				throw new Error("Choose a project under 100 MB.");
			const data = JSON.parse(await source.text());
			// Validate structure and make small content references before uploading assets.
			const local = new Media(false);
			const packed = await local.compact(data);
			doc = run(packed, { type: "validate" }).document;
			doc = await new Media(true).compact(await local.unpack(doc));
		} else doc = run(null, { type: "new", sample }).document;
		const { id } = await create(doc);
		window.location.assign(`/editor/${id}`);
	}
	return (
		<main className="library">
			<div className="account">
				<span>{email}</span>
				<button
					type="button"
					onClick={() =>
						task("logout", async () => {
							await authClient.signOut();
							window.location.replace("/");
						})
					}
				>
					<LogOut size={15} />
					Sign out
				</button>
			</div>
			<div className="project-actions">
				<h1>Projects</h1>
				<button
					type="button"
					disabled={!!busy}
					onClick={() => file.current?.click()}
				>
					<FileUp size={16} />
					Import
				</button>
				<input
					type="file"
					accept=".canvas"
					hidden
					ref={file}
					onChange={(ev) => {
						const f = ev.currentTarget.files?.[0];
						ev.currentTarget.value = "";
						if (f) void task("import", () => start(false, f));
					}}
				/>
				<button
					type="button"
					disabled={!!busy}
					onClick={() => task("sample", () => start(true))}
				>
					Use example
				</button>
				<button
					type="button"
					className="primary"
					disabled={!!busy}
					onClick={() => task("new", () => start(false))}
				>
					<Plus size={16} />
					New project
				</button>
			</div>
			{error && (
				<p role="alert" className="error">
					{error}
				</p>
			)}
			{busy && (
				<p role="status">
					{busy === "import"
						? "Importing project…"
						: busy === "new" || busy === "sample"
							? "Creating project…"
							: "Working…"}
				</p>
			)}
			{projects.length === 0 ? (
				<section className="empty">
					<Cloud size={36} strokeWidth={1.4} />
					<h2>No cloud projects yet</h2>
					<p>
						Start with a blank canvas or explore the Forma Festival example.
					</p>
				</section>
			) : (
				<ul>
					{projects.map((p) => (
						<li key={p.id}>
							<a href={`/editor/${p.id}`} className="project-link">
								<div className="tile">
									<Layers3 size={21} />
								</div>
								<div className="detail">
									<strong>{p.name}</strong>
									<small>
										Revision {p.revision} ·{" "}
										{new Date(p.updatedAt).toLocaleString("en-US", {
											timeZone: "UTC",
											dateStyle: "medium",
											timeStyle: "short",
										})}{" "}
										UTC
									</small>
								</div>
							</a>
							<button
								type="button"
								disabled={!!busy}
								aria-label={`Download ${p.name}`}
								onClick={() =>
									task(p.id, async () => {
										const remote = await openProject(p.id);
										await new Media(true).download(remote.document);
									})
								}
							>
								<Download size={16} />
								<span>{busy === p.id ? "Preparing…" : "Download"}</span>
							</button>
						</li>
					))}
				</ul>
			)}
			<button
				type="button"
				disabled={!!busy}
				className="link"
				onClick={() => task("refresh", refresh)}
			>
				<RefreshCw size={15} />
				Refresh projects
			</button>
		</main>
	);
}
