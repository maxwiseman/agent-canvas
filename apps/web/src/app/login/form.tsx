"use client";
import { ArrowRight } from "lucide-react";
import Image from "next/image";
import Link from "next/link";
import { useState } from "react";
import { authClient } from "@/lib/auth-client";

export default function Login() {
	const [create, setCreate] = useState(false);
	const [busy, setBusy] = useState(false);
	const [error, setError] = useState("");
	async function submit(event: React.FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const data = new FormData(event.currentTarget);
		const input = (key: string) => String(data.get(key) ?? "");
		const email = input("email").trim();
		const password = input("password");
		setBusy(true);
		setError("");
		try {
			const result = create
				? await authClient.signUp.email(
						{ name: input("name").trim(), email, password },
						{ headers: { "x-canvas-invite": input("invite").trim() } },
					)
				: await authClient.signIn.email({ email, password });
			if (result.error)
				setError(result.error.message ?? "Check your details and try again.");
			else {
				window.location.assign("/dashboard");
				return;
			}
		} catch {
			setError("Could not reach Agent Canvas. Try again.");
		}
		setBusy(false);
	}
	return (
		<main className="login">
			<section className="form-area">
				<div className="identity">
					<h1>{create ? "Create an account" : "Sign in"}</h1>
					<p>
						{create
							? "You’ll need an invite to join the private beta."
							: "Open your projects and design with your agents."}
					</p>
					<form onSubmit={submit}>
						{create && (
							<label>
								Name
								<input
									name="name"
									autoComplete="name"
									required
									maxLength={80}
								/>
							</label>
						)}
						<label>
							Email
							<input
								name="email"
								type="email"
								autoComplete="email"
								placeholder="you@example.com"
								required
							/>
						</label>
						<label>
							Password
							<input
								name="password"
								type="password"
								autoComplete={create ? "new-password" : "current-password"}
								minLength={10}
								placeholder={create ? "At least 10 characters" : "Password"}
								required
							/>
						</label>
						{create && (
							<label>
								Invite code
								<input
									name="invite"
									type="password"
									autoComplete="off"
									required
								/>
							</label>
						)}
						{error && (
							<p className="error" role="alert">
								{error}
							</p>
						)}
						<button className="primary" type="submit" disabled={busy}>
							{busy ? "Connecting…" : create ? "Create account" : "Sign in"}
							<ArrowRight size={18} />
						</button>
					</form>
					<button
						className="link"
						type="button"
						disabled={busy}
						onClick={() => {
							setError("");
							setCreate(!create);
						}}
					>
						{create
							? "Already have an account? Sign in"
							: "Have an invite? Create an account"}
					</button>
					<Link className="demo-link" href="/demo">
						Try the editor without signing in <ArrowRight size={15} />
					</Link>
				</div>
			</section>
			<figure className="sample">
				<div className="canvas-surface">
					<Image
						unoptimized
						src="/forma.png"
						width={779}
						height={561}
						alt="Forma Festival poster, social graphic and all-access pass"
						priority
					/>
				</div>
				<figcaption>
					<span>Forma Festival</span>
					<span>
						<Link href="/demo">
							Try the editor <ArrowRight size={16} />
						</Link>
					</span>
				</figcaption>
			</figure>
		</main>
	);
}
