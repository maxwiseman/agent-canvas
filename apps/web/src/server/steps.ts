import { frames, projects, runs } from "@agent-canvas/db/schema/projects";
import { advance, type Run } from "@agent-canvas/runner/runner";
import type { UIMessageChunk } from "ai";
import { and, eq, sql } from "drizzle-orm";
import { db } from "@/services";
import { agentCanvas, validate } from "./canvas";
import { HttpError } from "./errors";
import { previewFor } from "./preview";
import { difference, saveProject, versionAt } from "./projects";

const active = (id: string, ticket: string) =>
	and(eq(runs.id, id), eq(runs.ticket, ticket), eq(runs.status, "running"));

export async function failRun(id: string, ticket: string) {
	"use step";
	await db
		.update(runs)
		.set({ status: "failed", updatedAt: new Date() })
		.where(active(id, ticket));
}

// Coalesce small model deltas without holding up the first visible response.
// Only user-visible text and tool activity are replayed on the socket.
async function publisher(id: string, ticket: string, step: number) {
	const [head] = await db
		.select({ seq: sql<number>`coalesce(max(${frames.sequence}),-1)` })
		.from(frames)
		.where(eq(frames.runId, id));
	let seq = Number(head?.seq ?? -1) + 1;
	let last = 0;
	let pending: UIMessageChunk[] = [];
	async function flush() {
		if (!pending.length) return;
		const data = JSON.stringify(pending);
		await db.execute(sql`
      insert into agent_frame(run_id,sequence,data)
      select r.id,${seq}::int+chunk.ord-1,chunk.value::text
      from agent_run r cross join json_array_elements(${data}::json) with ordinality as chunk(value,ord)
      where r.id=${id}::uuid and r.ticket=${ticket}::uuid and r.step=${step} and r.status='running'
      on conflict do nothing`);
		seq += pending.length;
		last = Date.now();
		pending = [];
	}
	async function emit(chunk: UIMessageChunk) {
		const old = pending.at(-1);
		if (
			chunk.type === "text-delta" &&
			old?.type === "text-delta" &&
			chunk.id === old.id
		) {
			old.delta += chunk.delta;
		} else pending.push(chunk);
		if (Date.now() - last >= 150 || pending.length > 12) await flush();
	}
	return { emit, flush };
}

async function perform(id: string, ticket: string, expected: number) {
	const [record] = await db
		.select({ row: runs, user: projects.ownerId })
		.from(runs)
		.innerJoin(projects, eq(projects.id, runs.projectId))
		.where(active(id, ticket));
	if (!record) return true;
	const { row, user } = record;
	// A repeated workflow delivery cannot replay committed edits.
	if (row.step > expected) return false;
	if (row.step !== expected || !row.draft || !row.brief)
		throw new Error("Missing run state.");
	const run: Run = { ...JSON.parse(row.brief), draft: JSON.parse(row.draft) };
	if (run.local || run.step !== expected) throw new Error("Invalid run state.");
	if (run.done || run.pause) {
		const base = await versionAt(user, row.projectId, row.baseRevision);
		const edits = difference(base.document, run.draft);
		try {
			const saved = await saveProject(
				user,
				{
					id: row.projectId,
					baseRevision: row.baseRevision,
					mutationId: id,
					changes: edits,
				},
				`agent:${run.agentId}`,
			);
			await db
				.update(runs)
				.set({
					status: run.pause ? "paused" : "complete",
					resultRevision: saved.revision,
					updatedAt: new Date(),
					brief: run.pause ? row.brief : null,
					draft: null,
				})
				.where(active(id, ticket));
			console.info("Design task saved", {
				phase: run.phase,
				step: run.step,
				stop: run.pause?.reason ?? "complete",
				inputTokens: run.inputTokens,
				outputTokens: run.outputTokens,
			});
		} catch (e) {
			if (!(e instanceof HttpError && e.status === 409)) throw e;
			// The conflicting design remains available for review alongside the
			// latest version of the project. Never overwrite a newer user edit.
			await db
				.update(runs)
				.set({ status: "conflict", updatedAt: new Date(), brief: null })
				.where(active(id, ticket));
		}
		return true;
	}

	const output = await publisher(id, ticket, expected);
	await output.emit({
		type: "data-activity",
		data: {
			phase: run.phase,
			step: run.step,
			attempt: run.attempt,
			reset: true,
			traceLength: run.trace?.length ?? 0,
		},
	});
	const { draft, ...state } = await advance(run, {
		canvas: agentCanvas,
		render: previewFor(user),
		pauseKey: id,
		emit: output.emit,
		signal: AbortSignal.timeout(180000),
	});
	await output.flush();
	const checked = validate(draft);
	await db
		.update(runs)
		.set({
			phase: state.phase,
			step: state.step,
			draft: checked.encoded,
			brief: JSON.stringify(state),
			updatedAt: new Date(),
		})
		.where(and(active(id, ticket), eq(runs.step, expected)));
	return false;
}

export async function checkpoint(id: string, ticket: string, expected: number) {
	"use step";
	try {
		return await perform(id, ticket, expected);
	} catch (e) {
		// Provider and database error objects can contain the entire project.
		const status = e instanceof HttpError ? e.status : undefined;
		console.warn(
			"Design checkpoint interrupted",
			expected,
			e instanceof Error ? e.name : "unknown",
			status,
		);
		throw new Error("Design checkpoint interrupted.");
	}
}
checkpoint.maxRetries = 1;
