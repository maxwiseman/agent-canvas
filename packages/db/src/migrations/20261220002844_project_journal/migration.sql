CREATE TABLE "project_change" (
	"project_id" uuid,
	"revision" integer,
	"mutation_id" uuid NOT NULL,
	"base_revision" integer NOT NULL,
	"digest" text NOT NULL,
	"actor" text NOT NULL,
	"operations" text NOT NULL,
	"snapshot" text,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "project_change_pkey" PRIMARY KEY("project_id","revision")
);
--> statement-breakpoint
CREATE TABLE "agent_frame" (
	"run_id" uuid,
	"sequence" integer,
	"data" text NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "agent_frame_pkey" PRIMARY KEY("run_id","sequence")
);
--> statement-breakpoint
ALTER TABLE "agent_run" ADD COLUMN "workflow_id" text;--> statement-breakpoint
ALTER TABLE "agent_run" ADD COLUMN "result_revision" integer;--> statement-breakpoint
ALTER TABLE "agent_run" ADD COLUMN "updated_at" timestamp with time zone DEFAULT now() NOT NULL;--> statement-breakpoint
CREATE UNIQUE INDEX "project_mutation" ON "project_change" ("project_id","mutation_id");--> statement-breakpoint
ALTER TABLE "project_change" ADD CONSTRAINT "project_change_project_id_project_id_fkey" FOREIGN KEY ("project_id") REFERENCES "project"("id") ON DELETE CASCADE;--> statement-breakpoint
ALTER TABLE "agent_frame" ADD CONSTRAINT "agent_frame_run_id_agent_run_id_fkey" FOREIGN KEY ("run_id") REFERENCES "agent_run"("id") ON DELETE CASCADE;--> statement-breakpoint
INSERT INTO "project_change" ("project_id","revision","mutation_id","base_revision","digest","actor","operations","snapshot")
SELECT "id","revision","mutation_id","revision" - 1,'','user','[]',"document"
FROM "project";
--> statement-breakpoint
-- Route only wakeups through PostgreSQL. An authorized room reads its own
-- committed entries, even if an application instance missed a notification.
CREATE FUNCTION canvas_notify_room() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
  project uuid;
BEGIN
  IF TG_TABLE_NAME = 'agent_frame' THEN
    SELECT project_id INTO project FROM agent_run WHERE id = NEW.run_id;
  ELSE
    project := NEW.project_id;
  END IF;
  PERFORM pg_notify('canvas_updates',json_build_object('project',project,'kind',TG_TABLE_NAME)::text);
  RETURN NEW;
END;
$$;
--> statement-breakpoint
CREATE TRIGGER canvas_edited AFTER INSERT ON project_change FOR EACH ROW EXECUTE FUNCTION canvas_notify_room();
--> statement-breakpoint
CREATE TRIGGER canvas_run_changed AFTER INSERT OR UPDATE OF status,step ON agent_run FOR EACH ROW EXECUTE FUNCTION canvas_notify_room();
--> statement-breakpoint
CREATE TRIGGER canvas_agent_output AFTER INSERT ON agent_frame FOR EACH ROW EXECUTE FUNCTION canvas_notify_room();
