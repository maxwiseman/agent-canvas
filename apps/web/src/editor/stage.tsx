import { useEffect, useRef, useState } from "react";
import { type Camera, world } from "./camera";
import { CanvasChrome } from "./canvas-chrome";
import { RuneBoard, useRune } from "./rune-board";
import { useEditor } from "./ui";

export function Stage() {
	const { e } = useEditor();
	const { visible, failure, ready, onFailure, retry } = useRune();
	const el = useRef<HTMLDivElement>(null);
	const image = useRef<HTMLInputElement>(null);
	const [camera, setCamera] = useState<Camera>({ x: 0, y: 0, zoom: 1 });
	const change = (zoom: number) => e.canvasCommand?.("zoom", zoom);
	const center = () => ({
		x: (el.current?.clientWidth ?? 0) / 2,
		y: (el.current?.clientHeight ?? 0) / 2,
	});
	useEffect(() => {
		if (!visible) return;
		function key(ev: KeyboardEvent) {
			const state = e.snapshot();
			if (
				ev.defaultPrevented ||
				ev.isComposing ||
				state.dialog ||
				state.agent ||
				e.canvasEditing ||
				(ev.target instanceof HTMLElement &&
					(ev.target.matches("input,textarea,select") ||
						ev.target.isContentEditable))
			)
				return;
			if (ev.code === "Space" && !(ev.target instanceof HTMLButtonElement))
				e.canvasCommand?.("space");
			else if (ev.key === "0") e.canvasCommand?.("zoom", 1);
			else if (["=", "+", "-"].includes(ev.key))
				e.canvasCommand?.("zoom", camera.zoom * (ev.key === "-" ? 0.8 : 1.25));
			else if (
				ev.metaKey || ev.ctrlKey
					? ev.shiftKey && ev.key.toLowerCase() === "k"
					: ev.key === "i"
			)
				image.current?.click();
			else return;
			ev.preventDefault();
		}
		function up(ev: KeyboardEvent) {
			if (ev.code === "Space") e.canvasCommand?.("release");
		}
		function blur() {
			e.canvasCommand?.("blur");
		}
		function outside(ev: PointerEvent) {
			if (
				ev.target instanceof HTMLElement &&
				!ev.target.closest("#rune-art") &&
				e.canvasEditing
			)
				blur();
		}
		window.addEventListener("keydown", key, true);
		window.addEventListener("keyup", up, true);
		window.addEventListener("blur", blur);
		window.addEventListener("pointerdown", outside, true);
		return () => {
			window.removeEventListener("keydown", key, true);
			window.removeEventListener("keyup", up, true);
			window.removeEventListener("blur", blur);
			window.removeEventListener("pointerdown", outside, true);
		};
	}, [visible, e, camera.zoom]);
	return (
		<div
			className="stage"
			role="application"
			aria-label="Design canvas"
			ref={el}
			onDragOver={(ev) => {
				if (ev.dataTransfer.types.includes("Files")) ev.preventDefault();
			}}
			onDrop={(ev) => {
				ev.preventDefault();
				if (!visible) return;
				const file = ev.dataTransfer.files[0];
				const rect = ev.currentTarget.getBoundingClientRect();
				if (file)
					void e.importImage(
						file,
						world(
							{ x: ev.clientX - rect.left, y: ev.clientY - rect.top },
							camera,
						),
					);
			}}
		>
			{failure ? (
				<div className="canvas-status" role="alert">
					<h3>Couldn’t open the canvas</h3>
					<p className="subtle">
						{failure === "graphics"
							? "Enable WebGPU or WebGL2 in your browser and try again."
							: "The editor failed to load. Try opening the canvas again."}
					</p>
					<button type="button" className="accent" onClick={retry}>
						Retry
					</button>
				</div>
			) : (
				<>
					<RuneBoard
						visible={visible}
						ready={ready}
						onFailure={onFailure}
						onCamera={setCamera}
					/>
					{visible ? (
						<CanvasChrome
							camera={camera}
							change={change}
							image={image}
							center={center}
						/>
					) : (
						<div className="canvas-status" role="status">
							Opening canvas…
						</div>
					)}
				</>
			)}
		</div>
	);
}
