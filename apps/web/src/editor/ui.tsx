import type { LucideIcon } from "lucide-react";
import { ChevronDown, X } from "lucide-react";
import {
	type ButtonHTMLAttributes,
	type CSSProperties,
	createContext,
	type ReactNode,
	useContext,
	useEffect,
	useRef,
	useState,
	useSyncExternalStore,
} from "react";
import type { Mood } from "./activity";
import type { Editor } from "./editor";
import { showPortrait } from "./portrait";
import { clamp } from "./types";

export const Workspace = createContext<Editor | null>(null);
export function useEditor() {
	const e = useContext(Workspace);
	if (!e) throw new Error("Open an editor first.");
	const s = useSyncExternalStore(e.subscribe, e.snapshot, e.snapshot);
	return { e, s };
}
export function IconButton({
	icon: Icon,
	label,
	active,
	size = 17,
	className = "",
	...rest
}: {
	icon: LucideIcon;
	label: string;
	active?: boolean;
	size?: number;
} & ButtonHTMLAttributes<HTMLButtonElement>) {
	return (
		<button
			{...rest}
			className={`icon-button ${className}`}
			type="button"
			title={label}
			aria-label={label}
			aria-pressed={active}
		>
			<Icon size={size} strokeWidth={1.7} aria-hidden="true" />
		</button>
	);
}
export function Segments<T extends string>({
	options,
	current,
	set,
	label,
}: {
	options: readonly [T, string][];
	current: T;
	set: (id: T) => void;
	label: string;
}) {
	return (
		<fieldset className="segments" aria-label={label}>
			{options.map(([id, title]) => (
				<button
					key={id}
					type="button"
					aria-pressed={current === id}
					onClick={() => set(id)}
				>
					{title}
				</button>
			))}
		</fieldset>
	);
}

export function Avatar({
	seed,
	size = 24,
	agent,
	animate = false,
}: {
	seed: number;
	size?: number;
	agent?: number;
	animate?: boolean;
}) {
	const ref = useRef<HTMLCanvasElement>(null);
	const { s } = useEditor();
	let mood: Mood = "idle";
	if (agent && s.cloud) {
		const prefix = `${agent}.`;
		const latest = s.doc.agents?.find((a) => a.id === agent)?.notes.length ?? 0;
		mood = s.cloud.messages.get(prefix + (latest - 1))?.mood ?? "idle";
		for (const [key, run] of s.cloud.messages) {
			if (
				key.startsWith(prefix) &&
				(run.status === "starting" || run.status === "running")
			) {
				mood = run.mood;
				break;
			}
		}
	}
	const moving =
		animate ||
		(agent !== undefined && (s.agent === agent || s.floating === agent)) ||
		(mood !== "idle" && mood !== "paused");
	useEffect(() => {
		if (ref.current) return showPortrait(ref.current, seed, size, mood, moving);
	}, [seed, size, mood, moving]);
	return (
		<canvas
			ref={ref}
			className="avatar"
			style={{ width: size, height: size, flexShrink: 0 }}
			tabIndex={-1}
			aria-hidden="true"
		/>
	);
}
export function Numeric({
	label,
	value,
	onCommit,
	min = -1e6,
	max = 1e6,
	step = 1,
	disabled = false,
	title,
}: {
	label: string;
	value: number;
	min?: number;
	max?: number;
	step?: number;
	disabled?: boolean;
	title?: string;
	onCommit: (value: number) => void;
}) {
	const [draft, setDraft] = useState<string>();
	const original = useRef(value);
	const display = String(Math.round(value * 100) / 100);
	return (
		<label className="numeric" title={title ?? label}>
			<span>{label}</span>
			<input
				type="number"
				aria-label={title ?? label}
				value={draft ?? display}
				min={min}
				max={max}
				step={step}
				disabled={disabled}
				onChange={(event) => setDraft(event.currentTarget.value)}
				onFocus={(event) => {
					original.current = value;
					event.currentTarget.select();
				}}
				onBlur={(event) => {
					const text = event.currentTarget.value;
					const n = Number(text);
					if (
						text &&
						Number.isFinite(n) &&
						text !== display &&
						original.current === value
					)
						onCommit(clamp(n, min, max));
					setDraft(undefined);
				}}
				onKeyDown={(event) => {
					if (event.key === "Escape") {
						event.currentTarget.value = display;
						setDraft(undefined);
						event.currentTarget.blur();
					}
					if (event.key === "Enter") event.currentTarget.blur();
				}}
			/>
		</label>
	);
}

export function Select({
	label,
	value,
	options,
	onChange,
	style,
}: {
	label: string;
	value: string;
	options: readonly (readonly [string, string])[];
	onChange: (v: string) => void;
	style?: CSSProperties;
}) {
	return (
		<label className="select-control" style={style}>
			<select
				aria-label={label}
				value={value}
				onChange={(event) => onChange(event.target.value)}
			>
				{options.map(([id, title]) => (
					<option key={id} value={id}>
						{title}
					</option>
				))}
			</select>
			<ChevronDown size={12} aria-hidden="true" />
		</label>
	);
}
export function Section({
	title,
	tools,
	children,
	compact = false,
}: {
	title: ReactNode;
	tools?: ReactNode;
	children?: ReactNode;
	compact?: boolean;
}) {
	return (
		<section className={`panel-section ${compact ? "compact" : ""}`}>
			<div className="section-head">
				<h3>{title}</h3>
				{tools}
			</div>
			{children}
		</section>
	);
}
export function Window({
	title,
	children,
	wide = false,
	from,
}: {
	title: string;
	children: ReactNode;
	wide?: boolean;
	from?: "project" | "agents" | "sync" | "export";
}) {
	const { e, s } = useEditor();
	const el = useRef<HTMLDialogElement>(null);
	useEffect(() => {
		const dialog = el.current;
		dialog?.showModal();
		return () => dialog?.close();
	}, []);
	return (
		<dialog
			ref={el}
			className={wide ? "dialog wide" : "dialog"}
			data-from={from}
			aria-label={title}
			onCancel={() => e.dialog()}
			onPointerDown={(ev) => {
				if (ev.target !== ev.currentTarget) return;
				const r = ev.currentTarget.getBoundingClientRect();
				if (
					ev.clientX < r.left ||
					ev.clientX > r.right ||
					ev.clientY < r.top ||
					ev.clientY > r.bottom
				)
					e.dialog();
			}}
		>
			<div className="dialog-heading">
				<h2>{title}</h2>
				<IconButton icon={X} label="Close" onClick={() => e.dialog()} />
			</div>
			{s.error && (
				<p className="failure" role="alert">
					{s.error}
				</p>
			)}
			{children}
		</dialog>
	);
}
export function Confirm({
	label,
	disabled = false,
}: {
	label: string;
	disabled?: boolean;
}) {
	const { e } = useEditor();
	return (
		<div className="dialog-actions">
			<button type="button" onClick={() => e.dialog()}>
				Cancel
			</button>
			<button type="submit" disabled={disabled} className="accent">
				{label}
			</button>
		</div>
	);
}
