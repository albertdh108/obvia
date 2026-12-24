// The backend's JSON API, for the steps the suite checks through the API
// rather than the screens. Every call checks its status; a refusal fails the
// test with the server's answer.
import { request, type APIRequestContext } from "@playwright/test";

export const API_URL = process.env.E2E_API_URL ?? "http://127.0.0.1:4000";

/* eslint-disable @typescript-eslint/no-explicit-any */
export type Json = any;

export class Api {
    private token: string | null = null;

    private constructor(private readonly ctx: APIRequestContext) {}

    static async create(): Promise<Api> {
        const ctx = await request.newContext({
            baseURL: API_URL,
            extraHTTPHeaders: { "Accept-Language": "en" },
        });
        return new Api(ctx);
    }

    async dispose(): Promise<void> {
        await this.ctx.dispose();
    }

    private headers(): Record<string, string> {
        return this.token ? { Authorization: `Bearer ${this.token}` } : {};
    }

    /** A call; the parsed body (the `data` of the envelope). */
    async call(
        method: "GET" | "POST" | "PUT" | "DELETE",
        path: string,
        body?: Json,
    ): Promise<Json> {
        const response = await this.ctx.fetch(`/api${path}`, {
            method,
            headers: this.headers(),
            data: body,
        });
        const text = await response.text();
        if (!response.ok()) {
            throw new Error(`${method} ${path}: ${response.status()} ${text.slice(0, 1000)}`);
        }
        return text === "" ? null : JSON.parse(text).data;
    }

    get(path: string): Promise<Json> {
        return this.call("GET", path);
    }

    post(path: string, body: Json = {}): Promise<Json> {
        return this.call("POST", path, body);
    }

    put(path: string, body: Json): Promise<Json> {
        return this.call("PUT", path, body);
    }

    /** A file the server sends (a PDF, an XML). */
    async download(path: string): Promise<{ type: string; body: Buffer }> {
        const response = await this.ctx.get(`/api${path}`, { headers: this.headers() });
        if (!response.ok()) {
            throw new Error(`GET ${path}: ${response.status()} ${(await response.text()).slice(0, 500)}`);
        }
        return { type: response.headers()["content-type"] ?? "", body: await response.body() };
    }

    /** Logs in and works in the company `name` (the only one of the account). */
    async login(email: string, password: string): Promise<void> {
        this.token = null;
        const data = await this.post("/auth/login", { email, password });
        this.token = data.token;
        const tenants: Json[] = await this.get("/tenants/list");
        const activated = await this.post("/tenants/activate", { uuid: tenants[0].id });
        this.token = activated.token;
    }
}
