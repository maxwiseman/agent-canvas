import { headers } from "next/headers";
import { redirect } from "next/navigation";
import { auth } from "@/services";
import Login from "./login/form";

export default async function Home() {
	const session = await auth.api.getSession({ headers: await headers() });
	if (session?.user) redirect("/dashboard");
	return <Login />;
}
