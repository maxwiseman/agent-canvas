import { checkpoint, failRun } from "../server/steps";

// The Workflow event history only contains the run ID, lease and step number.
// The draft and model messages stay with the authenticated project in Neon.
export async function designWorkflow(
	id: string,
	ticket: string,
	first: number,
) {
	"use workflow";
	try {
		for (let step = first; step <= 48; step++) {
			if (await checkpoint(id, ticket, step)) return;
		}
		await failRun(id, ticket);
	} catch {
		await failRun(id, ticket);
		throw new Error("Design run paused. Resume from its last saved step.");
	}
}
