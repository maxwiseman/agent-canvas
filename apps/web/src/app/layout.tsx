import type { Metadata } from "next";
import Image from "next/image";
import "../index.css";

export const metadata: Metadata = {
	title: "Agent Canvas",
	description: "Design with your agents across Mac, iPhone, iPad and the web.",
	icons: { icon: "/mark.svg" },
};
export default function Layout({ children }: { children: React.ReactNode }) {
	return (
		<html lang="en">
			<body>
				<header className="top">
					<a href="/" className="brand">
						<Image unoptimized src="/mark.svg" width={35} height={35} alt="" />
						Agent Canvas
					</a>
				</header>
				{children}
			</body>
		</html>
	);
}
