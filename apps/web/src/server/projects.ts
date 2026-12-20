import { createHash } from "node:crypto";
import { changes, chunks, projects } from "@agent-canvas/db/schema/projects";
import { and, asc, desc, eq, gt, inArray, lte, sql } from "drizzle-orm";
import { db } from "@/services";
import {
	type Canvas,
	canvas,
	MAX_DOCUMENT,
	MAX_MANIFEST,
	validate,
} from "./canvas";
import { HttpError } from "./errors";

const metadata = {
	id: projects.id,
	name: projects.name,
	revision: projects.revision,
	updatedAt: projects.updatedAt,
};
const owned = (ownerId: string, id: string) =>
	and(eq(projects.ownerId, ownerId), eq(projects.id, id));

export async function listProjects(user: string) {
	return db
		.select({ ...metadata, openedAt: projects.openedAt })
		.from(projects)
		.where(eq(projects.ownerId, user))
		.orderBy(
			sql`${projects.openedAt} desc nulls last`,
			desc(projects.updatedAt),
			desc(projects.id),
		);
}

export async function getProject(user: string, id: string) {
	const [project] = await db
		.select({ ...metadata, document: projects.document })
		.from(projects)
		.where(owned(user, id));
	if (!project) throw new HttpError(404, "Project not found.");
	return { ...project, document: JSON.parse(project.document) as Canvas };
}

export async function projectInfo(user: string, id: string) {
	const [project] = await db
		.select(metadata)
		.from(projects)
		.where(owned(user, id));
	if (!project) throw new HttpError(404, "Project not found.");
	return project;
}

async function checkAssets(user: string, hashes: string[], size: number) {
	if (!hashes.length) return;
	if (hashes.length > 2048)
		throw new HttpError(413, "Too many embedded image parts.");
	const rows = await db
		.select({
			hash: chunks.hash,
			size: sql<number>`octet_length(${chunks.content})`,
		})
		.from(chunks)
		.where(
			and(eq(chunks.ownerId, user), inArray(chunks.hash, [...new Set(hashes)])),
		);
	let restoredSize = size;
	const byHash = new Map(rows.map((row) => [row.hash, Number(row.size)]));
	for (const hash of hashes) {
		const length = byHash.get(hash);
		if (!length)
			throw new HttpError(422, "An image upload is incomplete.", {
				missing: hash,
			});
		restoredSize += length;
	}
	if (restoredSize > MAX_DOCUMENT)
		throw new HttpError(413, "The restored project would exceed 128 MB.");
}

type ChangeSet = { changes: unknown[] };
export type Mutation = {
	id: string;
	baseRevision: number;
	mutationId: string;
} & ({ document: unknown } | ChangeSet);
export type Actor = "user" | `agent:${string}` | `local:${string}`;

export function difference(original: Canvas, updated: Canvas) {
	const ops = canvas(original, { type: "diff", updated }).changes;
	if (!ops) throw new HttpError(422, "Could not compute changes.");
	return ops;
}

function apply(original: Canvas, ops: unknown[]) {
	const updated = canvas(original, { type: "apply", changes: ops }).document;
	if (!updated) throw new HttpError(422, "Could not apply changes.");
	return updated;
}

export async function versionAt(
	user: string,
	projectId: string,
	revision: number,
) {
	const head = await projectInfo(user, projectId);
	if (head.revision < revision) throw new HttpError(404, "Version not found.");
	const [first] = await db
		.select({ snapshot: changes.snapshot, revision: changes.revision })
		.from(changes)
		.where(
			and(
				eq(changes.projectId, projectId),
				lte(changes.revision, revision),
				sql`${changes.snapshot} is not null`,
			),
		)
		.orderBy(desc(changes.revision))
		.limit(1);
	if (!first?.snapshot) throw new HttpError(404, "Checkpoint is unavailable.");
	let document: Canvas = JSON.parse(first.snapshot);
	if (first.revision !== revision) {
		const tail = await db
			.select({ operations: changes.operations, revision: changes.revision })
			.from(changes)
			.where(
				and(
					eq(changes.projectId, projectId),
					gt(changes.revision, first.revision),
					lte(changes.revision, revision),
				),
			)
			.orderBy(asc(changes.revision));
		if (tail.length !== revision - first.revision)
			throw new HttpError(409, "Version history is incomplete.");
		for (const entry of tail)
			document = apply(document, JSON.parse(entry.operations));
	}
	return { id: projectId, name: document.name, revision, document };
}

// Small batches bound the response when a client has been away. If an edit
// would fill the entire socket frame, fetch a fresh snapshot over HTTPS.
export async function after(user: string, id: string, revision: number) {
	const head = await projectInfo(user, id);
	if (revision === head.revision) return { head, entries: [] };
	if (revision < 1 || revision > head.revision || head.revision - revision > 64)
		return { head, reset: true, entries: [] };
	const rows = await db
		.select({
			revision: changes.revision,
			mutationId: changes.mutationId,
			actor: changes.actor,
			encoded: sql<
				string | null
			>`case when octet_length(${changes.operations}) <= 262144 then ${changes.operations} end`,
		})
		.from(changes)
		.where(
			and(
				eq(changes.projectId, id),
				gt(changes.revision, revision),
				lte(changes.revision, head.revision),
			),
		)
		.orderBy(asc(changes.revision))
		.limit(8);
	if (
		!rows.length ||
		rows.some((row, i) => row.revision !== revision + i + 1 || !row.encoded)
	)
		return { head, reset: true, entries: [] };
	return {
		head,
		entries: rows.map(({ encoded, ...rest }) => ({
			...rest,
			changes: JSON.parse(encoded as string),
		})),
	};
}

async function previous(
	ownerId: string,
	id: string,
	mutationId: string,
	digest: string,
) {
	const [row] = await db
		.select({
			id: projects.id,
			revision: changes.revision,
			digest: changes.digest,
			name: projects.name,
			updatedAt: changes.createdAt,
		})
		.from(changes)
		.innerJoin(projects, eq(projects.id, changes.projectId))
		.where(and(owned(ownerId, id), eq(changes.mutationId, mutationId)));
	if (!row) return;
	if (row.digest !== digest)
		throw new HttpError(409, "This edit ID belongs to another change.");
	return {
		id: row.id,
		name: row.name,
		revision: row.revision,
		updatedAt: row.updatedAt,
	};
}

type HeadRow = {
	id: string;
	name: string;
	revision: number;
	updatedAt: string;
};
export async function saveProject(
	ownerId: string,
	mutation: Mutation,
	actor: Actor = "user",
) {
	const { id, baseRevision, mutationId } = mutation;
	const patch = "changes" in mutation;
	if (patch && baseRevision === 0)
		throw new HttpError(400, "Create the project before sending edits.");
	const digest = createHash("sha256")
		.update(
			JSON.stringify([
				actor,
				baseRevision,
				patch ? mutation.changes : mutation.document,
			]),
		)
		.digest("hex");
	const history = await previous(ownerId, id, mutationId, digest);
	if (history) return history;
	for (let attempt = 0; attempt < 4; attempt++) {
		const head = baseRevision === 0 ? null : await getProject(ownerId, id);
		const revision = head?.revision ?? 0;
		if (revision < baseRevision || (!patch && revision !== baseRevision)) {
			const retry = await previous(ownerId, id, mutationId, digest);
			if (retry) return retry;
			throw new HttpError(409, "A newer copy exists in the cloud.", {
				revision,
			});
		}
		const proposed =
			patch && head
				? apply(head.document, mutation.changes)
				: "document" in mutation
					? mutation.document
					: null;
		const { encoded, name, assets, size, doc } = validate(proposed);
		await checkAssets(ownerId, assets, size);
		const edits = head ? difference(head.document, doc) : [];
		const operations = JSON.stringify(edits);
		const checkpoint =
			!head ||
			(revision + 1) % 20 === 0 ||
			Buffer.byteLength(operations) > MAX_MANIFEST / 2 ||
			edits.length > 5000;
		// A single database statement is both the compare-and-swap and the
		// journal append. No successful head update can lose its replay entry.
		const write = head
			? sql`
      update project set name=${name},document=${encoded},revision=revision+1,
        mutation_id=${mutationId}::uuid,updated_at=now()
      where id=${id}::uuid and owner_id=${ownerId} and revision=${revision}
        and not exists (select 1 from project_change where project_id=${id}::uuid and mutation_id=${mutationId}::uuid)
      returning *`
			: sql`
      insert into project (id,owner_id,name,document,mutation_id)
        values (${id}::uuid,${ownerId},${name},${encoded},${mutationId}::uuid)
        on conflict do nothing returning *`;
		const stored = await db.execute<HeadRow>(sql`
      with saved as (${write}), recorded as (
        insert into project_change(project_id,revision,mutation_id,base_revision,digest,actor,operations,snapshot)
        select id,revision,mutation_id,${baseRevision},${digest},${actor},${operations},
          case when ${checkpoint} then document end from saved returning revision
      )
      select saved.id,saved.name,saved.revision,saved.updated_at as "updatedAt"
        from saved join recorded using (revision)`);
		if (stored.rows[0]) return stored.rows[0];
		const retry = await previous(ownerId, id, mutationId, digest);
		if (retry) return retry;
		if (!head) {
			const existing = await projectInfo(ownerId, id);
			throw new HttpError(409, "A newer copy exists in the cloud.", {
				revision: existing.revision,
			});
		}
	}
	throw new HttpError(
		409,
		"The canvas changed too quickly. Refresh and retry.",
	);
}
// Opening is metadata only. A preview, background pull or socket reconnect
// must neither promote a project nor advance its document revision.
export async function markOpened(user: string, id: string) {
	const [project] = await db
		.update(projects)
		.set({ openedAt: sql`now()` })
		.where(owned(user, id))
		.returning({ ...metadata, openedAt: projects.openedAt });
	if (!project) throw new HttpError(404, "Project not found.");
	return project;
}

type LibraryEdit = {
	baseRevision: number;
	mutationId: string;
	name: string;
} & ({ action: "rename" } | { action: "duplicate"; target: string });

export async function editProject(user: string, id: string, edit: LibraryEdit) {
	const source = await getProject(user, id);
	if (source.revision !== edit.baseRevision)
		throw new HttpError(409, "This project changed. Refresh and try again.");
	const copy = edit.action === "duplicate";
	return saveProject(user, {
		id: copy ? edit.target : id,
		mutationId: edit.mutationId,
		baseRevision: copy ? 0 : source.revision,
		document: { ...source.document, name: edit.name },
	});
}

export async function deleteProject(
	user: string,
	id: string,
	revision: number,
) {
	// Only the observed version may be deleted. History and runs cascade.
	// Content-addressed chunks may still belong to another project.
	const [deleted] = await db
		.delete(projects)
		.where(and(owned(user, id), eq(projects.revision, revision)))
		.returning({ id: projects.id });
	if (!deleted) {
		await projectInfo(user, id);
		throw new HttpError(409, "This project changed. Check it before deleting.");
	}
	return deleted;
}
