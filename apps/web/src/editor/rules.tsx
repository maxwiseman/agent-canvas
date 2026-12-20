import { BookOpen, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { products, type Rule } from "./types";
import { Confirm, IconButton, Section, useEditor, Window } from "./ui";

const labels: Record<string, string> = {
	review: "Review instruction",
	palette: "Use brand colors",
	linked_colors: "Link colors to swatches",
	minimum_text: "Minimum type size",
	typeface: "Typeface",
	contrast: "Text contrast",
	within_frame: "Keep artwork in frame",
	inset: "Minimum inset",
	required_layer: "Required layer",
	product_size: "Product size",
	layout_step: "Spacing increment",
	no_empty_text: "No empty text",
	logo_clear_space: "Logo clear space",
	logo_width: "Minimum logo width",
	logo_proportions: "Keep logo proportions",
	required_logo: "Require a logo",
	property: "Layer property",
};
function label({ spec }: Rule) {
	const c = spec.check;
	if (c.kind === "review") return String(c.instruction);
	const detail = c.px
		? `${c.px} px`
		: c.kind === "property"
			? `${c.property} ${c.test} ${c.value}`.replaceAll("_", " ")
			: c.unit
				? `${c.value} ${c.unit === "pixels" ? "px" : `× ${c.unit}`}`
				: c.width
					? `${c.width} × ${c.height}`
					: c.family || c.name || (c.ratio ? `${c.ratio}∶1` : "");
	return [labels[c.kind] ?? c.kind, detail].filter(Boolean).join(" · ");
}
export function Checks() {
	const { e, s } = useEditor();
	const reports = e.checks(s.doc);
	const issues = reports.reduce((sum, r) => sum + r.issues, 0);
	return (
		<>
			<Section
				title="Brand rules"
				tools={
					<>
						<IconButton
							icon={BookOpen}
							label="Edit project guide"
							onClick={() => e.dialog({ kind: "guide" })}
						/>
						<IconButton
							icon={Plus}
							label="Add rule"
							onClick={() => e.dialog({ kind: "rule" })}
						/>
					</>
				}
			>
				<p className="subtle">
					{issues
						? `${issues} ${issues === 1 ? "finding" : "findings"} to review`
						: "No current findings"}{" "}
					· {reports.length} enabled
				</p>
				<button type="button" onClick={() => e.dialog({ kind: "rule" })}>
					New rule
				</button>
			</Section>
			{s.doc.rules.map((rule) => {
				const r = reports.find((item) => item.rule === rule.id);
				const exceptions =
					s.doc.exceptions?.filter((item) => item.rule === rule.id) ?? [];
				return (
					<section className="check" key={rule.id}>
						<div className="row">
							<label className="check-row">
								<input
									type="checkbox"
									checked={rule.enabled}
									onChange={(ev) =>
										e.apply("enable_rule", {
											id: rule.id,
											enabled: ev.target.checked,
										})
									}
								/>
								{label(rule)}
							</label>
							<IconButton
								label="Remove rule"
								size={14}
								icon={Trash2}
								onClick={() => e.apply("remove_rule", { id: rule.id })}
							/>
						</div>
						{rule.spec.rationale && (
							<p className="subtle">{rule.spec.rationale}</p>
						)}
						{r && (
							<p className="subtle">
								{rule.spec.check.kind === "review"
									? "Human review"
									: `${r.checked} checked · ${r.skipped} skipped`}
							</p>
						)}
						{r?.examples.map((f, index) => (
							<div className="finding" key={`${f.layer}-${index}`}>
								<button
									type="button"
									className="text-link"
									onClick={() => e.focus(f.layer)}
								>
									{f.name}
								</button>
								<div>{f.expected}</div>
								<div className="subtle">{f.actual}</div>
								<button
									type="button"
									onClick={() =>
										e.apply("ignore_here", {
											rule: rule.id,
											layer: f.layer,
											reason: "",
										})
									}
								>
									Ignore here
								</button>
							</div>
						))}
						{exceptions.map((x) => (
							<div className="finding" key={x.layer}>
								<button
									type="button"
									className="text-link"
									onClick={() => e.focus(x.layer)}
								>
									{s.index.get(x.layer)?.node.name}
								</button>
								<span className="subtle">
									{x.reason || "Ignored on this layer"}
								</span>
								<button
									type="button"
									onClick={() =>
										e.apply("restore_check", { rule: rule.id, layer: x.layer })
									}
								>
									Restore check
								</button>
							</div>
						))}
					</section>
				);
			})}
		</>
	);
}
export function RuleForm() {
	const { e, s } = useEditor();
	const [kind, setKind] = useState("logo_clear_space");
	const num = (
		name: string,
		title: string,
		initial: number,
		step = 0.1,
		min = 0.01,
		max = 100000,
	) => (
		<label>
			{title}
			<input
				type="number"
				required
				defaultValue={initial}
				name={name}
				min={min}
				max={max}
				step={step === 1 ? 1 : "any"}
			/>
		</label>
	);
	const logo = kind.includes("logo");
	const metric = [
		"width",
		"height",
		"x",
		"y",
		"rotation",
		"radius",
		"opacity",
		"font_size",
		"font_weight",
		"tracking",
		"line_height",
		"gap",
		"padding",
		"stroke_width",
	];
	return (
		<Window title="New brand rule">
			<form
				onSubmit={(ev) => {
					ev.preventDefault();
					const form = new FormData(ev.currentTarget);
					const check: Record<string, unknown> = { kind };
					for (const [name, v] of form) {
						if (["layer", "rationale", "product", "severity"].includes(name))
							continue;
						check[name] = [
							"px",
							"ratio",
							"width",
							"height",
							"value",
							"logo",
						].includes(name)
							? v === ""
								? null
								: Number(v)
							: String(v).trim();
					}
					const spec = {
						check,
						layer: form.get("layer") || null,
						rationale: form.get("rationale") || "",
						product: form.get("product") || null,
						severity: form.get("severity"),
					};
					if (e.apply("add_rule", { spec })) e.dialog();
				}}
			>
				<label>
					Check
					<select value={kind} onChange={(ev) => setKind(ev.target.value)}>
						{Object.entries(labels).map(([id, name]) => (
							<option key={id} value={id}>
								{name}
							</option>
						))}
					</select>
				</label>
				<div key={kind} className="form-fields">
					{logo && (
						<label>
							Logo
							<select name="logo">
								<option value="">Any logo</option>
								{s.doc.logos?.map((l) => (
									<option key={l.id} value={l.id}>
										{l.name}
									</option>
								))}
							</select>
						</label>
					)}
					{kind === "logo_clear_space" && (
						<div className="pair">
							{num("value", "Minimum space", 24)}
							<label>
								Units
								<select name="unit">
									<option value="pixels">Pixels</option>
									<option value="width">× logo width</option>
									<option value="height">× logo height</option>
								</select>
							</label>
						</div>
					)}
					{kind === "property" && (
						<>
							<label>
								Property
								<select name="property">
									{metric.map((m) => (
										<option key={m} value={m}>
											{m.replaceAll("_", " ")}
										</option>
									))}
								</select>
							</label>
							<div className="pair">
								<label>
									Comparison
									<select name="test">
										<option value="at_least">At least</option>
										<option value="at_most">At most</option>
										<option value="equal">Equals</option>
									</select>
								</label>
								{num("value", "Value", 24, 0.1, -1e7, 1e7)}
							</div>
						</>
					)}
					{kind === "review" && (
						<label>
							What should the agent review?
							<textarea name="instruction" rows={3} maxLength={2048} required />
						</label>
					)}
					{["logo_width", "inset", "layout_step", "minimum_text"].includes(
						kind,
					) && num("px", "Pixels", kind === "layout_step" ? 8 : 24)}
					{kind === "typeface" && (
						<label>
							Font family
							<input name="family" defaultValue="Helvetica Neue" required />
						</label>
					)}
					{kind === "required_layer" && (
						<label>
							Required layer name
							<input name="name" required />
						</label>
					)}
					{kind === "contrast" &&
						num("ratio", "Minimum contrast ratio", 4.5, 0.1, 1, 21)}
					{kind === "product_size" && (
						<div className="pair">
							{num("width", "Width", 1200, 1, 1)}
							{num("height", "Height", 1800, 1, 1)}
						</div>
					)}
				</div>
				<div className="pair">
					<label>
						Product
						<select name="product">
							<option value="">All products</option>
							{products.map(([id, name]) => (
								<option key={id} value={id}>
									{name}
								</option>
							))}
						</select>
					</label>
					<label>
						Priority
						<select name="severity">
							<option value="warning">Warning</option>
							<option value="error">Error</option>
						</select>
					</label>
				</div>
				<label>
					Limit to layer name
					<input name="layer" placeholder="Any layer" />
				</label>
				<label>
					Reason
					<input
						name="rationale"
						maxLength={4096}
						placeholder="Optional context for your agents"
					/>
				</label>
				<p className="subtle">
					Both priorities are advisory. Intentional exceptions can be made on
					individual layers.
				</p>
				<Confirm label="Add rule" />
			</form>
		</Window>
	);
}
