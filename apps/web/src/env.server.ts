import "server-only";
import { z } from "zod";

// Vercel supplies these to the server process. Do not serialize credentials
// into a Next build, export them through next.config, or log validation input.
const checked = z
	.object({
		DATABASE_URL: z.string().min(1),
		BETTER_AUTH_URL: z.url(),
		BETTER_AUTH_SECRET: z.string().min(32),
		CANVAS_INVITE: z.string().min(16),
	})
	.safeParse(process.env);
if (!checked.success) {
	throw new Error(
		"Missing or invalid server settings: " +
			checked.error.issues.map((i) => i.path.join(".")).join(", "),
	);
}
export const ENV = checked.data;
