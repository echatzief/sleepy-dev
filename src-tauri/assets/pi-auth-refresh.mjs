// Refreshes pi OAuth credentials in a copy of auth.json using pi's own ModelRuntime/AuthStorage.
// Usage: node pi-auth-refresh.mjs <auth.json path> <min validity ms> <provider>...
// Prints one JSON line: {"results":[{"provider":..,"ok":bool,"error"?:string}]}.
import { pathToFileURL } from "node:url";

const PI_ENTRY = "/opt/jd-pi/lib/node_modules/@earendil-works/pi-coding-agent/dist/index.js";
const [authPath, minValidity, ...providers] = process.argv.slice(2);

// pi's error messages can embed stack traces; keep the first line of each message in the chain.
function describe(error) {
	const parts = [];
	for (let e = error; e && parts.length < 3; e = e instanceof Error ? e.cause : undefined) {
		const text = e instanceof Error ? e.message : String(e);
		const line = text.split("; stack=")[0].split("\n")[0];
		if (!parts.some((p) => p.includes(line))) parts.push(line);
	}
	return parts.join(": ");
}

const { ModelRuntime } = await import(pathToFileURL(PI_ENTRY).href);
const runtime = await ModelRuntime.create({
	authPath,
	modelsPath: null,
	allowModelNetwork: false,
	refreshOnCreate: false,
});

const results = [];
for (const provider of providers) {
	try {
		await runtime.getAuth(provider, { minOAuthValidityMs: Number(minValidity) });
		results.push({ provider, ok: true });
	} catch (error) {
		results.push({ provider, ok: false, error: describe(error) });
	}
}
await runtime.settleCredentialWrites();
process.stdout.write(`${JSON.stringify({ results })}\n`);
process.exit(0);
