import { createHash, randomUUID } from "node:crypto";
import { frames, runs, usage } from "@agent-canvas/db/schema/projects";
import { CanvasError } from "@agent-canvas/runner/canvas";
import {
	type Checkpoint,
	continueRun,
	type Run,
} from "@agent-canvas/runner/runner";
import { and, desc, eq, gt, lt, sql } from "drizzle-orm";
import { start } from "workflow/api";
import { HookConflictError } from "workflow/errors";
import { db } from "@/services";
import { designWorkflow } from "@/workflows/design";
import { HttpError } from "./errors";
import { getProject, projectInfo } from "./projects";

export type RunRequest = {
	baseRevision: number;
	agentId: number;
	note: number;
};
const HOURLY_LIMIT = 12;

async function budget(ownerId: string) {
	const hour = Math.floor(Date.now() / 3600000);
	const [row] = await db
		.insert(usage)
		.values({ ownerId, hour, count: 1 })
		.onConflictDoUpdate({
			target: usage.ownerId,
			set: {
				hour,
				count: sql`case when ${usage.hour} = ${hour} then ${usage.count} + 1 else 1 end`,
			},
		})
		.returning({ count: usage.count });
	if (!row || row.count > HOURLY_LIMIT)
		throw new HttpError(
			429,
			"Hourly agent limit reached. Your changes are saved.",
		);
}

const fields = {
	id: runs.id,
	status: runs.status,
	phase: runs.phase,
	step: runs.step,
	baseRevision: runs.baseRevision,
	agentId: runs.agentId,
	note: runs.note,
	revision: runs.resultRevision,
	updatedAt: runs.updatedAt,
};
export async function runStatus(
	ownerId: string,
	projectId: string,
	id: string,
) {
	await projectInfo(ownerId, projectId);
	const [row] = await db
		.select(fields)
		.from(runs)
		.where(and(eq(runs.projectId, projectId), eq(runs.id, id)));
	if (!row) throw new HttpError(404, "Run not found.");
	return row;
}
export async function recentRuns(ownerId: string, projectId: string) {
	await projectInfo(ownerId, projectId);
	return db
		.select(fields)
		.from(runs)
		.where(eq(runs.projectId, projectId))
		.orderBy(desc(runs.updatedAt))
		.limit(12);
}

export async function readFrames(
	projectId: string,
	id: string,
	sequence: number,
) {
	return db
		.select({ sequence: frames.sequence, data: frames.data })
		.from(frames)
		.innerJoin(runs, eq(frames.runId, runs.id))
		.where(
			and(
				eq(runs.projectId, projectId),
				eq(frames.runId, id),
				gt(frames.sequence, sequence),
			),
		)
		.orderBy(frames.sequence)
		.limit(100);
}

function identity(projectId: string, input: RunRequest) {
	// Two clients requesting the very same answer on the same revision share a job.
	const hex = createHash("sha256")
		.update(
			JSON.stringify([
				projectId,
				input.baseRevision,
				input.agentId,
				input.note,
			]),
		)
		.digest("hex");
	return [
		hex.slice(0, 8),
		hex.slice(8, 12),
		`8${hex.slice(13, 16)}`,
		`a${hex.slice(17, 20)}`,
		hex.slice(20, 32),
	].join("-");
}

export async function runAgent(
	ownerId: string,
	projectId: string,
	input: RunRequest,
) {
	const id = identity(projectId, input);
	const project = await getProject(ownerId, projectId);
	const [prior] = await db
		.select()
		.from(runs)
		.where(and(eq(runs.projectId, projectId), eq(runs.id, id)));
	if (
		prior?.status === "complete" ||
		prior?.status === "paused" ||
		(prior?.status === "running" && prior.workflowId)
	)
		return runStatus(ownerId, projectId, id);
	if (!prior && project.revision !== input.baseRevision)
		throw new HttpError(409, "Refresh the cloud copy first.", {
			revision: project.revision,
		});
	if (prior?.status === "conflict")
		throw new HttpError(
			409,
			"This message changed. Retry from your current canvas.",
		);
	let record = prior;
	if (!record) {
		let run: Run;
		try {
			const note = project.document.agents?.find((a) => a.id === input.agentId)
				?.notes?.[input.note];
			let checkpoint: Checkpoint | undefined;
			let changed = false;
			if (
				note?.pause &&
				/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i.test(note.pause.key)
			) {
				// A client-provided key cannot grant access to any other project or turn.
				const [saved] = await db
					.select({ brief: runs.brief, revision: runs.resultRevision })
					.from(runs)
					.where(
						and(
							eq(runs.id, note.pause.key),
							eq(runs.projectId, projectId),
							eq(runs.agentId, String(input.agentId)),
							eq(runs.note, input.note),
							eq(runs.status, "paused"),
						),
					);
				if (saved?.brief) {
					checkpoint = JSON.parse(saved.brief);
					changed = saved.revision !== project.revision;
				}
			}
			run = continueRun(
				project.document,
				input.agentId,
				input.note,
				false,
				checkpoint,
				changed,
			);
		} catch (e) {
			if (e instanceof CanvasError) throw new HttpError(422, e.message);
			throw e;
		}
		const { draft, ...state } = run;
		await budget(ownerId);
		const [created] = await db
			.insert(runs)
			.values({
				id,
				projectId,
				baseRevision: input.baseRevision,
				agentId: run.agentId,
				note: run.note,
				status: "running",
				phase: run.phase,
				draft: JSON.stringify(draft),
				brief: JSON.stringify(state),
			})
			.onConflictDoNothing()
			.returning();
		if (!created) return runStatus(ownerId, projectId, id);
		record = created;
		// The new row now owns its copy of the private model state.
		const priorKey = project.document.agents?.find(
			(a) => a.id === input.agentId,
		)?.notes?.[input.note]?.pause?.key;
		if (priorKey)
			await db
				.update(runs)
				.set({ brief: null })
				.where(
					and(
						eq(runs.projectId, projectId),
						eq(runs.agentId, run.agentId),
						eq(runs.note, run.note),
						eq(runs.status, "paused"),
						sql`${runs.id}::text = ${priorKey}`,
					),
				);
		// Keep a short reconnect window. Completed chats live on the canvas.
		await db
			.delete(frames)
			.where(
				and(
					lt(frames.createdAt, new Date(Date.now() - 86_400_000)),
					sql`${frames.runId} in (select id from agent_run where project_id=${projectId}::uuid and status in ('complete','paused'))`,
				),
			);
	} else if (record.status === "failed") {
		await budget(ownerId);
		const [resumed] = await db
			.update(runs)
			.set({
				status: "running",
				ticket: randomUUID(),
				workflowId: null,
				updatedAt: new Date(),
			})
			.where(and(eq(runs.id, id), eq(runs.status, "failed")))
			.returning();
		if (!resumed) return runStatus(ownerId, projectId, id);
		record = resumed;
	}
	const ticket = record.ticket;
	try {
		let workflowId: string;
		try {
			const workflow = await start(designWorkflow, [id, ticket, record.step], {
				hook: { token: `design-${ticket}` },
			});
			workflowId = workflow.runId;
		} catch (e) {
			if (!HookConflictError.is(e) || !e.conflictingRunId) throw e;
			workflowId = e.conflictingRunId;
		}
		await db
			.update(runs)
			.set({ workflowId })
			.where(and(eq(runs.id, id), eq(runs.ticket, ticket)));
	} catch {
		await db
			.update(runs)
			.set({ status: "failed", updatedAt: new Date() })
			.where(
				and(
					eq(runs.id, id),
					eq(runs.ticket, ticket),
					eq(runs.status, "running"),
				),
			);
		throw new HttpError(
			503,
			"Unable to start this run. Your message is saved.",
		);
	}
	return runStatus(ownerId, projectId, id);
}
