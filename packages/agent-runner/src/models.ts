import catalog from "../../canvas-core/models.json";

// New agents use the first model. Saved preferences and resumed runs can
// still use earlier choices at their published per-million-token rates.
export const models = catalog;
const first = models[0];
if (!first || first.legacy) throw new Error("Invalid default agent model.");
export const defaultModel = first.id;
export const prices = new Map<string, [number, number]>(
	models.map(({ id, input, output }) => [id, [input, output]]),
);
