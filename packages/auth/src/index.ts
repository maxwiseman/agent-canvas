import { timingSafeEqual } from "node:crypto";
import type { Database } from "@agent-canvas/db";
import * as schema from "@agent-canvas/db/schema/auth";
import { rateLimit } from "@agent-canvas/db/schema/limits";
import { drizzleAdapter } from "@better-auth/drizzle-adapter/relations-v2";
import { betterAuth } from "better-auth";
import { APIError, createAuthMiddleware } from "better-auth/api";
import { nextCookies } from "better-auth/next-js";
import { bearer } from "better-auth/plugins/bearer";

export type AuthConfig = {
	BETTER_AUTH_URL: string;
	BETTER_AUTH_SECRET: string;
	CANVAS_INVITE: string;
};

export function createAuth(env: AuthConfig, database: Database) {
	return betterAuth({
		database: drizzleAdapter(database, {
			provider: "pg",
			schema: { ...schema, rateLimit },
		}),
		trustedOrigins: [env.BETTER_AUTH_URL],
		emailAndPassword: { enabled: true, minPasswordLength: 10 },
		rateLimit: {
			enabled: true,
			storage: "database",
			window: 60,
			max: 100,
			customRules: {
				"/sign-in/email": { window: 60, max: 8 },
				"/sign-up/email": { window: 60, max: 5 },
			},
		},
		hooks: {
			before: createAuthMiddleware(async (ctx) => {
				if (ctx.path !== "/sign-up/email") return;
				const key = Buffer.from(
					ctx.headers?.get("x-canvas-invite")?.trim() ?? "",
				);
				const invite = Buffer.from(env.CANVAS_INVITE);
				if (
					!invite.length ||
					key.length !== invite.length ||
					!timingSafeEqual(key, invite)
				) {
					throw new APIError("FORBIDDEN", {
						message: "A valid Agent Canvas invite is required.",
					});
				}
			}),
		},
		secret: env.BETTER_AUTH_SECRET,
		baseURL: env.BETTER_AUTH_URL,
		plugins: [bearer({ requireSignature: true }), nextCookies()],
	});
}

export type Session = ReturnType<typeof createAuth>["$Infer"]["Session"];
