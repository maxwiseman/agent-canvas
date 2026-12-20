export type Mood = "idle" | "inspect" | "design" | "check" | "reply" | "paused";
const toolActions: Record<string, [Mood, string]> = {
	inspect_canvas: ["inspect", "Inspecting layers…"],
	preview_artwork: ["inspect", "Reviewing artwork…"],
	inspect_vector: ["inspect", "Reading path points…"],
	edit_vector: ["design", "Editing vector points…"],
	check_design: ["check", "Checking brand rules…"],
	edit_layers: ["design", "Editing layers…"],
	change_avatar: ["design", "Changing appearance…"],
	add_rule: ["check", "Adding a brand rule…"],
	write_guide: ["design", "Updating the design guide…"],
	switch_logo: ["design", "Switching logo variants…"],
	ignore_here: ["check", "Updating rule exceptions…"],
	restore_check: ["check", "Updating rule exceptions…"],
	train_style: ["check", "Testing a fresh design…"],
};
export function action(tool?: string, phase?: string): [Mood, string] {
	const name = tool?.split(".").at(-1);
	if (name && Object.hasOwn(toolActions, name)) return toolActions[name];
	if (phase === "trial") return ["check", "Testing a fresh design…"];
	if (phase === "trainer") return ["inspect", "Reviewing your guide…"];
	return ["design", "Designing…"];
}
