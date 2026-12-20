// A release-time check. Do not send projects or credentials to the catalog.
import { readFileSync } from "node:fs";

const ours = JSON.parse(
	readFileSync(
		new URL("../packages/canvas-core/models.json", import.meta.url),
		"utf8",
	),
);
const response = await fetch("https://ai-gateway.vercel.sh/v1/models", {
	signal: AbortSignal.timeout(15_000),
});
if (!response.ok) throw new Error(`AI Gateway returned ${response.status}`);
const { data } = await response.json();
const supportsAgent = (model) =>
	model?.type === "language" &&
	model.tags?.includes("tool-use") &&
	model.supported_parameters?.includes("tools") &&
	model.supported_specifications?.includes("v4");
const seen = new Set();
const latest = new Map();
for (const { id, name, input, output, legacy } of ours) {
	const match = data.find((model) => model.id === id);
	if (
		seen.has(id) ||
		!supportsAgent(match) ||
		name !== match.name ||
		Math.abs(input - 1e6 * Number(match.pricing?.input)) > 1e-6 ||
		Math.abs(output - 1e6 * Number(match.pricing?.output)) > 1e-6 ||
		!match.pricing?.input ||
		!match.pricing?.output
	) {
		console.error("Review availability, capabilities or prices for", id);
		process.exitCode = 1;
		continue;
	}
	seen.add(id);
	if (!legacy)
		latest.set(
			match.owned_by,
			Math.max(match.released, latest.get(match.owned_by) ?? 0),
		);
}
console.log("Verified", seen.size, "models against AI Gateway");
for (const m of data) {
	if (
		supportsAgent(m) &&
		m.released > latest.get(m.owned_by) &&
		!/-(fast|batch)$/.test(m.id)
	) {
		console.warn("Newer tool-capable model available for review", m.id);
	}
}
