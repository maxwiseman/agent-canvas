import type { NextConfig } from "next";
import { withWorkflow } from "workflow/next";

const nextConfig: NextConfig = {
	typedRoutes: true,
	reactCompiler: true,
	outputFileTracingIncludes: {
		"/api/**": ["./src/server/canvas.wasm"],
		"/.well-known/workflow/**": ["./src/server/canvas.wasm"],
	},
};

export default withWorkflow(nextConfig);
