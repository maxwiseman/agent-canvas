import {
	index,
	integer,
	pgTable,
	primaryKey,
	text,
	timestamp,
	uniqueIndex,
	uuid,
} from "drizzle-orm/pg-core";
import { user } from "./auth";

const owner = () =>
	text("owner_id")
		.notNull()
		.references(() => user.id, { onDelete: "cascade" });
const created = () =>
	timestamp("created_at", { withTimezone: true }).defaultNow().notNull();

// Keep the document in native wire format. The Rust validator owns its schema.
// Only the current head is updated in place, conditional on its base revision.
export const projects = pgTable(
	"project",
	{
		id: uuid("id").primaryKey(),
		ownerId: owner(),
		name: text("name").notNull(),
		document: text("document").notNull(),
		revision: integer("revision").default(1).notNull(),
		mutationId: uuid("mutation_id").notNull(),
		createdAt: created(),
		// Opened by an editor. A sync, thumbnail read or agent edit must not reorder Recents.
		openedAt: timestamp("opened_at", { withTimezone: true }),
		updatedAt: timestamp("updated_at", { withTimezone: true })
			.defaultNow()
			.notNull(),
	},
	(t) => [index("project_owner_updated").on(t.ownerId, t.updatedAt)],
);

// Each image is split into immutable pieces. Identical copies in one user's
// projects share storage. A hash is never an access token.
export const chunks = pgTable(
	"asset_chunk",
	{
		ownerId: owner(),
		hash: text("hash").notNull(),
		content: text("content").notNull(),
		createdAt: created(),
	},
	(t) => [primaryKey({ columns: [t.ownerId, t.hash] })],
);

export const runs = pgTable(
	"agent_run",
	{
		id: uuid("id").primaryKey().defaultRandom(),
		projectId: uuid("project_id")
			.notNull()
			.references(() => projects.id, { onDelete: "cascade" }),
		baseRevision: integer("base_revision").notNull(),
		agentId: text("agent_id").notNull(),
		note: integer("note").notNull(),
		// A renewed lease makes old attempts harmless when a run is resumed.
		ticket: uuid("ticket").defaultRandom().notNull().unique(),
		workflowId: text("workflow_id"),
		resultRevision: integer("result_revision"),
		updatedAt: timestamp("updated_at", { withTimezone: true })
			.defaultNow()
			.notNull(),
		phase: text("phase").$type<"designer" | "trainer" | "trial">().notNull(),
		status: text("status")
			.$type<"running" | "complete" | "failed" | "conflict" | "paused">()
			.notNull(),
		draft: text("draft"),
		brief: text("brief"),
		step: integer("step").notNull().default(0),
		createdAt: created(),
	},
	(t) => [
		index("run_project_revision").on(t.projectId, t.baseRevision),
		index("run_created").on(t.createdAt),
	],
);

// Per-user fixed windows are incremented atomically across server instances.
export const usage = pgTable("agent_usage", {
	ownerId: owner().primaryKey(),
	hour: integer("hour").notNull(),
	count: integer("count").notNull(),
});

// The head, revision and journal entry commit in the same SQL statement.
// Each checkpoint contains a validated compact manifest with image references.
export const changes = pgTable(
	"project_change",
	{
		projectId: uuid("project_id")
			.notNull()
			.references(() => projects.id, { onDelete: "cascade" }),
		revision: integer("revision").notNull(),
		mutationId: uuid("mutation_id").notNull(),
		baseRevision: integer("base_revision").notNull(),
		digest: text("digest").notNull(),
		actor: text("actor").notNull(),
		operations: text("operations").notNull(),
		snapshot: text("snapshot"),
		createdAt: created(),
	},
	(t) => [
		primaryKey({ columns: [t.projectId, t.revision] }),
		uniqueIndex("project_mutation").on(t.projectId, t.mutationId),
	],
);

// Short-lived, visible UI chunks only. Durable conversation lives in the project.
export const frames = pgTable(
	"agent_frame",
	{
		runId: uuid("run_id")
			.notNull()
			.references(() => runs.id, { onDelete: "cascade" }),
		sequence: integer("sequence").notNull(),
		data: text("data").notNull(),
		createdAt: created(),
	},
	(t) => [primaryKey({ columns: [t.runId, t.sequence] })],
);
