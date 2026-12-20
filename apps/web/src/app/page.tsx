import { headers } from "next/headers";
import { redirect } from "next/navigation";
import { auth } from "@/services";
import Dashboard from "./dashboard/dashboard";

export default async function Home() {
	const session = await auth.api.getSession({ headers: await headers() });
	if (session?.user) redirect("/dashboard");
	return <Dashboard initial={[]} />;
}
