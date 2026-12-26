// One fictional Belgian company, from its registration to the closing of its
// first fiscal year (docs/ci.md, "E2E"). The steps build on each other and
// run in order. The screens are used where a person would do the step
// (registration, company set-up, bank statement, reminder letter, VAT
// return, year-end closing); the API for data entry the screens' own tests
// already cover, so the suite stays fast.
//
// Everything is made up: names, addresses, the example.com mail addresses,
// test VAT numbers and IBANs with valid check digits.
import crypto from "node:crypto";
import http from "node:http";
import type { AddressInfo } from "node:net";
import { test, expect, request, type BrowserContext, type Page } from "@playwright/test";
import { API_URL, Api, type Json } from "./lib/api";
import { codaStatement } from "./lib/coda";
import { approveAccount, setInvitationToken, verificationToken } from "./lib/db";

test.describe.configure({ mode: "serial" });

const year = new Date().getFullYear() - 1;
const inYear = (monthDay: string) => `${year}-${monthDay}`;
const today = new Date().toLocaleDateString("sv-SE", { timeZone: "Europe/Brussels" });
const currentYear = today.slice(0, 4);

const owner = {
    email: "anna.peeters@example.com",
    password: "Proef-Wachtwoord-2027!",
    first: "Anna",
    last: "Peeters",
};
const director = {
    email: "bert.wouters@example.com",
    password: "Directeur-Proef-2027!",
    first: "Bert",
    last: "Wouters",
};
const company = {
    name: "Zonnebloem Proef BV",
    vat: "BE0123456749",
    iban: "BE68539007547034",
};
const customerIban = "BE57063000000035";
const supplierIban = "BE95735000123458";

// Shared by the steps.
let context: BrowserContext;
let page: Page;
/** Content-Security-Policy violations seen in any page or popup. */
const cspViolations: string[] = [];
let api: Api;
let tax21: string;
let customer: Json;
let supplier: Json;
let product: Json;
let bankJournal: string;
let order: Json;
let firstInvoice: Json;
let purchaseInvoice: Json;
let fiscalYear: Json;

test.beforeAll(async ({ browser }) => {
    context = await browser.newContext();
    // Every page and popup reports what the Content-Security-Policy blocked
    // (docs/security.md, "Headers"); Chromium also logs it to the console.
    await context.addInitScript(() => {
        document.addEventListener("securitypolicyviolation", (e) => {
            console.error(
                `CSP violation: ${e.violatedDirective} blocked ${e.blockedURI || "inline"}`,
            );
        });
    });
    context.on("console", (message) => {
        const text = message.text();
        if (/CSP violation|Content Security Policy/i.test(text)) {
            cspViolations.push(`${message.page()?.url() ?? "?"}: ${text}`);
        }
    });
    page = await context.newPage();
    api = await Api.create();
});

test.afterEach(() => {
    // A screen that only works because a blocked request was not needed
    // still fails the run.
    expect(cspViolations, "Content-Security-Policy violations").toEqual([]);
});

test.afterAll(async () => {
    await context?.close();
    await api?.dispose();
});

/** A popup that shows a PDF the screen made (a blob: URL in the viewer). */
async function expectPdfPopup(popup: Page): Promise<void> {
    await expect.poll(() => popup.url()).toMatch(/^blob:/);
    await expect
        .poll(() => popup.evaluate(() => document.contentType).catch(() => ""))
        .toBe("application/pdf");
}

function address(street: string, number: string, postalCode: string, city: string) {
    return {
        id: null,
        type: "full_address",
        country_code: "BE",
        postal_code: postalCode,
        settlement: city,
        mailbox: "",
        topographic_number: "",
        name_of_public_space: street,
        type_of_public_space: "",
        house_number: number,
        building: "",
        stairway: "",
        floor: "",
        door: "",
    };
}

async function invoiceDetail(id: string): Promise<Json> {
    const full = await api.get(`/invoices/get?uuid=${id}`);
    return full.invoice ?? full;
}

test("register, confirm the address and log in", async () => {
    await page.goto("/regisztracio");
    await page.fill("#last_name", owner.last);
    await page.fill("#first_name", owner.first);
    await page.fill("#email", owner.email);
    await page.fill("#password", owner.password);
    await page.fill("#password_confirm", owner.password);
    await page.click("button[type=submit]");
    await expect(page).toHaveURL(/\/bejelentkezes$/);

    await page.goto(`/email_megerosites/${verificationToken(owner.email)}`);
    await expect(page.getByText("Your email address has been confirmed.")).toBeVisible();
    approveAccount(owner.email);

    await page.goto("/bejelentkezes");
    await page.fill("#email", owner.email);
    await page.fill("#password", owner.password);
    await page.click("button[type=submit]");
    await expect(page).toHaveURL(/\/vezerlopult$/);
});

test("create the company and set it up with the Belgian pack", async () => {
    await page.goto("/adatbazis/letrehozas");
    await page.fill("#name", company.name);
    await page.click("button[type=submit]");
    await expect(page).toHaveURL(/\/adatbazis\/lista$/);
    await expect(page.getByTestId("company-switcher")).toContainText(company.name);

    await page.goto("/elso-inditas");
    await page.click("#onboarding_country");
    await page.getByRole("option", { name: /^Belgium/ }).click();
    await page.getByRole("button", { name: "Next" }).click();
    await expect(page.getByTestId("installs")).toBeVisible();
    await page.getByRole("button", { name: "Next" }).click();
    await page.fill("#onboarding_name", company.name);
    await page.fill("#onboarding_contact", `${owner.first} ${owner.last}`);
    await page.fill("#onboarding_email", "info@zonnebloem.example");
    await page.fill("#onboarding_vat", company.vat);
    await page.getByLabel("Postal code").fill("9000");
    await page.getByLabel("City").fill("Gent");
    await page.getByLabel("Street").fill("Kerkstraat");
    await page.getByLabel("House number").fill("12");
    await page.fill("#onboarding_iban", company.iban);
    await page.getByRole("button", { name: "Set up the company" }).click();
    await expect(page).toHaveURL(/\/vezerlopult$/);
    await expect(page.getByText("The company is set up.")).toBeVisible();

    await api.login(owner.email, owner.password);
    const journals: Json[] = await api.get("/journals/list");
    expect(journals.map((j) => j.code)).toEqual(
        expect.arrayContaining(["VER", "AAN", "DIV", "BNK"]),
    );
    bankJournal = journals.find((j) => j.code === "BNK").id;
    const taxes: Json[] = await api.get("/taxes/list");
    tax21 = taxes.find((t) => Number(t.rate) === 21 && t.is_rate_applicable).id;
    fiscalYear = await api.post("/fiscal_years/create", {
        name: String(year),
        start_date: inYear("01-01"),
        end_date: inYear("12-31"),
    });
});

test("contacts and a product", async () => {
    customer = await api.post("/customers/create", {
        id: null,
        customer_type: "legal",
        name: "Klant Tulp NV",
        contact_name: "Bart Janssens",
        email: "boekhouding@tulp.example",
        phone_number: "+3290000000",
        vat_number: "BE0876543270",
        status: "active",
        is_customer: "true",
        is_supplier: "false",
        iban: customerIban,
        bic: "",
        billing_address: address("Stationsstraat", "5", "2000", "Antwerpen"),
        mailing_address: null,
    });
    supplier = await api.post("/customers/create", {
        id: null,
        customer_type: "legal",
        name: "Leverancier Iris BV",
        contact_name: "Iris Maes",
        email: "facturen@iris.example",
        phone_number: "+3230000000",
        vat_number: "",
        status: "active",
        is_customer: "false",
        is_supplier: "true",
        iban: supplierIban,
        bic: "",
        billing_address: address("Dorpsstraat", "1", "3000", "Leuven"),
        mailing_address: null,
    });
    product = await api.post("/products/create", {
        id: null,
        name: "Zonnepaneel 400 W",
        description: "Proefproduct",
        unit_of_measure_id: "other",
        new_unit_of_measure: "stuk",
        status: "active",
        sale_price: "250.00",
        default_tax_id: tax21,
        revenue_account_id: null,
    });

    await page.goto("/vevo/lista");
    await expect(page.getByText("Klant Tulp NV")).toBeVisible();
});

test("quote, sales order and delivery", async () => {
    const quote = await api.post("/quotes/create", {
        id: null,
        customer_id: customer.id,
        quote_date: inYear("03-10"),
        valid_until: inYear("04-09"),
        language: "nl",
        notes: "",
        lines: [
            {
                product_id: product.id,
                service_id: null,
                description: "Zonnepaneel 400 W",
                quantity: "4",
                unit_price: "250.00",
                tax_id: tax21,
                discount_type: "none",
                discount_value: "0",
            },
        ],
    });
    await api.post("/quotes/issue", { id: quote.id, updated_at: quote.updated_at });
    await api.post("/quotes/confirm", { id: quote.id });
    const orders: Json[] = await api.get("/sales_orders/list");
    expect(orders).toHaveLength(1);
    order = orders[0];

    // Stock to deliver from.
    const warehouse = await api.post("/warehouses/create", {
        id: null,
        name: "Magazijn Gent",
        contact_name: `${owner.first} ${owner.last}`,
        contact_phone: "+3290000001",
        status: "active",
    });
    const inventory = await api.post("/inventory/create", {
        id: null,
        product_id: product.id,
        warehouse_id: warehouse.id,
        currency_code: "EUR",
        minimum_stock: "0",
        maximum_stock: "1000",
        status: "active",
    });
    await api.post("/inventory_movements/create", {
        id: null,
        inventory_id: inventory.id,
        movement_type: "in",
        quantity: "10",
        reference_type: "",
        reference_id: "",
        tax_id: tax21,
        unit_price: "150",
    });

    // The confirmation made the delivery note.
    const notes: Json[] = await api.get("/delivery_notes/list");
    expect(notes).toHaveLength(1);
    const note = await api.get(`/delivery_notes/get?uuid=${notes[0].id}`);
    const updated = await api.put("/delivery_notes/update", {
        id: note.id,
        updated_at: note.updated_at,
        warehouse_id: warehouse.id,
        planned_date: note.planned_date,
        notes: "",
        lines: note.lines.map((l: Json) => ({ id: l.id, quantity: l.quantity })),
    });
    await api.post("/delivery_notes/validate", {
        id: note.id,
        updated_at: updated.updated_at,
    });
    const delivered = await api.get(`/sales_orders/get?uuid=${order.id}`);
    expect(delivered.delivery_status).not.toBe("not_delivered");
});

test("invoice the order and print it", async () => {
    const draft = await api.post("/sales_orders/to_invoice", { id: order.id });
    const id = draft.id ?? draft.invoice_id;
    const full = await api.get(`/invoices/get?uuid=${id}`);
    const invoice = full.invoice ?? full;
    await api.put("/invoices/update", {
        id,
        customer_id: invoice.customer_id,
        invoice_date: inYear("03-15"),
        due_date: inYear("04-14"),
        language: "nl",
        notes: "",
        lines: full.lines.map((l: Json) => ({
            product_id: l.product_id,
            service_id: l.service_id,
            description: l.description,
            quantity: l.quantity,
            unit_price: l.unit_price,
            tax_id: l.tax_id,
            discount_type: l.discount_type,
            discount_value: l.discount_value,
            sales_order_line_id: l.sales_order_line_id,
        })),
    });
    const before = await invoiceDetail(id);
    await api.post("/invoices/finalize", {
        id,
        updated_at: before.updated_at,
        send_peppol: "false",
    });
    firstInvoice = await invoiceDetail(id);
    expect(firstInvoice.display_number).toBe(`${year}/00001`);
    expect(firstInvoice.total).toBe("1210.00");

    await page.goto("/szamla/lista");
    await page.getByRole("link", { name: `${year}/00001` }).click();
    await expect(page).toHaveURL(new RegExp(`/szamla/reszletek/${id}$`));
    await expect(page.getByText("1,210.00").first()).toBeVisible();

    // The PDF as the user opens it: a popup with the browser's viewer.
    const [viewer] = await Promise.all([
        page.waitForEvent("popup"),
        page.getByRole("button", { name: "PDF", exact: true }).click(),
    ]);
    await expectPdfPopup(viewer);
    await viewer.close();

    const pdf = await api.download(`/invoices/print?uuid=${id}`);
    expect(pdf.type).toContain("application/pdf");
    expect(pdf.body.subarray(0, 5).toString()).toBe("%PDF-");
});

test("the bank statement pays the invoice", async () => {
    const reference = String(firstInvoice.structured_reference).replace(/\D/g, "");
    const coda = codaStatement(company.iban, company.name, inYear("04-10"), {
        cents: 121000,
        reference,
        counterpartyIban: customerIban,
        counterpartyName: "Klant Tulp NV",
    });

    await page.goto("/bankkivonat/lista");
    await page.getByTestId("coda-input").setInputFiles({
        name: "zonnebloem.cod",
        mimeType: "application/octet-stream",
        buffer: Buffer.from(coda),
    });
    // The import opens the statement: one line, matched to the invoice by its
    // structured communication.
    await expect(page).toHaveURL(/\/bankkivonat\/reszletek\//);
    await expect(page.getByTestId("statement-line")).toHaveCount(1);

    const statements: Json[] = await api.get("/bank_statements/list");
    expect(statements).toHaveLength(1);
    await api.post("/bank_statements/post", {
        id: statements[0].id,
        updated_at: statements[0].updated_at,
    });
    const paid = await invoiceDetail(firstInvoice.id);
    expect(paid.open_amount).toBe("0.00");

    await page.goto("/szamla/lista");
    const row = page.getByRole("row").filter({ hasText: `${year}/00001` });
    await expect(row.getByText("Paid")).toBeVisible();
});

test("a purchase invoice and a second, unpaid sales invoice", async () => {
    const accounts: Json[] = await api.get("/accounts/select_list");
    const goods = accounts.find((a) => String(a.title).startsWith("604 ")).value;
    const draft = await api.post("/purchase_invoices/create", {
        id: null,
        supplier_id: supplier.id,
        supplier_number: `IR-${year}-118`,
        invoice_date: inYear("05-05"),
        due_date: inYear("06-04"),
        payment_reference: "",
        reverse_charge: "false",
        notes: "",
        lines: [
            {
                description: "Montagemateriaal",
                quantity: "1",
                unit_price: "500.00",
                tax_id: tax21,
                expense_account_id: goods,
                deductible_percent: "",
            },
        ],
    });
    purchaseInvoice = await api.post("/purchase_invoices/finalize", {
        id: draft.id,
        updated_at: draft.updated_at,
    });

    const second = await api.post("/invoices/create", {
        id: null,
        customer_id: customer.id,
        invoice_date: inYear("05-20"),
        due_date: inYear("06-19"),
        language: "nl",
        notes: "",
        lines: [
            {
                product_id: null,
                service_id: null,
                description: "Installatie en advies",
                quantity: "2",
                unit_price: "400.00",
                tax_id: tax21,
                discount_type: "none",
                discount_value: "0",
            },
        ],
    });
    await api.post("/invoices/finalize", {
        id: second.id,
        updated_at: second.updated_at,
        send_peppol: "false",
    });
});

test("pay the supplier with a SEPA payment run", async () => {
    await api.put("/payments/settings", { batch_approval: false });

    // A supplier's IBAN is trusted by another person than the one who pays
    // (four eyes): the financial director, invited by the owner.
    const roles: Json[] = await api.get("/roles/list");
    const directorRole = roles.find((r) => r.key === "financieel_directeur").id;
    await api.post("/invitations/create", { email: director.email, role_ids: [directorRole] });
    const token = "e2e-invitation-token-zonnebloem-0001";
    setInvitationToken(director.email, token);
    const guest = await Api.create();
    try {
        await guest.post("/invitations/register", {
            token,
            first_name: director.first,
            last_name: director.last,
            password: director.password,
            password_confirm: director.password,
        });
        await guest.login(director.email, director.password);
        await guest.post("/payments/vendor/trust", {
            customer_id: supplier.id,
            iban: supplierIban,
            trusted: true,
        });
    } finally {
        await guest.dispose();
    }

    const payments: string[] = await api.post("/payments/register", {
        documents: [{ target: "purchase_invoice", id: purchaseInvoice.id }],
        journal_id: bankJournal,
        payment_date: today,
        payment_method: "sepa_ct",
        group: false,
        amount: null,
        communication: null,
    });
    expect(payments).toHaveLength(1);
    const batch = await api.post("/batch_payments/create", {
        execution_date: today,
        journal_id: bankJournal,
        payment_ids: payments,
    });
    const validated = await api.post("/batch_payments/validate", { id: batch.id });
    expect(validated.status).toBe("validated");

    const xml = (await api.download(`/batch_payments/xml?uuid=${batch.id}`)).body.toString();
    expect(xml).toContain("urn:iso:std:iso:20022:tech:xsd:pain.001.001.09");
    expect(xml).toContain(supplierIban);
    expect(xml).toContain(company.iban);
    expect(xml).toMatch(/<InstdAmt Ccy="EUR">605\.00<\/InstdAmt>/);
});

test("the first reminder for the unpaid invoice", async () => {
    const before: Json[] = await api.get("/followup/overview");
    expect(before).toHaveLength(1);
    expect(before[0].level_due_name).toBe("Eerste herinnering");

    await page.goto(`/fizetesi-felszolitas/reszletek/${customer.id}`);
    const [letter] = await Promise.all([
        page.waitForEvent("popup"),
        page.getByRole("button", { name: "Print (letter)" }).click(),
    ]);
    await expectPdfPopup(letter);
    await letter.close();

    await expect
        .poll(async () => (await api.get("/followup/overview"))[0].level)
        .toBe(1);
});

test("close the VAT return of the first quarter", async () => {
    const vatReturn = await api.post("/vat_returns/create", { period_start: "" });
    expect(vatReturn.period_start).toBe(inYear("01-01"));
    expect(vatReturn.grids).toEqual({ "03": "1000.00", "54": "210.00", "71": "210.00" });
    expect(vatReturn.balance_difference).toBe("0.00");

    await page.goto(`/afa-bevallas/reszletek/${vatReturn.id}`);
    await page.getByRole("button", { name: "Close", exact: true }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Close" }).click();
    await expect
        .poll(async () => (await api.get(`/vat_returns/get?uuid=${vatReturn.id}`)).status)
        .toBe("closed");

    const xml = (await api.download(`/vat_returns/xml?id=${vatReturn.id}`)).body.toString();
    expect(xml).toContain("VATConsignment");
});

test("close the fiscal year", async () => {
    const years: Json[] = (await api.get("/fiscal_years/list")) ?? [];
    if (!years.some((y) => y.name === currentYear)) {
        await api.post("/fiscal_years/create", {
            name: currentYear,
            start_date: `${currentYear}-01-01`,
            end_date: `${currentYear}-12-31`,
        });
    }
    const preview = await api.get(`/year_end/preview?fiscal_year_id=${fiscalYear.id}`);
    // 1000 + 800 sales, 500 purchases.
    expect(preview.result_of_year).toBe("1300.00");
    expect(preview.checks.filter((c: Json) => c.level === "error")).toEqual([]);

    await page.goto(`/uzleti-ev/zaras/${fiscalYear.id}`);
    await page.getByRole("button", { name: "Close fiscal year" }).click();
    await page
        .getByRole("alertdialog")
        .getByRole("button", { name: "Close fiscal year" })
        .click();
    await expect(page.getByTestId("year-end-done")).toBeVisible();

    const closed: Json[] = await api.get("/fiscal_years/list");
    expect(closed.find((y) => y.id === fiscalYear.id).status).toBe("closed");
});

test("another program: an API key, version 1, idempotency, a webhook and MCP", async () => {
    // docs/integrations.md. The bedrijfsbeheerder makes an integration with
    // the Verkoper role, a webhook to a local receiver and a key; the
    // program then creates a contact through /api/v1, twice with the same
    // idempotency key, and receives one signed contact.created event.
    const received: { headers: http.IncomingHttpHeaders; body: string }[] = [];
    const receiver = http.createServer((req, res) => {
        const chunks: Buffer[] = [];
        req.on("data", (c: Buffer) => chunks.push(c));
        req.on("end", () => {
            received.push({ headers: req.headers, body: Buffer.concat(chunks).toString() });
            res.writeHead(204).end();
        });
    });
    await new Promise<void>((resolve) => receiver.listen(0, "127.0.0.1", resolve));
    const port = (receiver.address() as AddressInfo).port;
    const program = await request.newContext({ baseURL: API_URL });
    try {
        const options = await api.get("/integrations/options");
        const verkoper = options.roles.find((r: Json) => r.key === "verkoper");
        const integrations: Json[] = await api.post("/integrations/create", {
            name: "Webwinkel",
            description: "Proefkoppeling",
            role_ids: [verkoper.id],
        });
        const integration = integrations.find((i) => i.name === "Webwinkel");
        const hook = await api.post("/integrations/webhooks/create", {
            integration_id: integration.id,
            name: "Nieuwe klanten",
            url: `http://127.0.0.1:${port}/hook`,
            events: ["contact.created"],
        });
        expect(hook.secret).toMatch(/^whsec_[0-9a-f]{64}$/);
        const created = await api.post("/integrations/keys/create", {
            integration_id: integration.id,
            name: "Productie",
            scopes: ["contacts:view", "contacts:create"],
            ip_allowlist: [],
        });
        expect(created.token).toMatch(/^obv_[0-9a-f]{32}_[0-9a-f]{12}_[0-9a-f]{64}$/);
        const auth = { Authorization: `Bearer ${created.token}` };

        const doc = await program.get("/api/v1/openapi.json");
        expect(doc.ok()).toBe(true);
        expect(Object.keys((await doc.json()).paths)).toContain("/api/v1/customers/create");

        const body = {
            id: null,
            customer_type: "legal",
            name: "Webwinkelklant Roos BV",
            contact_name: "Roos Claes",
            email: "roos@roos.example",
            phone_number: "+3250000000",
            vat_number: "",
            status: "active",
            is_customer: "true",
            is_supplier: "false",
            iban: "",
            bic: "",
            billing_address: address("Marktplein", "3", "8000", "Brugge"),
            mailing_address: null,
        };
        const send = () =>
            program.post("/api/v1/customers/create", {
                headers: { ...auth, "Idempotency-Key": "webwinkel-klant-1" },
                data: body,
            });
        const first = await send();
        expect(first.status(), await first.text()).toBeLessThan(300);
        const contact = (await first.json()).data;
        const again = await send();
        expect(again.status()).toBe(first.status());
        expect(again.headers()["idempotent-replayed"]).toBe("true");
        expect((await again.json()).data.id).toBe(contact.id);
        const other = await program.post("/api/v1/customers/create", {
            headers: { ...auth, "Idempotency-Key": "webwinkel-klant-1" },
            data: { ...body, name: "Iets anders BV" },
        });
        expect(other.status()).toBe(422);

        const list = await program.get("/api/v1/customers/list", { headers: auth });
        expect(list.ok()).toBe(true);
        expect((await list.text()).split("Webwinkelklant Roos BV").length).toBe(2);
        // Not in version 1, and never open to a key.
        expect((await program.get("/api/v1/journals/list", { headers: auth })).status()).toBe(404);
        expect((await program.get("/api/integrations/list", { headers: auth })).status()).toBe(403);

        // The same key through the MCP server (docs/mcp.md): refused until
        // the bedrijfsbeheerder turns MCP on for the integration; then the
        // read tools of the key's scopes, and no write tool while the write
        // tools are off.
        const mcp = (method: string, params: Json = {}) =>
            program.post("/mcp", {
                headers: {
                    ...auth,
                    "Content-Type": "application/json",
                    Accept: "application/json, text/event-stream",
                    "MCP-Protocol-Version": "2025-06-18",
                },
                data: { jsonrpc: "2.0", id: 1, method, params },
            });
        expect((await mcp("tools/list")).status()).toBe(403);
        const settings = await api.put("/mcp/settings/update", {
            integration_id: integration.id,
            enabled: true,
            write_tools: false,
        });
        expect(settings.endpoint).toMatch(/^https?:\/\/.+\/mcp$/);
        const tools = await mcp("tools/list");
        expect(tools.status(), await tools.text()).toBe(200);
        const names = (await tools.json()).result.tools.map((t: Json) => t.name);
        // approvals_get: every key reads the status of its own requests
        // (docs/approvals.md).
        expect(names).toEqual(["customers_list", "customers_get", "approvals_get"]);
        const called = await (
            await mcp("tools/call", { name: "customers_list", arguments: { page_size: 10 } })
        ).json();
        expect(called.result.isError).toBe(false);
        expect(JSON.stringify(called.result.structuredContent)).toContain("Webwinkelklant Roos BV");
        const write = await (
            await mcp("tools/call", { name: "customers_create", arguments: { body } })
        ).json();
        expect(write.error.data.reason).toBe("write_tools_disabled");

        await expect.poll(() => received.length, { timeout: 30_000 }).toBeGreaterThan(0);
        expect(received).toHaveLength(1);
        const [delivery] = received;
        expect(delivery.headers["obvia-event"]).toBe("contact.created");
        const signature = Object.fromEntries(
            String(delivery.headers["obvia-signature"])
                .split(",")
                .map((p) => p.split("=", 2)),
        );
        const expected = crypto
            .createHmac("sha256", hook.secret)
            .update(`${signature.t}.${delivery.body}`)
            .digest("hex");
        expect(signature.v1).toBe(expected);
        const event = JSON.parse(delivery.body);
        expect(event.type).toBe("contact.created");
        expect(event.data.id).toBe(contact.id);
        expect(event.data.name).toBe("Webwinkelklant Roos BV");

        // Approvals (docs/approvals.md): with "always" for this integration
        // its write waits (202) until a person approves it on the screen;
        // then it runs once, as the integration.
        await api.put("/approvals/policy/update", {
            expiry_days: 7,
            integrations: [{ integration_id: integration.id, mode: "always" }],
        });
        const waiting = await program.post("/api/v1/customers/create", {
            headers: { ...auth, "Idempotency-Key": "webwinkel-klant-2" },
            data: { ...body, name: "Webwinkelklant Lelie BV", email: "lelie@lelie.example" },
        });
        expect(waiting.status(), await waiting.text()).toBe(202);
        const approval = (await waiting.json()).data.approval;
        expect(approval.status).toBe("pending");
        expect(JSON.stringify(await api.get("/customers/list"))).not.toContain("Webwinkelklant Lelie BV");
        await page.goto("/jovahagyas/lista");
        await page.getByTestId("approval-row").first().getByRole("link").click();
        await expect(page.getByTestId("approval-body")).toContainText("Webwinkelklant Lelie BV");
        page.once("dialog", (dialog) => dialog.accept());
        await page.getByTestId("approval-approve").click();
        await expect(page.getByTestId("approval-status")).toHaveText("Carried out");
        const status = await program.get(`/api/v1/approvals/get?uuid=${approval.id}`, { headers: auth });
        expect((await status.json()).data.status).toBe("executed");
        expect(JSON.stringify(await api.get("/customers/list"))).toContain("Webwinkelklant Lelie BV");
        await api.put("/approvals/policy/update", {
            expiry_days: 7,
            integrations: [{ integration_id: integration.id, mode: "company" }],
        });
    } finally {
        await program.dispose();
        receiver.close();
    }
});

test("import contacts from a CSV file on the screen", async () => {
    // docs/migration.md. Two new contacts and one that is there (same VAT
    // number): the test changes nothing, the import creates two and
    // updates one; a second run of the same file changes nothing.
    const file = {
        name: "contacten.csv",
        mimeType: "text/csv",
        buffer: Buffer.from(
            [
                "Naam;BTW-nummer;E-mail;Telefoon;Straat;Huisnummer;Postcode;Gemeente;Land;Klant;Leverancier",
                "Klant Tulp NV;BE0876543270;info@tulp.example;+32 9 000 00 00;Stationsstraat;5;2000;Antwerpen;BE;ja;nee",
                "Klant Lelie BV;;lelie@lelie.example;+32 3 111 22 33;Kerkstraat;7;9000;Gent;BE;ja;nee",
                "Leverancier Roos CV;;roos@roos-cv.example;;Molenweg;2;3000;Leuven;BE;nee;ja",
                "",
            ].join("\r\n"),
        ),
    };
    const importOnce = async () => {
        await page.goto("/adat-import");
        await page.getByTestId("target").selectOption("contacts");
        await page.getByTestId("import-file").setInputFiles(file);
        await page.getByTestId("upload").click();
        await expect(page.getByTestId("map-0")).toHaveValue("name");
        await expect(page.getByTestId("map-1")).toHaveValue("vat_number");
        await page.getByTestId("test").click();
        await expect(page.getByTestId("execute")).toBeEnabled({ timeout: 30_000 });
        const before = await api.get("/customers/list");
        page.once("dialog", (dialog) => dialog.accept());
        await page.getByTestId("execute").click();
        await expect
            .poll(async () => (await api.get("/data_import/list"))[0]?.status, { timeout: 30_000 })
            .toBe("done");
        return { before, job: (await api.get("/data_import/list"))[0] };
    };

    const first = await importOnce();
    expect(first.job.summary).toMatchObject({ created: 2, updated: 1, errors: 0 });
    const list = JSON.stringify(await api.get("/customers/list"));
    expect(list).toContain("Klant Lelie BV");
    expect(list).toContain("Leverancier Roos CV");
    expect(list.split("Klant Tulp NV").length).toBe(2);

    const second = await importOnce();
    expect(second.job.summary).toMatchObject({ created: 0, updated: 0, unchanged: 3 });
});
