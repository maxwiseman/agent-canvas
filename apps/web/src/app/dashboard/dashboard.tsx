"use client";
import "./library.css";
import {
	ArrowUpRight,
	Clock3,
	Cloud,
	FolderOpen,
	HardDrive,
	LayoutGrid,
	LogOut,
	Plus,
	RefreshCw,
	Search,
	X,
} from "lucide-react";
import Image from "next/image";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, Problem } from "@/editor/io";
import { describe } from "@/editor/types";
import { authClient } from "@/lib/auth-client";
import ProjectCard from "@/library/card";
import { Choices, ProjectDialog } from "@/library/dialog";
import { localProjects, type Project } from "@/library/local";
import { download, type Modal } from "@/library/projects";

const filters = [
	["all", "All projects", LayoutGrid],
	["recent", "Recent", Clock3],
	["cloud", "Cloud", Cloud],
	["local", "This device", HardDrive],
] as const;
type Filter = (typeof filters)[number][0];

export default function Dashboard({
	initial,
	email,
}: {
	initial: Project[];
	email?: string;
}) {
	const [online, cloud] = useState(initial);
	const [device, local] = useState<Project[]>([]);
	const [filter, choose] = useState<Filter>("all");
	const [query, search] = useState("");
	const [now, at] = useState(0);
	const [busy, task] = useState("");
	const [error, fail] = useState("");
	const [modal, show] = useState<Modal>();
	const finder = useRef<HTMLInputElement>(null);
	const file = useRef<HTMLInputElement>(null);
	const signed = !!email;

	const refresh = useCallback(
		async (skipCloud = false) => {
			const [saved, remote] = await Promise.allSettled([
				localProjects(),
				signed && !skipCloud
					? api<{ projects: Project[] }>("/api/projects")
					: undefined,
			]);
			if (saved.status === "fulfilled") local(saved.value);
			if (remote.status === "fulfilled" && remote.value)
				cloud(remote.value.projects);
			if (remote.status === "rejected") {
				if (remote.reason instanceof Problem && remote.reason.status === 401)
					window.location.replace("/login");
				else fail(describe(remote.reason));
			} else if (saved.status === "rejected")
				fail("Unable to load projects from this browser.");
			else fail("");
			at(Date.now());
		},
		[signed],
	);
	useEffect(() => {
		void refresh(true);
	}, [refresh]);
	useEffect(() => {
		const reload = () => {
			if (!document.hidden && !busy && !modal) void refresh();
		};
		const keys = (e: KeyboardEvent) => {
			if (!modal && (e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
				e.preventDefault();
				finder.current?.focus();
			}
		};
		window.addEventListener("focus", reload);
		window.addEventListener("pageshow", reload);
		window.addEventListener("keydown", keys);
		return () => {
			window.removeEventListener("focus", reload);
			window.removeEventListener("pageshow", reload);
			window.removeEventListener("keydown", keys);
		};
	}, [refresh, busy, modal]);
	async function run(label: string, work: () => Promise<void>) {
		try {
			task(label);
			fail("");
			await work();
		} catch (e) {
			fail(describe(e));
		} finally {
			task("");
		}
	}
	const q = query.toLowerCase().trim();
	const items = [...online, ...device]
		.filter(
			(p) =>
				(filter === "all" ||
					(filter === "recent" && p.openedAt) ||
					(filter === "local" && p.local) ||
					(filter === "cloud" && !p.local)) &&
				p.name.toLowerCase().includes(q),
		)
		.sort(
			(a, b) =>
				(b.openedAt ?? "").localeCompare(a.openedAt ?? "") ||
				b.updatedAt.localeCompare(a.updatedAt) ||
				a.name.localeCompare(b.name),
		);
	const all = filter === "all" && !q;
	const top = all ? items.filter((p) => p.openedAt).slice(0, 3) : [];
	const rest = items.slice(top.length);
	function grid(group: Project[], heading: string, featured = false) {
		if (!group.length) return null;
		return (
			<section className="project-group">
				{heading && <h2>{heading}</h2>}
				<div className={`project-grid ${featured ? "recent-grid" : ""}`}>
					{group.map((p) => (
						<ProjectCard
							key={`${p.local ? "l" : "c"}${p.id}-${p.revision}`}
							item={p}
							signed={signed}
							now={now}
							act={(kind) => {
								if (kind === "download")
									void run("Preparing download…", () => download(p));
								else show({ kind, project: p });
							}}
						/>
					))}
				</div>
			</section>
		);
	}
	function open(files: File[]) {
		if (!files.length) return;
		if (files.some((f) => f.name.toLowerCase().endsWith(".canvas"))) {
			if (files.length > 1) {
				fail("Open one .canvas project at a time.");
				return;
			}
			show({ kind: "file", files });
		} else show({ kind: "brand", files });
	}
	const active = filters.find(([key]) => key === filter);
	return (
		<main
			className="projects-home"
			onDragOver={(e) => {
				if (e.dataTransfer.types.includes("Files")) e.preventDefault();
			}}
			onDrop={(e) => {
				e.preventDefault();
				if (!modal && !busy) open(Array.from(e.dataTransfer.files));
			}}
		>
			<aside className="library-rail">
				<a className="brand" href="/">
					<Image unoptimized src="/mark.svg" width={32} height={32} alt="" />
					Agent Canvas
				</a>
				<nav aria-label="Projects">
					{filters.map(([id, title, Icon]) => (
						<button
							key={id}
							type="button"
							aria-current={filter === id ? "page" : undefined}
							onClick={() => {
								choose(id);
								search("");
							}}
						>
							<Icon size={17} />
							{title}
						</button>
					))}
				</nav>
				<div className="library-extras">
					<button
						type="button"
						aria-label="Open file"
						onClick={() => file.current?.click()}
					>
						<FolderOpen size={17} />
						<span>Open file…</span>
					</button>
					<input
						hidden
						aria-label="Open canvas file"
						ref={file}
						type="file"
						accept=".canvas"
						onChange={(e) => {
							open(Array.from(e.target.files ?? []));
							e.target.value = "";
						}}
					/>
					<button
						type="button"
						aria-label="Refresh projects"
						disabled={!!busy}
						onClick={() => run("Refreshing…", () => refresh())}
					>
						<RefreshCw size={16} />
						<span>Refresh</span>
					</button>
				</div>
				<div className="library-account">
					{signed ? (
						<>
							<span title={email}>{email}</span>
							<button
								type="button"
								disabled={!!busy}
								aria-label="Sign out"
								onClick={() =>
									run("Signing out…", async () => {
										await authClient.signOut();
										window.location.replace("/");
									})
								}
							>
								<LogOut size={17} />
								<span>Sign out</span>
							</button>
						</>
					) : (
						<a href="/login">
							<Cloud size={18} />
							Sign in
						</a>
					)}
				</div>
			</aside>
			<section className="projects-area">
				<div className="projects-inner">
					<div className="library-toolbar">
						<h1>{filter === "all" ? "Projects" : active?.[1]}</h1>
						<div className="project-search">
							<Search size={16} />
							<input
								ref={finder}
								value={query}
								onChange={(e) => search(e.target.value)}
								placeholder="Search projects"
								aria-label="Search projects"
								onKeyDown={(e) => {
									if (e.key === "Escape") search("");
								}}
							/>
							{query && (
								<button
									className="plain-icon"
									type="button"
									aria-label="Clear search"
									onClick={() => {
										search("");
										finder.current?.focus();
									}}
								>
									<X size={14} />
								</button>
							)}
						</div>
						<button
							type="button"
							className="accent"
							disabled={!!busy}
							onClick={() => show({ kind: "choose" })}
						>
							<Plus size={17} /> New project
						</button>
					</div>
					{error && (
						<p role="alert" className="library-error">
							{error}
						</p>
					)}
					{busy && <p role="status">{busy}</p>}
					{grid(top, "Recently opened", true)}
					{grid(
						rest,
						all ? (top.length ? "More projects" : "All projects") : "",
					)}
					{!items.length &&
						(now ? (
							all ? (
								<div className="library-welcome">
									<Choices choose={(kind) => show({ kind })} />
									<h2>Example</h2>
									<div className="project-grid recent-grid">
										<article className="project-card">
											<a href="/demo">
												<div className="project-preview">
													<Image
														src="/forma.png"
														alt=""
														width={800}
														height={520}
														unoptimized
													/>
												</div>
												<div className="project-caption">
													<strong>Forma Festival</strong>
													<small>
														Explore the example <ArrowUpRight size={14} />
													</small>
												</div>
											</a>
											<button
												type="button"
												className="plain-icon project-more"
												aria-label="Use example as a project"
												title="Use example as a project"
												onClick={() => show({ kind: "sample" })}
											>
												<Plus size={18} />
											</button>
										</article>
									</div>
								</div>
							) : (
								<div className="library-empty">
									{q ? (
										"No projects match your search."
									) : filter === "cloud" && !signed ? (
										<a href="/login">Sign in to see your cloud projects</a>
									) : filter === "recent" ? (
										"Open a project to see it here."
									) : (
										"No projects here yet."
									)}
								</div>
							)
						) : (
							<p role="status">Loading projects…</p>
						))}
				</div>
			</section>
			{modal && (
				<ProjectDialog
					modal={modal}
					signed={signed}
					preferLocal={filter === "local"}
					close={() => show(undefined)}
					refresh={() => refresh()}
				/>
			)}
		</main>
	);
}
