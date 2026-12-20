import type { NextConfig } from "next";
import { withWorkflow } from "workflow/next";

const nextConfig: NextConfig = {
	typedRoutes: true,
	reactCompiler: true,
	outputFileTracingIncludes: {
		"/api/**": ["./public/canvas.wasm"],
		"/.well-known/workflow/**": ["./public/canvas.wasm"],
	},
};

export default withWorkflow(nextConfig);
