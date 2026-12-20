import { MessageSquare, Shirt } from "lucide-react";
import type { RefObject } from "react";
import { type Camera, screen, world } from "./camera";
import { Toolbar } from "./toolbar";
import type { Point } from "./types";
import { useEditor } from "./ui";

export function CanvasChrome({
	camera,
	change,
	image,
	center,
}: {
	camera: Camera;
	change: (z: number) => void;
	image: RefObject<HTMLInputElement | null>;
	center: () => Point;
}) {
	const { s, e } = useEditor();
	const garment = s.view.page.children?.some(
		(n) => n.product === "hoodie" || n.product === "t_shirt",
	);
	return (
		<>
			{s.showPins &&
				s.view.pins
					.filter((p) => !p.resolved)
					.map((pin) => {
						const p = screen(pin.point, camera);
						return (
							<button
								key={pin.id}
								aria-label={`Open comment · ${pin.text}`}
								title={pin.text}
								type="button"
								className="pin"
								style={{ left: p.x, top: p.y }}
								onClick={() =>
									e.dialog({
										kind: "comment",
										thread: pin.id,
										point: pin.point,
									})
								}
							>
								<MessageSquare size={16} />
							</button>
						);
					})}
			{garment && (
				<button
					type="button"
					className="flat-switch floating"
					onClick={() => e.ui({ flat: !s.flat })}
				>
					<Shirt size={16} />
					{s.flat ? "Preview on fabric" : "Flat artwork"}
				</button>
			)}
			<input
				hidden
				type="file"
				ref={image}
				accept="image/png,image/webp,image/jpeg,application/pdf"
				onChange={(event) => {
					const file = event.currentTarget.files?.[0];
					event.currentTarget.value = "";
					if (file) void e.importImage(file, world(center(), camera));
				}}
			/>
			<Toolbar
				zoom={camera.zoom}
				change={change}
				image={() => image.current?.click()}
			/>
		</>
	);
}
