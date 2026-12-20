"use client";
import { Cloud, Download, Layers3, LogOut } from "lucide-react";
import { useEffect, useState } from "react";
import { authClient } from "@/lib/auth-client";
import type { Canvas, Layer } from "@/server/canvas";

type Project = {
	id: string;
	name: string;
	updatedAt: string;
	revision: number;
};

async function download(project: Project) {
	const response = await fetch(`/api/projects/${project.id}`);
	if (!response.ok) throw new Error("Could not open this project.");
	const { document: doc }: { document: Canvas } = await response.json();
	const cache = new Map<string, string>();
	async function hydrate(n: Layer) {
		const uri = n.kind.data_uri;
		if (n.kind.type === "image" && uri?.includes(",~")) {
			const [header, encoded] = uri.split(",~");
			const parts = [];
			for (const hash of encoded.split(".")) {
				if (!/^[a-f0-9]{64}$/.test(hash))
					throw new Error("Invalid image reference.");
				let content = cache.get(hash);
				if (!content) {
					const res = await fetch(`/api/assets/${hash}`);
					if (!res.ok) throw new Error("Could not restore an image.");
					content = await res.text();
					const digest = await crypto.subtle.digest(
						"SHA-256",
						new TextEncoder().encode(content),
					);
					const actual = Array.from(new Uint8Array(digest), (v) =>
						v.toString(16).padStart(2, "0"),
					).join("");
					if (actual !== hash)
						throw new Error("An image did not pass the integrity check.");
					cache.set(hash, content);
				}
				parts.push(content);
			}
			n.kind.data_uri = `${header},${parts.join("")}`;
		}
		for (const child of n.children ?? []) await hydrate(child);
	}
	for (const page of doc.pages) await hydrate(page);
	const link = document.createElement("a");
	link.href = URL.createObjectURL(
		new Blob([JSON.stringify(doc)], { type: "application/json" }),
	);
	link.download = `${doc.name.replace(/[^a-z0-9 _.-]/gi, "_")}.canvas`;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}

export default function Dashboard({
	email,
	initial,
}: {
	email: string;
	initial: Project[];
}) {
	const [projects, setProjects] = useState(initial);
	const [busy, setBusy] = useState<string>();
	const [error, setError] = useState("");
	useEffect(() => {
		let active = true;
		async function refresh() {
			if (document.hidden) return;
			try {
				const r = await fetch("/api/projects", { cache: "no-store" });
				if (r.status === 401) {
					window.location.replace("/");
					return;
				}
				if (!r.ok) throw new Error();
				const data = await r.json();
				if (active) setProjects(data.projects);
			} catch {
				if (active)
					setError("Could not refresh projects. Check your connection.");
			}
		}
		const timer = setInterval(refresh, 15000);
		document.addEventListener("visibilitychange", refresh);
		return () => {
			active = false;
			clearInterval(timer);
			document.removeEventListener("visibilitychange", refresh);
		};
	}, []);
	return (
		<main className="library">
			<div className="account">
				<span>{email}</span>
				<button
					type="button"
					onClick={async () => {
						await authClient.signOut();
						window.location.replace("/");
					}}
				>
					<LogOut size={15} /> Sign out
				</button>
			</div>
			<h1>Projects</h1>
			<p>Open projects in the Mac app or download a local copy.</p>
			{error && (
				<p role="alert" className="error">
					{error}
				</p>
			)}
			{projects.length === 0 ? (
				<section className="empty">
					<Cloud size={36} strokeWidth={1.4} />
					<h2>No cloud projects yet</h2>
					<p>
						Open a design in Agent Canvas, click the cloud, and choose Save to
						Cloud.
					</p>
				</section>
			) : (
				<ul>
					{projects.map((p) => (
						<li key={p.id}>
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
							<button
								type="button"
								disabled={!!busy}
								aria-label={`Download ${p.name}`}
								onClick={async () => {
									setBusy(p.id);
									setError("");
									try {
										await download(p);
									} catch (e) {
										setError(
											e instanceof Error
												? e.message
												: "Could not download the project.",
										);
									} finally {
										setBusy(undefined);
									}
								}}
							>
								<Download size={16} />
								{busy === p.id ? "Preparing…" : "Download"}
							</button>
						</li>
					))}
				</ul>
			)}
		</main>
	);
}
