import { canContinue, pauseCaption } from "@agent-canvas/runner/activity";
import {
	ArrowUp,
	CircleCheck,
	File,
	GraduationCap,
	History,
	Layers,
	Maximize2,
	MessageSquare,
	MessagesSquare,
	PanelRight,
	PenTool,
	PictureInPicture2,
	Shuffle,
	SquarePen,
	X,
} from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { ChatSummary, Reference } from "./chat-reference";
import { Markdown } from "./markdown";
import { ToolTrace } from "./tool-trace";
import { type Agent, models, type Note, type Point } from "./types";
import { Avatar, Confirm, IconButton, Segments, useEditor, Window } from "./ui";

function canRun(agent: Agent, remote: boolean) {
	return remote && agent.model.provider === "cloud";
}
function hint(agent: Agent, remote: boolean, local = false) {
	if (local)
		return "Saved in this browser. Copy the project to Cloud from Projects to run agents.";
	return !remote
		? "Saved in this tab. Cloud projects can run agents."
		: agent.model.provider === "chatgpt"
			? "Synced to your Mac. Run there with ChatGPT."
			: "";
}

export function AgentList() {
	const { e, s } = useEditor();
	return (
		<Window title="Agents" from="agents">
			<div className="menu">
				{s.doc.agents?.map((a) => (
					<button key={a.id} type="button" onClick={() => e.openAgent(a.id)}>
						<Avatar seed={a.avatar} agent={a.id} />
						<span>{a.name}</span>
						<small>{a.trainer ? "Trainer" : "Designer"}</small>
					</button>
				))}
				{!!s.doc.agents?.length && <hr />}
				<button type="button" onClick={() => e.newAgent(false)}>
					<SquarePen size={17} />
					New designer
				</button>
				<button type="button" onClick={() => e.newAgent(true)}>
					<MessagesSquare size={17} />
					New trainer
				</button>
			</div>
		</Window>
	);
}

function Message({
	agent,
	note,
	index,
	inThread = false,
}: {
	agent: Agent;
	note: Note;
	index: number;
	inThread?: boolean;
}) {
	const { e, s } = useEditor();
	const pin = note.pin;
	const target = note.layer && s.index.get(note.layer)?.node;
	const TargetIcon = target && target.kind.type !== "page" ? Layers : File;
	const state = s.cloud?.messages.get(`${agent.id}.${index}`);
	const live = state?.status === "starting" || state?.status === "running";
	const paused = canContinue(note);
	const waiting =
		!pin?.resolved &&
		(paused || (!note.answer && !pin?.replies.at(-1)?.from_agent));
	function visit() {
		if (!pin) return;
		const { page, layer } = pin.anchor;
		e.go(page, layer ? [layer] : []);
		const point =
			e.snapshot().view.pins.find((p) => p.id === pin.id)?.point ??
			pin.anchor.point;
		e.dialog({ kind: "comment", point, thread: pin.id });
	}
	return (
		<article className="message">
			<p className="from-me">{note.text}</p>
			{!inThread && (
				<div className="message-target">
					{pin ? (
						<button type="button" onClick={visit}>
							<MessageSquare size={13} />
							{pin.resolved ? "Resolved" : "View comment"}
						</button>
					) : target ? (
						<button
							type="button"
							title={note.context}
							onClick={() => e.focus(target.id)}
						>
							<TargetIcon size={13} /> {target.name}
						</button>
					) : (
						note.context
					)}
				</div>
			)}
			<ToolTrace
				items={[...(note.trace ?? []), ...(state?.trace ?? [])]}
				compact={!!inThread || !!s.floating}
			/>
			{pin?.replies.map((reply, i) =>
				reply.from_agent ? (
					<Markdown
						key={`${pin.id}.${i}`}
						engine={e.engine}
						text={reply.text}
					/>
				) : (
					<p className="from-me" key={`${pin.id}.${i}`}>
						{reply.text}
					</p>
				),
			)}
			{note.answer && (!live || !paused) && (
				<Markdown engine={e.engine} text={note.answer} />
			)}
			{!live && note.pause && <p className="subtle">{pauseCaption(note)}</p>}
			{live &&
				waiting &&
				(state.reply ? (
					<Markdown engine={e.engine} text={state.reply} live />
				) : (
					<p className="progress" role="status">
						<Avatar seed={agent.avatar} size={30} agent={agent.id} />
						{state.progress}
					</p>
				))}
			{!live && waiting && canRun(agent, !!e.room) && (
				<button
					type="button"
					className="replay"
					onClick={() => e.run(agent.id, index)}
				>
					<History size={13} />
					{state?.status === "failed"
						? "Retry agent"
						: state?.status === "conflict"
							? "Retry on current design"
							: paused
								? "Continue"
								: `Ask ${agent.name}`}
				</button>
			)}
		</article>
	);
}

function Profile({ a, finish }: { a: Agent; finish: () => void }) {
	const { e } = useEditor();
	const [name, setName] = useState(a.name);
	const [trainer, setTrainer] = useState(a.trainer);
	const [avatar, change] = useState(a.avatar);
	return (
		<form
			className="agent-profile"
			onSubmit={(ev) => {
				ev.preventDefault();
				if (
					e.edit([
						{ op: "configure", agent: a.id, name: name.trim(), trainer },
						{ op: "apply", edit: { op: "set_avatar", id: a.id, seed: avatar } },
					])
				)
					finish();
			}}
		>
			<button
				type="button"
				className="new-avatar"
				onClick={() => change(crypto.getRandomValues(new Uint32Array(1))[0])}
			>
				<Avatar seed={avatar} size={69} animate />
				<Shuffle size={16} />
				Change avatar
			</button>
			<label>
				Name
				<input
					type="text"
					required
					maxLength={80}
					value={name}
					onChange={(ev) => setName(ev.target.value)}
				/>
			</label>
			<Segments
				label="Role"
				current={trainer ? "trainer" : "designer"}
				set={(v) => setTrainer(v === "trainer")}
				options={[
					["designer", "Designer"],
					["trainer", "Trainer"],
				]}
			/>
			<p className="subtle">
				{trainer
					? "Turn feedback into project guidance and test new designs."
					: "Create and edit designs using the project guide."}
			</p>
			<div className="dialog-actions">
				<button type="button" onClick={finish}>
					Cancel
				</button>
				<button type="submit" className="accent" disabled={!name.trim()}>
					Save
				</button>
			</div>
		</form>
	);
}

export function Chat({
	agent: a,
	floating,
}: {
	agent: Agent;
	floating: boolean;
}) {
	const { e, s } = useEditor();
	const [text, setText] = useState(e.drafts.get(a.id) ?? "");
	const [edit, editing] = useState(false);
	const scroll = useRef<HTMLDivElement>(null);
	const composer = useRef<HTMLTextAreaElement>(null);
	const [summary, toggle] = useState(
		() => typeof window !== "undefined" && window.innerWidth >= 860,
	);
	// The reference pane becomes a full-screen sheet at this breakpoint.
	// Resizing a window must never present the sheet over an open chat.
	useLayoutEffect(() => {
		if (floating) return;
		const wide = window.matchMedia("(min-width: 860px)");
		function resize() {
			if (!wide.matches) toggle(false);
		}
		wide.addEventListener("change", resize);
		return () => wide.removeEventListener("change", resize);
	}, [floating]);
	const follow = useRef(true);
	const send = canRun(a, !!e.room);
	const model = a.model;
	const info = hint(a, !!e.room, !!e.local);
	const last = s.version;
	const hasMessages = a.notes.length > 0;
	useLayoutEffect(() => {
		if (last < 0 || edit || !scroll.current) return;
		if (!hasMessages) scroll.current.scrollTop = 0;
		else if (follow.current)
			scroll.current.scrollTop = scroll.current.scrollHeight;
	}, [last, edit, hasMessages]);
	function write(value: string) {
		setText(value);
		if (value) e.drafts.set(a.id, value);
		else e.drafts.delete(a.id);
	}
	return (
		<section
			className={floating ? "chat floating pip" : "chat full"}
			aria-label={`Chat with ${a.name}`}
		>
			<div className="chat-body">
				<div className="chat-head">
					<button
						type="button"
						title="Edit agent"
						onClick={() => editing(!edit)}
					>
						<Avatar seed={a.avatar} size={28} agent={a.id} />
						<strong>{a.name}</strong>
						<small>{a.trainer ? "Trainer" : "Designer"}</small>
					</button>
					<div className="spacer" />
					<select
						className="model-picker"
						aria-label="Agent model"
						value={model.provider === "cloud" ? model.model : "local"}
						onChange={(ev) =>
							e.edit({
								op: "configure",
								agent: a.id,
								model: { provider: "cloud", model: ev.target.value },
							})
						}
					>
						<optgroup label="Cloud">
							{models
								.filter((m) => !m.legacy || m.id === model.model)
								.map(({ id, name: title }) => (
									<option value={id} key={id}>
										{title}
									</option>
								))}
						</optgroup>
						<optgroup label="ChatGPT subscription · Mac">
							<option value="local" disabled>
								{model.provider === "chatgpt"
									? model.model
									: "Choose in the Mac app"}
							</option>
						</optgroup>
					</select>
					{!floating && (
						<IconButton
							icon={PanelRight}
							active={summary}
							label="Toggle summary"
							onClick={() => toggle(!summary)}
						/>
					)}
					<IconButton
						icon={floating ? Maximize2 : PictureInPicture2}
						label={floating ? "Open chat tab" : "Float over canvas"}
						onClick={() => e.openAgent(a.id, !floating)}
					/>
					<IconButton
						icon={X}
						label="Return to canvas"
						onClick={() => e.openAgent()}
					/>
				</div>
				{edit ? (
					<Profile a={a} finish={() => editing(false)} />
				) : (
					<>
						<div
							className="thread"
							ref={scroll}
							onScroll={(ev) => {
								const t = ev.currentTarget;
								follow.current =
									t.scrollHeight - t.clientHeight - t.scrollTop < 42;
							}}
						>
							{!a.notes.length ? (
								<div className="conversation-start">
									<Avatar
										seed={a.avatar}
										size={floating ? 62 : 112}
										agent={a.id}
									/>
									<h2>
										{a.trainer ? "What should I learn?" : "What are we making?"}
									</h2>
									<p>
										{a.trainer
											? "Select a design and describe what you’d change. I’ll update the guide and check a fresh design."
											: "Describe a new design or select something on the canvas to change."}
									</p>
								</div>
							) : (
								<div className="messages">
									{a.notes.map((note, i) => (
										<Message
											key={`${a.id}.${i}`}
											agent={a}
											index={i}
											note={note}
										/>
									))}
								</div>
							)}
						</div>
						<form
							className="composer"
							onSubmit={(ev) => {
								ev.preventDefault();
								if (e.prompt(a.id, text, undefined, send)) {
									follow.current = true;
									write("");
								}
							}}
						>
							{info && <p className="subtle">{info}</p>}
							<div className="compose-box">
								<textarea
									ref={composer}
									aria-label={`Message ${a.name}`}
									rows={floating ? 2 : 3}
									placeholder={
										a.trainer ? "Give feedback…" : `Message ${a.name}…`
									}
									value={text}
									onChange={(ev) => write(ev.target.value)}
									onKeyDown={(ev) => {
										if (
											ev.key === "Enter" &&
											!ev.shiftKey &&
											!ev.nativeEvent.isComposing &&
											window.innerWidth >= 860
										) {
											ev.preventDefault();
											ev.currentTarget.form?.requestSubmit();
										}
									}}
								/>
								<div className="compose-actions">
									<fieldset className="role-picker" aria-label="Agent mode">
										{([false, true] as const).map((trainer) => (
											<IconButton
												key={String(trainer)}
												label={trainer ? "Trainer" : "Designer"}
												icon={trainer ? GraduationCap : PenTool}
												active={a.trainer === trainer}
												onClick={() => {
													if (a.trainer !== trainer)
														e.edit({ op: "configure", agent: a.id, trainer });
													composer.current?.focus();
												}}
											/>
										))}
									</fieldset>
									<div className="spacer" />
									<Reference />
									<button
										type="submit"
										className="accent"
										title={send ? "Send message" : "Save note"}
										disabled={!text.trim()}
										aria-label={send ? "Send message" : "Save note"}
									>
										<ArrowUp size={19} />
									</button>
								</div>
							</div>
						</form>
					</>
				)}
			</div>
			{!floating && summary && <ChatSummary close={() => toggle(false)} />}
		</section>
	);
}
export function Comment({ point, thread }: { point: Point; thread?: number }) {
	const { e, s } = useEditor();
	const [target, setTarget] = useState(() => e.commentRecipient);
	const agent = thread
		? s.doc.agents?.find((a) => a.notes.some((n) => n.pin?.id === thread))
		: (s.doc.agents?.find((a) => a.id === target) ??
			s.doc.agents?.find((a) => a.id === e.commentRecipient));
	const index =
		thread && agent ? agent.notes.findIndex((n) => n.pin?.id === thread) : -1;
	const note = agent?.notes[index];
	const [text, write] = useState("");
	const send = !!e.room && (!agent || canRun(agent, true));
	const status =
		agent && thread
			? s.cloud?.messages.get(`${agent.id}.${index}`)?.status
			: undefined;
	const running = status === "running" || status === "starting";
	function submit() {
		const id = agent?.id ?? e.newAgent(false);
		if (!id) return;
		if (thread) {
			if (!e.edit({ op: "reply", id: thread, text: text.trim() })) return;
			if (send) e.run(id, index);
		} else if (!e.prompt(id, text, point, send)) return;
		e.ui({
			dialog: undefined,
			showPins: true,
			tool: "select",
			agent: undefined,
			side: undefined,
		});
		if (send) e.openAgent(id, true);
	}
	return (
		<Window title={thread ? "Comment" : "Leave a comment"}>
			<form
				onSubmit={(ev) => {
					ev.preventDefault();
					if (text.trim() && !running) submit();
				}}
			>
				<div className="comment-target">
					<Avatar seed={agent?.avatar ?? 0} size={25} />
					{thread || !s.doc.agents?.length ? (
						<strong>{agent?.name ?? "Pip"}</strong>
					) : (
						<select
							aria-label="Send to agent"
							value={agent?.id}
							onChange={(ev) => setTarget(Number(ev.target.value))}
						>
							{s.doc.agents?.map((a) => (
								<option key={a.id} value={a.id}>
									{a.name}
									{a.trainer ? " · Trainer" : ""}
								</option>
							))}
						</select>
					)}
					<div className="spacer" />
					{thread && note?.pin ? (
						<button
							type="button"
							onClick={() => {
								if (
									e.apply("resolve_comment", {
										id: thread,
										resolved: !note.pin?.resolved,
									})
								)
									e.dialog();
							}}
						>
							<CircleCheck size={15} />
							{note.pin.resolved ? "Reopen" : "Resolve"}
						</button>
					) : (
						<small>
							{Math.round(point.x)}, {Math.round(point.y)}
						</small>
					)}
				</div>
				{note && agent && (
					<Message agent={agent} index={index} note={note} inThread />
				)}
				{thread && !note ? (
					<p>This comment is no longer available.</p>
				) : (
					<>
						<textarea
							aria-label="Comment text"
							placeholder={
								thread ? "Write a reply…" : "What should change here?"
							}
							rows={3}
							onKeyDown={(ev) => {
								if (ev.key === "Enter" && (ev.ctrlKey || ev.metaKey))
									ev.currentTarget.form?.requestSubmit();
							}}
							value={text}
							onChange={(ev) => write(ev.target.value)}
						/>
						{!send && agent && (
							<p className="subtle">{hint(agent, !!e.room, !!e.local)}</p>
						)}
						<Confirm
							disabled={!text.trim() || running}
							label={
								send
									? `Send to ${agent?.name ?? "Pip"}`
									: thread
										? "Reply"
										: "Save comment"
							}
						/>
					</>
				)}
			</form>
		</Window>
	);
}
