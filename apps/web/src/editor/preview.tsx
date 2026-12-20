import { useEffect, useRef } from "react";
import { useEditor } from "./ui";

// Flat thumbnails use the same Rust preview operation as the project library.
// An image keeps the SVG isolated and avoids creating a GPU surface per logo.
export function Preview({ root, edge }: { root: number; edge: number }) {
	const {
		e,
		s: { doc, mediaVersion },
	} = useEditor();
	const ref = useRef<HTMLImageElement>(null);
	// biome-ignore lint/correctness/useExhaustiveDependencies: cached image chunks arrive independently of document edits.
	useEffect(() => {
		const img = ref.current;
		if (!img) return;
		let url: string | undefined;
		const observer = new IntersectionObserver((entries) => {
			if (!entries.some((entry) => entry.isIntersecting)) return;
			observer.disconnect();
			try {
				url = URL.createObjectURL(e.media.preview(e.engine, doc, root, edge));
				img.src = url;
			} catch {
				img.removeAttribute("src");
			}
		});
		observer.observe(img);
		return () => {
			observer.disconnect();
			if (url) URL.revokeObjectURL(url);
		};
	}, [e, doc, mediaVersion, root, edge]);
	return (
		// biome-ignore lint/performance/noImgElement: local object URLs never use the image optimizer.
		<img
			ref={ref}
			alt=""
			draggable={false}
			style={{
				display: "block",
				objectFit: "contain",
				width: "100%",
				height: "100%",
			}}
		/>
	);
}
