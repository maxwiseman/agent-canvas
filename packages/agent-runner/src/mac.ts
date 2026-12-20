// An on-demand helper. The parent process owns consent, Keychain access,
// the fixed OpenAI endpoint, checkpoints, and all I/O outside this pipe.
import { readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { createOpenAI } from "@ai-sdk/openai";
import binary from "../../../apps/web/public/canvas.wasm" with { type: "file" };
import { engine } from "./canvas";
import { advance, continueRun, type Run } from "./runner";

const input = createInterface({
	input: process.stdin,
	crlfDelay: Number.POSITIVE_INFINITY,
	terminal: false,
});
const lines = input[Symbol.asyncIterator]();
async function receive() {
	const line = await lines.next();
	if (line.done) throw new Error("Parent disconnected.");
	return JSON.parse(line.value);
}
function send(value: unknown) {
	process.stdout.write(`${JSON.stringify(value)}\n`);
}

async function main() {
	const init = await receive();
	const canvas = engine(readFileSync(binary));
	const note = init.document.agents?.find(
		(a: { id: number }) => a.id === init.agentId,
	)?.notes?.[init.note];
	const resume = init.resume;
	let run: Run =
		resume && (!resume.pause || resume.pause.key !== note?.pause?.key)
			? resume
			: continueRun(init.document, init.agentId, init.note, true, resume);
	if (
		!run.local ||
		run.model !== init.model ||
		run.agentId !== String(init.agentId) ||
		run.note !== init.note
	)
		throw new Error("Mismatched local run.");

	// The SDK builds and parses Responses messages. The transport conveys
	// only the request body over stdio. The helper never receives credentials.
	const openai = createOpenAI({
		apiKey: "handled-by-native-host",
		fetch: async (url, options) => {
			if (
				String(url) !== "https://api.openai.com/v1/responses" ||
				options?.method !== "POST" ||
				typeof options.body !== "string"
			)
				throw new Error("Unsupported model operation.");
			send({ type: "request", body: JSON.parse(options.body) });
			const res = await receive();
			if (typeof res.stream !== "string")
				throw new Error("Missing model stream.");
			return new Response(res.stream, {
				headers: { "content-type": "text/event-stream" },
			});
		},
	});
	while (!run.done && !run.pause) {
		if (run.step >= 48) throw new Error("Run limit reached.");
		send({
			type: "phase",
			phase: run.phase,
			attempt: run.attempt,
			step: run.step,
			trace: run.trace ?? [],
		});
		run = await advance(run, {
			canvas,
			model: openai.responses(run.model),
			emit: (chunk) => {
				if (chunk.type === "data-activity")
					send({ type: "activity", ...(chunk.data as object) });
			},
			render: async (document, view, edge) => {
				send({ type: "preview", document, view, edge });
				const result = await receive();
				if (typeof result.image !== "string")
					throw new Error("Missing preview.");
				return {
					data: result.image,
					mediaType: result.pdf === true ? "application/pdf" : "image/png",
				};
			},
		});
		send({ type: "checkpoint", state: run });
		// Wait until the parent has durably stored the checkpoint.
		if ((await receive()).saved !== true)
			throw new Error("Checkpoint interrupted.");
	}
	send({ type: "result", document: run.draft });
}

try {
	await main();
} catch {
	send({ type: "error" });
	process.exitCode = 1;
} finally {
	input.close();
	process.stdin.unref();
}
