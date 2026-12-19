import { createAuth } from "@agent-canvas/auth";
import { createDb } from "@agent-canvas/db";

import { ENV } from "./env.server";

export const db = createDb(ENV);
export const auth = createAuth(ENV, db);
