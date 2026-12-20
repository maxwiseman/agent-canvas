import {
	isStepCount,
	type LanguageModel,
	type ModelMessage,
	ToolLoopAgent,
	type UIMessageChunk,
} from "ai";
import { type Canvas, CanvasError, type Engine } from "./canvas";
import { getNote, guide, prompt } from "./context";
import { instructions, onboardingInstructions } from "./instructions";
import { defaultModel, prices as hosted } from "./models";
import { designTools, type Submission } from "./tools";
import {
	importingBrand,
	modelInput,
	type Preview,
	type Renderer,
} from "./vision";

export type Phase = "designer" | "trainer" | "trial";
export type Run = {
	version: 1;
	agentId: string;
	note: number;
	model: string;
	local: boolean;
	draft: Canvas;
	initialId: number;
	firstId: number;
	phase: Phase;
	step: number;
	phaseStep: number;
	attempt: number;
	inputTokens: number;
	outputTokens: number;
	history: ModelMessage[];
	views?: Preview[];
	brief?: {
		lesson: { example: number; rule: unknown; brief: string; feedback: string };
		product: string;
		issues?: unknown;
	};
	done: boolean;
};

export function startRun(
	doc: Canvas,
	agentId: number,
	noteIndex: number,
	local: boolean,
): Run {
	const { agent, note } = getNote(doc, String(agentId), noteIndex);
	const model = agent.model?.model ?? defaultModel;
	if (local !== (agent.model?.provider === "chatgpt"))
		throw new CanvasError("This model runs on the other host.");
	if (!local && !hosted.has(model))
		throw new CanvasError("Choose an available cloud model.");
	if (note.answer || note.pin?.resolved || note.pin?.replies.at(-1)?.from_agent)
		throw new CanvasError("Already answered.");
	// Allocate a distinct ID range so incoming agent layers are independent
	// of nodes being drawn on a Mac while the model is working.
	const firstId =
		doc.next_id +
		1_000_000 +
		(crypto.getRandomValues(new Uint32Array(1))[0] ?? 0);
	if (!Number.isSafeInteger(firstId + 100_000))
		throw new CanvasError("The document has exhausted its ID range.");
	return {
		version: 1,
		local,
		agentId: String(agentId),
		note: noteIndex,
		model,
		draft: { ...doc, next_id: firstId },
		initialId: doc.next_id,
		firstId,
		phase: agent.trainer ? "trainer" : "designer",
		step: 0,
		phaseStep: 0,
		attempt: 1,
		history: [],
		inputTokens: 0,
		outputTokens: 0,
		done: false,
	};
}

function begin(run: Run, phase: Phase) {
	run.phase = phase;
	run.phaseStep = 0;
	run.history = [];
	delete run.views;
	run.inputTokens = 0;
	run.outputTokens = 0;
}

function finish(run: Run, text: string) {
	const { note } = getNote(run.draft, run.agentId, run.note);
	const reply =
		text.trim().slice(0, 12000) || "I finished reviewing this design.";
	if (note.pin) note.pin.replies.push({ text: reply, from_agent: true });
	else note.answer = reply;
	if (run.draft.next_id === run.firstId) run.draft.next_id = run.initialId;
	run.done = true;
	run.history = [];
	delete run.views;
	delete run.brief;
}

function exhausted(run: Run) {
	const [input, output] = hosted.get(run.model) ?? [0, 0];
	return (
		run.phaseStep >= 8 ||
		run.inputTokens >= 80_000 ||
		run.outputTokens >= 9000 ||
		(!run.local &&
			input * run.inputTokens + output * run.outputTokens >= 250_000)
	);
}

export type Emit = (chunk: UIMessageChunk) => void | Promise<void>;
export type Runtime = {
	canvas: Engine;
	render?: Renderer;
	model?: LanguageModel;
	emit?: Emit;
	signal?: AbortSignal;
};

// One SDK model step and its ordered tool calls form a replayable checkpoint.
// The host persists the returned state atomically. All tools work on the draft,
// so restarting an interrupted step cannot duplicate an edit on the canvas.
export async function advance(
	saved: Run,
	{ canvas, render, model, emit, signal }: Runtime,
): Promise<Run> {
	if (saved.done) return saved;
	if (saved.version !== 1)
		throw new CanvasError("This checkpoint requires a newer runner.");
	if (saved.local && !model)
		throw new CanvasError("Connect ChatGPT on this Mac.");
	if (!saved.local && !hosted.has(saved.model))
		throw new CanvasError("Unknown hosted model.");
	const run = structuredClone(saved);
	const submission: Submission = {};
	if (!run.history.length)
		run.history = [{ role: "user", content: prompt(run) }];
	const allTools = designTools(run, canvas, submission);
	const onboarding = importingBrand(run);
	const tools =
		onboarding && allTools.write_guide
			? { write_guide: allTools.write_guide }
			: allTools;
	const messagesForStep = await modelInput(run, render);
	delete run.views;
	let failed = false;
	const agent = new ToolLoopAgent({
		model: model ?? run.model,
		instructions: `${instructions}\n\n${guide(run.draft)}${onboarding ? `\n\n${onboardingInstructions}` : ""}`,
		tools,
		...(onboarding ? { toolChoice: "required" as const } : {}),
		toolCallConcurrency: 1,
		stopWhen: isStepCount(1),
		maxRetries: 0,
		...(run.local
			? {
					providerOptions: {
						openai: {
							store: false,
							systemMessageMode: "developer",
							include: ["reasoning.encrypted_content"],
						},
					},
				}
			: { maxOutputTokens: Math.min(6000, 9000 - run.outputTokens) }),
		onError: () => {
			failed = true;
		},
	});
	const stream = await agent.stream({
		messages: messagesForStep,
		abortSignal: signal,
		timeout: 175_000,
	});
	// Publish only visible assistant text and tool names. Keep hidden reasoning,
	// model metadata, tool arguments and project data out of the room stream.
	for await (const chunk of stream.toUIMessageStream({
		sendReasoning: false,
		sendSources: false,
	})) {
		if (chunk.type === "error" || chunk.type === "abort") failed = true;
		if (
			chunk.type === "text-delta" ||
			chunk.type === "text-start" ||
			chunk.type === "text-end"
		) {
			if (run.phase !== "trial") await emit?.(chunk);
		} else if (chunk.type === "tool-input-start") {
			await emit?.({
				type: "data-activity",
				data: { tool: chunk.toolName, phase: run.phase, attempt: run.attempt },
			});
		}
	}
	if (failed || signal?.aborted)
		throw new Error("The model stream was interrupted.");
	const [text, messages, usage, reason, calls] = await Promise.all([
		stream.text,
		stream.responseMessages,
		stream.totalUsage,
		stream.finishReason,
		stream.toolCalls,
	]);
	if (reason === "error" || reason === "length" || reason === "content-filter")
		throw new Error("Incomplete model response.");
	run.step++;
	run.phaseStep++;
	run.inputTokens += usage.inputTokens ?? 0;
	run.outputTokens += usage.outputTokens ?? 0;
	if (onboarding && submission.guide) {
		finish(
			run,
			"I created the **design guide** from the imported brand assets. You can review and edit it in the project’s design guide.",
		);
	} else if (submission.lesson) {
		begin(run, "trial");
	} else if (submission.trial && run.brief) {
		const { passed, reproduced, issues } = submission.trial;
		if (passed) {
			const product = run.brief.product.replaceAll("_", " ");
			finish(
				run,
				"I updated the guide and verified the new rule on a fresh " +
					product +
					" in " +
					run.attempt +
					(run.attempt === 1 ? " trial." : " trials."),
			);
		} else if (!reproduced) {
			finish(
				run,
				"I kept the guide and fresh design for review. The check couldn’t verify the original issue.",
			);
		} else if (run.attempt === 3) {
			finish(
				run,
				"I kept the revised guide and latest design for review. The check still needs attention after three trials.",
			);
		} else {
			run.brief.issues = issues;
			run.attempt++;
			begin(run, "trainer");
		}
	} else if (calls.length && !exhausted(run)) {
		run.history.push(...messages);
	} else if (run.phase === "trial") {
		finish(
			run,
			"I saved the guide and rule. The designer didn’t submit a fresh design, so the lesson still needs review.",
		);
	} else if (importingBrand(run) && !run.draft.design_md.trim()) {
		throw new Error("Guide generation did not complete.");
	} else if (calls.length) {
		finish(
			run,
			"I kept the edits so far. I reached the run limit before finishing.",
		);
	} else {
		if (!text.trim()) throw new Error("The model returned no answer.");
		finish(run, text);
	}
	return run;
}
