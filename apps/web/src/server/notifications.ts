import { Client } from "@neondatabase/serverless";
import { ENV } from "@/env.server";

export type Topic = "agent_run" | "agent_frame" | "project_change";
type Watch = {
	project: string;
	notify: (topic: Topic) => void;
	lost: () => void;
};

// One LISTEN session per active function instance, shared by its sockets.
// A stopped listener forces a reconnect and journal catch-up. No heartbeat
// query, in-memory source of truth, or permanent database connection.
const watches = new Set<Watch>();
let listener: Client | undefined;
let ready: Promise<void> | undefined;
async function listen() {
	const client = new Client({ connectionString: ENV.DATABASE_URL });
	listener = client;
	const lost = () => {
		if (listener !== client) return;
		listener = undefined;
		ready = undefined;
		for (const watch of [...watches]) watch.lost();
		void client.end().catch(() => {});
	};
	client.on("error", lost);
	client.on("end", lost);
	client.on("notification", (event) => {
		if (!event.payload || event.channel !== "canvas_updates") return;
		try {
			const { project, kind } = JSON.parse(event.payload);
			if (!["project_change", "agent_frame", "agent_run"].includes(kind))
				return;
			for (const watch of watches)
				if (watch.project === project) watch.notify(kind);
		} catch {
			return;
		}
	});
	try {
		await client.connect();
		await client.query("LISTEN canvas_updates");
	} catch {
		lost();
		throw new Error("Room listener interrupted.");
	}
}

export function subscribe(watch: Watch) {
	watches.add(watch);
	ready ??= listen();
	const attached = ready;
	return {
		attached,
		close: () => {
			watches.delete(watch);
			if (watches.size || !listener) return;
			const client = listener;
			listener = undefined;
			ready = undefined;
			void attached
				.catch(() => {})
				.then(() => client.end())
				.catch(() => {});
		},
	};
}
