import {
	ChevronDown,
	ChevronLeft,
	CloudAlert,
	CloudCheck,
	CloudUpload,
	Ellipsis,
	HardDrive,
	LayoutDashboard,
	PanelLeft,
	PanelRight,
	Plus,
	Redo2,
	Share,
	Undo2,
	X,
} from "lucide-react";
import { Avatar, IconButton, useEditor } from "./ui";
export function Header() {
	const { s, e } = useEditor();
	const cloud = s.cloud;
	const status = cloud?.status ?? s.local?.status ?? "Local";
	const error = cloud?.error || s.local?.error;
	const Sync = !cloud
		? HardDrive
		: cloud?.error
			? CloudAlert
			: cloud?.dirty
				? CloudUpload
				: CloudCheck;
	const tabs = s.tabs.flatMap(
		(id) => s.doc.agents?.filter((a) => a.id === id) ?? [],
	);
	return (
		<header className="editor-header">
			<div className="header-side start">
				<button
					className="project-home"
					type="button"
					onClick={() => e.exit()}
					aria-label="Back to projects"
				>
					<ChevronLeft className="phone-only" size={23} />
					<svg
						viewBox="0 0 26 24"
						width={23}
						height={23}
						fill="currentColor"
						aria-hidden="true"
					>
						<path d="M1 22 11 4l6 12-3 6zM12 2h13v14H18L12 5z" />
					</svg>
					<span>Agent Canvas</span>
				</button>
				<div className="tabs">
					<IconButton
						icon={LayoutDashboard}
						size={18}
						label="Canvas"
						active={!s.agent}
						onClick={() => e.openAgent()}
					/>
					{tabs.map((agent) => (
						<div
							className={`agent-tab ${s.agent === agent.id ? "selected" : ""}`}
							key={agent.id}
						>
							<button
								type="button"
								title={agent.name}
								aria-label={`Open ${agent.name}`}
								onClick={() => e.openAgent(agent.id)}
							>
								<Avatar seed={agent.avatar} size={23} agent={agent.id} />
								<span>{agent.name}</span>
							</button>
							<IconButton
								icon={X}
								size={13}
								label={`Close ${agent.name} tab`}
								onClick={() => e.closeAgent(agent.id)}
							/>
						</div>
					))}
				</div>
				<IconButton
					icon={Plus}
					size={19}
					label="Agents"
					onClick={() => e.dialog({ kind: "agents" })}
				/>
			</div>
			<button
				type="button"
				className="project-title"
				title="Project menu"
				onClick={() => e.dialog({ kind: "project" })}
			>
				<span>{s.doc.name}</span>
				<ChevronDown size={13} />
			</button>
			<div className="header-side end">
				<button
					className={`sync ${error ? "failed" : ""}`}
					title={error || status}
					aria-label={`Sync status · ${status}`}
					type="button"
					onClick={() => e.dialog({ kind: "sync" })}
				>
					<Sync size={18} strokeWidth={1.65} />
					<span>{status}</span>
				</button>
				<div className="header-actions">
					<HistoryButtons />
					<IconButton
						icon={PanelLeft}
						label="Toggle layers"
						onClick={() => e.ui({ sidebar: !s.sidebar, agent: undefined })}
					/>
					<IconButton
						icon={PanelRight}
						label="Toggle design inspector"
						onClick={() => e.ui({ inspector: !s.inspector, agent: undefined })}
					/>
					<IconButton
						icon={Share}
						label="Export"
						onClick={() => e.dialog({ kind: "export" })}
					/>
				</div>
				<IconButton
					icon={Ellipsis}
					label="More options"
					className="phone-only"
					onClick={() => e.dialog({ kind: "project" })}
				/>
			</div>
		</header>
	);
}
export function HistoryButtons() {
	const { s, e } = useEditor();
	return (
		<>
			<IconButton
				icon={Undo2}
				label="Undo"
				disabled={!s.undo}
				onClick={() => e.history()}
			/>
			<IconButton
				icon={Redo2}
				label="Redo"
				disabled={!s.redo}
				onClick={() => e.history(true)}
			/>
		</>
	);
}
