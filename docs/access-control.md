# Access control (roles and permissions)

Design of role-based access control inside a company and on the instance.
It closes backlog item 5 of `risks-and-roadmap.md` ("Roles inside a
company") and risk 3 of `architecture.md` ("No authorisation inside a
company"). The owner approved the 20 decisions at the end on 17 Dec 2026
(ADR 0016). Steps R0 and R1 are built (below, "Steps").

Principles:

- **Deny by default, in the server.** Every route declares the permission
  it needs; a route without one cannot be registered without failing a test,
  and a user without the permission gets 403 before the handler runs. The
  screens only hide what the server refuses; they decide nothing.
- **Roles are data per company**: standard roles shipped by Obvia, plus
  roles the company makes itself.
- **A permission is a module and an action.** Roles are sets of
  permissions. Scopes (per journal, per warehouse) narrow a user's rows.
- **Nobody is locked out by the migration**, and nobody gains rights they do
  not have today.

## Where we stand

State on 17 December 2026, `origin/main` (e03d0a1e); `land-nl` (0027db19)
where named. Line references are to `backend/`.

### Authentication

| Piece | Where | What it does |
|---|---|---|
| Access token | `src/manager/auth/dto/claims.rs:86` | JWT with `sub` (user), `active_tenant`, locale, time zone, refresh family; no role, no permission |
| `require_auth` | `src/manager/auth/middleware.rs:34` | checks the signature, issuer and audience, puts `Claims` in the request; layered on every router except register, login, e-mail verification, password reset and the API docs |
| `AuthenticatedUser` | `middleware.rs:62` | extractor that takes the `Claims` from the request; every handler uses it |
| Choosing the company | `src/manager/tenants/service.rs:176` | `/tenants/activate` checks the row in `user_tenants` (not deleted; `status` is not checked) and sets `active_tenant` in a new token |
| Membership after activation | `architecture.md`, "Isolation" | not checked per request; the token lives 5 minutes, the refresh reads the membership again |
| Company database | `src/common/mod.rs:231` and siblings | each handler takes `claims.active_tenant()` and gets that company's pool from `PgPoolManager` |

### Roles today

| Piece | Where | Fact |
|---|---|---|
| `user_tenants.role` | `migrations/main/20250530142325_create_base_data_structure.up.sql` | `varchar(32) not null default 'member'`; also `status` (default `'pending'`) and `invited_by` |
| Values written | `src/manager/tenants/repository.rs:340-346` | only `'owner'`, for the user who creates the company. No code adds a second user to a company: there is no invitation, no member list, no screen. A `'member'` row can only exist if it was inserted by hand |
| `users.status`, `users.invited_by` | same migration | upstream columns for invitations (`'invited'`), unused |
| `user_role` | `src/manager/tenants/repository.rs:66,265` | reads the role of a user in a company |
| Onboarding (main) | `src/countries/onboarding.rs:346` `require_owner` | installing or confirming the country: `'owner'` only, else 403 |
| Company delete | `src/manager/tenants/repository.rs:276` | only the user in `tenants.created_by` |
| KOR switch (`land-nl`) | `PUT /api/countries/small_business` in `countries/handler.rs` | `'owner'` or `'accountant'`, else 403 |
| XAF audit file (`land-nl`) | `src/tenant/audit_file/service.rs` `require_owner_or_accountant` | `'owner'` or `'accountant'`; `docs/country-nl.md:597`: "the same check as the onboarding until RBAC exists. No user has the role 'accountant' yet" |
| Everything else | all other handlers | no check: whoever has a token for the company may post, close a VAT period or a year, change accounts and settings |

`architecture.md` ("Authorisation inside a company") says no handler checks
the role; that was true before step A7. Today three checks exist, all by
comparing the string.

There is no instance administrator: the word "admin" appears only in the
error e-mail to the operator (`src/common/error.rs:238`). Any registered user
may create a company (`/tenants/create`).

### Routes

212 method routes in `src/tenant/*/routes.rs` and `src/countries/routes.rs`
(18 more in `src/manager`), each module with one `require_auth` layer. The
country middleware `require_feature` (`src/countries/middleware.rs:53`) is
already a per-route layer after `require_auth` that refuses by the company's
pack; `require_permission` follows the same pattern. The OpenAPI document
(`src/common/api_docs.rs`, 227 `handler::` paths) lists the routes and has
contract tests.

Columns that segregation of duties can use already exist:
`purchase_invoices.created_by_id` and `finalized_by_id`,
`accounting_entries.posted_by_id`, `bank_statements.posted_by_id`,
`vat_returns.closed_by_id`, `accounting_fiscal_years.closed_by_id`.

### Screens

`frontend/src/components/app-sidebar.tsx` builds the menu from a fixed list.
Items are filtered by login, active company and the company's pack (`report`
key, line 349 onward, through `useCompanyPack`). The same filter takes a
`permission` key in this design. No screen shows users of a company.

## Model

```
main database                         company database
  users (is_instance_admin)            roles (key, name, standard, all_permissions)
  user_tenants (membership)  ───────►  role_permissions (role, module, action)
  invitations                          user_roles (user, role)
  instance_audit                       user_scopes (user, journal | warehouse)
                                       access_audit (append-only)
```

| Table | Database | Holds |
|---|---|---|
| `user_tenants` | main | membership only: may this user open this company at all. `role` stays (upstream column), written as today, no longer read |
| `users.is_instance_admin` | main | the systeembeheerder flag |
| `invitations` | main | e-mail, company, roles to grant, hash of the token, expiry, invited by, accepted at |
| `instance_audit` | main | actions of the systeembeheerder |
| `roles` | company | standard and custom roles: `key` (unique), `name`, `description`, `standard` (bool), `all_permissions` (bool, only for bedrijfsbeheerder) |
| `role_permissions` | company | `(role_id, module, action)`, primary key on the three |
| `user_roles` | company | `(user_id, role_id)`, `granted_by_id`, `granted_at`; a user may have several roles, the permissions add up |
| `user_scopes` | company | `(user_id, kind, target_id)` with `kind` `journal` or `warehouse`, foreign key to `accounting_journals` or `warehouses`; no rows of a kind = all |
| `access_audit` | company | permission changes and refused attempts (below); append-only by trigger |

Why the roles live in the company database: scopes point to journals and
warehouses of that database (foreign keys), custom roles belong to the
company, the audit stays with the company's data (back-up, export, deletion
together), and a self-hosted company keeps its rights with its data. The
company database already has its own `users` table (copied from main), so
`user_roles.user_id` has a foreign key.

Consequence for a self-hosted company: whoever administers its database can
change its roles. That is the case for all its data today; documented, not
prevented.

### Permission catalogue in code

```rust
pub enum Module { Company, Users, Contacts, Products, Quotes, SalesInvoices, ... }
pub enum Action { View, Create, Update, Delete, Approve, Post, Export, File, Close, Administer }

/// The pairs that exist; a role can hold no other.
pub const CATALOGUE: &[(Module, &[Action])] = &[ ... ];

pub enum Permission { Grant(Module, Action), Member, SelfService, Instance, Derived }
```

Built in R0: `backend/src/access/mod.rs` (26 modules since R1).

The catalogue (which module has which actions) is code, the roles are data.
`role_permissions` stores `module` and `action` as text; the server refuses
a pair that is not in the catalogue, and a test checks every standard role
against it. A new module (production, projects) adds an enum value, its
pairs in the catalogue and its routes; the bedrijfsbeheerder has it at once
(`all_permissions`), other standard roles get it from the code (below), and
custom roles do not get it until someone grants it (deny by default).

### Actions

| Action | Meaning | Examples today |
|---|---|---|
| view | read records, lists, select lists, a PDF of one record | `/get`, `/list`, `/select_list`, `/print`, reports on screen |
| create | make a draft or a new record | `/create`, `/import` of a bank statement, a credit note draft |
| update | change a draft or a record that may still change | `/update`, `/save`, allocate a bank line |
| delete | delete a draft or an unused record | `/delete` |
| approve | approve a document before it is final (segregation of duties) | purchase invoice approval (R6); payment authorisation (later) |
| post | make final and book (definitief boeken); gives a number and an entry | finalize invoice or purchase invoice, issue a quote, post an entry, post a bank statement, reverse an entry, send a final invoice |
| export | take data out for reading or audit | XAF, PDF of reports and returns, general ledger, list downloads |
| file | produce or submit the official file of a declaration (indienen) | Intervat XML of a return and the listings, Belcotax JSONL, NBB XBRL, KvK filing; later direct filing (`open-points.md`) |
| close | close a period or a year | close a VAT period (ADR 0015), close a fiscal year |
| administer | settings of the module | journals and chart templates, invoicing settings, Peppol registration, KOR switch, users and roles |

The split of export and file is decision 6: the auditor may read and export
everything, but produces no declaration file.

### Modules and routes

Every route below gets exactly one permission. "std" is the usual mapping:
`get`, `get_resolved`, `get_full`, `list`, `select_list`, `print` = view;
`create` = create; `update` = update; `delete` = delete.

| Module | Routes | Mapping |
|---|---|---|
| company | `owner_profile/*`, `invoicing_settings/*`, `onboarding` (GET, POST, `/confirm`), `tenants/delete` | view: `get_full`, `invoicing_settings/get`, onboarding GET; administer: `owner_profile/update`, `invoicing_settings/update`, onboarding POST and `/confirm` (`require_owner` until R2), company delete (decision 18: the creator rule is dropped since R2; `tenants/delete` names the company in its body, so the permission is checked in that company, not in the active one) |
| users | new: members, invitations, roles, scopes, `access_audit` | view: members and roles; administer: invite, remove, grant, role editor, scopes |
| audit_log | new: `access_audit` | view, export |
| contacts | `customers/*` (customers and suppliers), `address/select_list`, `peppol/verify_customer` | std; `print` view; `verify_customer` update |
| products | `products/*`, `services/*` | std |
| taxes | `taxes/*` | std |
| quotes | `quotes/*` | std; `issue` post; `set_status` update; `to_invoice` sales_invoices.create; `send` post; `confirm` sales_orders.post (and quotes.update in the handler) |
| sales_orders | `sales_orders/*` | std; `confirm`, `cancel`, `send` post; `to_invoice` sales_invoices.create (and sales_orders.view in the handler); `to_delivery` deliveries.create (and sales_orders.view in the handler) |
| deliveries | `delivery_notes/*` | std (no create route: notes are made by confirming an order, as backorder, or by `sales_orders/to_delivery`); `validate`, `cancel` post |
| sales_invoices | `invoices/*`, `peppol/send` | std; `credit` create; `finalize` post; `send`, `peppol/send` post |
| purchase_invoices | `purchase_invoices/*`, `import_declarations/*`, `peppol/inbox`, `peppol/xml`, `peppol/fetch`, `peppol/refresh`, `peppol/retry_import` | std; `credit` create; import declaration `finalize` post; `finalize` post; `attachments/get` view, `attachments/upload` and `/delete` update; inbox and xml view; fetch, refresh, retry_import create; `approve` (R6) approve |
| peppol | `peppol/status`, `peppol/register_company` | view, administer |
| bank | `bank_statements/*` | std; `import` create; `lines/allocate`, `unallocate`, `accept_suggestion` update; `open_documents` view; `post` post |
| payments | `payments/*`, `batch_payments/*` ([payments.md](payments.md)) | `payables`, `list`, `get`, `vendor`, settings GET, batch `list`, `get` view; `register`, batch `create` create; `update`, batch `update`, `submit` update; `cancel`, batch `cancel` delete; batch `approve`, `to_approve` approve; batch `validate` post; batch `xml` export; `vendor/trust` contacts.approve; `vendor/method` contacts.update; settings PUT company.administer; batch `open_bank_lines` bank.view; batch `reconcile` bank.update |
| followup | `followup/*` ([followup.md](followup.md)) | `overview`, `count`, `customer`, `preview`, `pdf`, `levels` GET, `settings` GET view; `overview_csv` export; `send`, `postpone`, `exclude`, `note`, `block`, `interest_invoice` update (`interest_invoice` also sales_invoices.create in the handler); `levels` PUT, `settings` PUT administer (decision 28) |
| journal_entries | `journal_entries/*` | std; `post`, `reverse` post |
| accounts | `accounts/*` | std; `load_template` administer |
| journals | `journals/*` | std; `create_defaults` administer |
| fiscal_years | `fiscal_years/*` | std (create, update, delete of open years); closing is year_end |
| opening_balances | `opening_balances/*` | std; `save` update; `import` create; `open_items` view; `post` post |
| accounting_reports | `accounting_reports/*`, `partner_reports/*`, `audit_file/xaf` (`land-nl`) | `trial_balance`, `general_ledger`, `partner_reports/aged`, `partner_reports/partner_ledger` view; their downloads (`partner_reports/*/csv`, `*/pdf`) and XAF export |
| vat_returns | `vat_returns/*`, `countries/small_business` (`land-nl`) | std; `lines`, `without_grids` view; `close` close; `xml` file; `pdf` (`land-nl`) export; KOR GET view, PUT administer |
| vat_listings | `vat_listings/*`, `icp/*` (`land-nl`) | `clients`, `intra`, `icp/view` view; `clients_xml`, `intra_xml` file; `icp/pdf` export |
| fiches_28150 | `fiches_28150/*` | `beneficiary` GET, `report` view; `beneficiary` PUT, `beneficiary/check` update; `jsonl` file |
| annual_accounts | `annual_accounts/*`, `kvk_filing/*` (`land-nl`) | `company` GET, `get`, `kvk_filing/view` view; `company` PUT, `save`, `previous_filing` POST update and DELETE delete; `xbrl`, `kvk_filing/pdf` file; `pdf` export |
| year_end | `year_end/*` | `preview`, `simulate` view; `close` close |
| warehouses | `warehouses/*` | std |
| stock | `inventory/*`, `inventory_movements/*` | std, scoped per warehouse |
| stock_reservations | `inventory_reservations/*` | std, scoped per warehouse; a module of its own since R1, so the verkoper can reserve without moving stock |
| work | `tasks/*`, `worksheets/*`, `handover_and_acceptance/*` | std |
| stock_valuation | `stock_valuation/*`, `landed_costs/*` ([stock-valuation.md](stock-valuation.md)) | report, layers, settings, categories, products, opening GET, closings, `landed_costs` `list`, `get`, `receipts` view; `report_csv`, `report_pdf` export; `run`, products PUT, landed cost `cancel` update; landed cost `save` create, `delete` delete; `opening`, `price_difference`, landed cost `validate` post; `closing` close; settings PUT, categories POST and `delete` administer |
| assets | `assets/*` ([assets.md](assets.md)) | `list`, `get`, `count`, `models`, `settings`, `register`, `purchase_lines` view; `register_csv`, `register_pdf` export; `save`, `from_purchase` create; `delete` delete (drafts only); `confirm`, `post_until`, `pause`, `resume`, `modify`, `dispose` post; `models` POST, `models/delete`, `models/from_template`, settings PUT administer. No update: a running asset changes only through Modify (post) |
| purchase_orders | `purchase_orders/*`, `supplier_prices/*` ([purchase-orders.md](purchase-orders.md)) | `list`, `get`, `count`, `print`, `vendor_price`, settings GET, vendor price `list`, `get` view; `create` create; `update`, `draft`, vendor price `save` update; `delete`, vendor price `delete` delete; `confirm`, `send`, `cancel`, `lock`, `unlock` post; `approve` approve; settings PUT administer (and approve to change the approval). `to_bill` purchase_invoices.create, `link_bill`, `unlink_bill` and `match` purchase_invoices.update, `bill_match` purchase_invoices.view (each with purchase_orders.view in the handler); `to_receipt` receipts.create |
| receipts | `purchase_receipts/*` ([purchase-orders.md](purchase-orders.md)) | `list`, `get`, `count`, `print` view; `return` create; `update` update; `delete` delete; `validate` post. No prices on any of these routes (decision 31) |
| integrations | `integrations/*` ([integrations.md](integrations.md)): integrations, API keys, webhooks, deliveries | `list`, `options`, webhook `list`, `deliveries` view; `create`, `update`, `keys/create`, `keys/revoke`, webhook `create`, `update`, `delete`, `resend` administer (decision 32). Never held by an API key |
| data_export | `data_export/*` ([data-export.md](data-export.md)) | `list` view; `start`, `download` export (decision 32). Never held by an API key |
| data_import | `data_import/*` ([migration.md](migration.md)) | `targets`, `example`, `list`, `get`, `errors_csv`, `templates`, `odoo/connections` view; `upload`, `mapping`, `test`, `templates/save`, `odoo/fetch` create; `execute` post; `delete`, `templates/delete` delete; Odoo connections `save`, `delete`, `check` administer (decision 33). Besides, the target's own permissions, checked in the handler (`Target::needs`). Never held by an API key |
| approvals | `approvals/*` ([approvals.md](approvals.md)): requests of integrations that wait for a person | `list`, `pending_count`, `get` view; `approve`, `reject` approve (and the permission of the request's operation, in the handler); `policy` GET integrations.view, `policy/update` integrations.administer (decision 37, proposed). Never held by an API key; a key reads only its own requests through `GET /api/v1/approvals/get` (`Permission::Member`) |
| (derived) | `comments/post`, `comments/delete`, `activity_feed/list` | not a module of their own: a comment needs view on the module of the record it belongs to (delete: also its author, or users.administer); the activity feed lists only events of modules the user may view |
| (member) | `countries/`, `countries/legal_mentions`, `countries/company` | any member of the active company: country data the screens need (menu, forms); declared as `Permission::Member`, not left empty |
| (self) | `tenants/list`, `tenants/get*`, `tenants/activate` | the user's own account and companies; `Permission::SelfService` |
| (self before two-factor) | `access`, `users/get_claims`, `users/two_factor/*` | open before the second factor is passed (R4c); `Permission::TwoFactorSetup` |
| (instance) | `tenants/create`, new instance screens | systeembeheerder, or any user while the instance allows self-service companies (decision 16) |
| (public) | register, login, verify e-mail, new password, refresh, logout, API docs | `PUBLIC_ROUTES`, an explicit list |

Select lists of other modules: a form needs the select list of the module
it uses (an invoice line needs taxes and products; a purchase invoice needs
accounts). The standard roles therefore include view on the modules whose
lists their forms use (table below). No special "lookup" permission.

## Roles

### Systeembeheerder (instance)

Not a company role. `users.is_instance_admin`, set from the server's command
line (decision 15), never from a screen by the user himself.

| May | May not |
|---|---|
| list companies (name, size, created, status), create, suspend, delete | open a company's data without being a member |
| block a user, reset a user's two-factor authentication | change roles inside a company in a screen |
| choose whether users may create companies themselves (decision 16) | |
| recovery: make a member bedrijfsbeheerder of a company that has none left (break glass), from the command line; logged in `instance_audit` and in that company's `access_audit`, shown to its bedrijfsbeheerders | |

### Standard company roles

Shipped by Obvia, the same in every company, kept up to date by the server
at start (as the VAT grids are back-filled after migrations): it writes the
permissions of each standard role from the code. Standard roles cannot be
edited; a company copies one to a custom role to adapt it (decision 3).

V view, C create, U update, D delete, A approve, P post, E export, F file,
Cl close, Ad administer. "all" = every action of the module in the
catalogue. Empty = none.

| Module | bedrijfs-beheerder | financieel directeur | boekhouder | verkoper | aankoper | magazijn-medewerker | auditor | externe accountant |
|---|---|---|---|---|---|---|---|---|
| company | all | V | all but AD (decision 26) | V (decision 21) | V (decision 21) | V (decision 21) | V | V |
| users | all | V | | | | | V | |
| audit_log | all | V E | all (decision 26) | | | | V E | V E |
| contacts | all | V C U A (decision 27) | all but A (decision 27) | V C U | V C U | | V E | V E |
| products | all | V | all | V | V C U | V | V E | V E |
| taxes | all | V C U | all | V | V | | V E | V E |
| quotes | all | V | all | V C U D P | | | V E | V E |
| sales_orders | all | V | all | V C U D P E | V | | V E | V E |
| deliveries | all | V | all | V | V | V U P | V E | V E |
| sales_invoices | all | V A E | all | V C U D P | | | V E | V E |
| purchase_invoices | all | V A P E | all | | V C U D | | V E | V E |
| peppol | all | V | all | V (decision 21) | | | V | V |
| bank | all | V C U D P A E | all | | | | V E | V E |
| payments (decision 27) | all | V C U D A P E | all but A | | | | V | V |
| followup (decision 28) | all | V U E Ad | all | V U | | | V E | V E |
| journal_entries | all | V C U D P E | all | | | | V E | V E |
| accounts | all | V C U D | all | | V | | V E | V E |
| journals | all | V C U Ad | all | | V | | V E | V E |
| fiscal_years | all | V C U D | all | | | | V | V |
| opening_balances | all | V C U D P | all | | | | V E | V E |
| accounting_reports | all | V E | all | | | | V E | V E |
| vat_returns | all | V C U D Cl F E Ad | all (decision 26) | | | | V E | V C U D Cl F E Ad |
| vat_listings | all | V F E | all | | | | V E | V F E |
| fiches_28150 | all | V U F | all | | | | V | V U F (decision 7) |
| annual_accounts | all | V U D F E | all | | | | V E | V U D F E (decision 7) |
| year_end | all | V Cl | all (decision 26) | | | | V | V |
| warehouses | all | V | all | V | V | V | V | |
| stock | all | V | all | V | V | V C U D | V E | |
| stock_reservations | all | V | all | V C U D | V | V C U D | V E | |
| work | all | V | all | V C U D (decision 20) | | | V | |
| stock_valuation (decision 29) | all | all | all | | V C U D | | V E | V E |
| assets (decision 29) | all | V C D P E Ad | all | | | | V E | V E |
| purchase_orders (decision 31) | all | all | V E | | V C U D P E Ad | | V E | V E |
| receipts (decision 31) | all | all | V E | | all | V C U P | V E | V E |
| integrations (decision 32) | all | | | | | | | |
| data_export (decision 32) | all | | | | | | | V E |
| data_import (decision 33) | all | V | all | | | | V | |
| approvals (decision 37, proposed) | all | V A | all | | | | V | |

Notes:

- **bedrijfsbeheerder** (company admin) has `all_permissions`: every pair of
  the catalogue, also of modules added later. At least one active member has
  this role at all times (below).
- **financieel directeur**: all of finance including closing and approval,
  no user administration (decision 9 for the VAT close).
- **boekhouder** (decision 26, owner 19 Dec 2026): may do and see
  everything except user and role administration (module users), which
  stays with the bedrijfsbeheerder (security, two-factor). Coded as every
  catalogue pair except users.view, users.administer and company.administer,
  so modules added later reach him too. He closes VAT returns and the year:
  this revises decision 9 for him. Deleting the company and its settings
  (company.administer: invoicing settings, onboarding, country pack) stay
  with the bedrijfsbeheerder, who has two-factor (confirmed by the owner,
  23 Dec 2026).
- **verkoper** (decision 26): customers, quotes, orders and the invoices of
  his orders (sales_invoices up to final and sending, decision 8),
  reservations of stock. No view of the accounting: no accounts, journals,
  journal entries, bank, VAT or reports. The contact form shows the
  expense account of a supplier (and reads `accounts/select_list`) only
  with accounts.view; the quote, order and invoice forms need no account
  or journal (the server takes them from the invoicing settings). Purchase
  prices: products have no cost price field today and the verkoper has no
  purchase_invoices access. The price of a stock movement is what the goods
  cost: the server leaves `unit_price` and `total_price` out (screen, list
  and PDF of the movement) for users without purchase_invoices.view, the
  stand-in for "may see cost prices" until a cost price permission exists.
  That future cost price or margin permission is not given to the verkoper
  or the magazijnmedewerker.
- **aankoper**: suppliers, products, registers purchase invoices as drafts;
  does not make them final.
- **magazijnmedewerker** (decision 26): only the delivery work. Delivery
  notes view, update (warehouse, planned day, quantities) and post
  (validate, cancel); no create or delete (notes come from the confirmed
  orders, the rest as backorder). Stock movements and reservations, scoped
  per warehouse. No sales orders, contacts or work: the delivery note
  carries the customer name, the delivery address, the lines and the
  quantities, without prices (screen and PDF); the order number shows
  without a link. The Leveringen list is his agenda (planned day; today,
  this week, all open). His start page shows the Voorraad app and the
  Instellingen tile with the company list (as for every user).
  The services list stands in the Voorraad app (a shortcut in Werk) and
  asks products.view, as the server does; so the aankoper and the externe
  accountant reach it, and the magazijnmedewerker sees no Werk app.
- **auditor**: read-only and export everywhere, no declaration files, sees
  the user list and the audit log.
- **externe accountant**: reads and exports, does the VAT returns and
  listings (close, file, KOR switch), no user administration; 281.50 and
  annual account per decision 7. Replaces the `'accountant'` value of
  `land-nl`.
- **lid (overgang)**: only for the migration (below); not offered for new
  users.
- Decision 21 (owner, 17 Dec 2026): the forms need a few reads outside the
  role's own modules. Company view for verkoper, aankoper and
  magazijnmedewerker (the invoicing settings of the document forms, the
  onboarding state); work view for the boekhouder (the services list of the
  invoice form, `tasks/select_list?list=services`; products view he had);
  peppol view for the verkoper (the Peppol option when finalizing). Sending
  over Peppol is `peppol/send`, sales_invoices.post, which the verkoper
  holds (decision 8). The test `the_main_screens_of_every_role_are_permitted`
  checks, per role, every request of its main screens (traced from the
  frontend) against the role, with the `?list=` of the select lists.
- No roles for production or projects: those modules do not exist. Adding
  one is a module in the catalogue plus, if needed, a standard role in the
  code.

### Custom roles

The bedrijfsbeheerder (or whoever has users.administer) makes a role:
name, description, and a grid of modules and actions with checkboxes, only
pairs from the catalogue. A custom role can start as a copy of a standard
role. Deleting a role that users still hold is refused.

## Enforcement

### In the server

```rust
// routes.rs
.route("/post", post(handler::post::<A>)
    .route_layer(permission(&module, JournalEntries, Post)))
```

`permission(...)` adds a layer `require_permission` after `require_auth`:

1. takes the `Claims`; without an active company: 403;
2. checks the membership in the main database (row in `user_tenants` not
   deleted, `status` active, user not blocked): this closes the 5-minute
   window in which a removed member still works;
3. reads the user's permissions and scopes in the company database (one
   query over `user_roles`, `role_permissions`, `roles.all_permissions`,
   `user_scopes`);
4. without the permission: 403 with a translated message key (ADR 0003),
   an entry in `access_audit`, and the handler never runs;
5. with it: puts `Access { user, tenant, permissions, scopes }` in the
   request for the handler and the service (scopes, segregation of duties).

Per request, two small queries. A cache is added only if measured
(open question 1).

Records outside a scope answer 404, not 403, so their existence does not
leak (decision 11). Segregation-of-duties refusals answer 422 with the rule
("you registered this invoice; another user approves it").

The three existing string checks are replaced: `require_owner` (onboarding)
by company.administer, the `land-nl` checks by vat_returns.administer (KOR)
and accounting_reports.export (XAF).

Background work (Peppol polling, `tenant/peppol/jobs.rs`) runs without a
user and is not behind routes; it keeps working as the system and is
recorded as such where it writes.

### Escalation rules

- Only users.administer changes members, roles and scopes.
- Nobody changes his own roles or scopes.
- A user grants only roles whose permissions he holds himself, and builds
  custom roles only from permissions he holds (the bedrijfsbeheerder holds
  all).
- The last bedrijfsbeheerder cannot be removed, lose the role or be blocked:
  the change is refused in the same transaction (the company's access lock,
  which every change of members and roles takes; built in R4a).
- Removing a member deletes his `user_roles` and `user_scopes`, and his next
  request fails at step 2.

### In the screens

- `GET /api/access` (member of the active company): roles, permissions as
  `module:action` strings, scopes. Read after activating a company and after
  a 403.
- One cache for the app (`access/lib/use_access.ts`, like the company pack), hook `useCan(module, action)`.
- Sidebar items get a `permission` key, filtered like `report`. Buttons
  (new, final, close, export, file) are hidden without the permission. A
  route the user may not open shows "no access" instead of an empty list.
- The screens never decide alone: a hidden button whose route is called
  anyway gets 403 from the server.

New screens (R4b, built): members (list, roles, suspend, remove),
invitations, roles (standard read-only, custom editable as a grid), audit
log; scopes come with R5.

## Scopes

| Scope | Now | Applies to | How |
|---|---|---|---|
| journal | yes | journal entries, bank statements (financial journals), sales and purchase invoices (their journal), opening balances | list queries filter `journal_id = ANY($scope)`; get, update, post check the row; create checks the target journal; select lists of journals show only those in scope |
| warehouse | yes | inventory, movements, reservations, warehouse list | filter and check on `warehouse_id`, the same way |
| legal entity, department, project | no | | extension point only: `user_scopes.kind` is text, `Access.scopes` a map per kind, the repository filter takes the scope of its kind. Nothing is built until those concepts exist in the data |

A user without rows of a kind has no restriction of that kind. A scope
narrows, never widens: it does not give permissions.

Reports (trial balance, general ledger, VAT return, annual account) cover
all journals; a user with a journal scope sees them only with the separate
permission on the report module (decision 10). The standard roles have no
scopes; the bedrijfsbeheerder sets them per user.

The inventory modules are upstream (`docs/upstream-strategy.md`): their
repository change is one extra filter per query, in commits of its own.

## Segregation of duties

| Rule | Where | When |
|---|---|---|
| Purchase invoice: whoever registers (`created_by_id`, last editor) does not approve | new approval step: status draft, to approve, approved, final; `approved_by_id` with a check and trigger `approved_by_id <> created_by_id`; a change after approval clears it | R6; this is the open point "Approval of a purchase invoice before it is posted" (`open-points.md`, 3 Dec 2026, "after section 5, when needed") |
| Purchase invoice: approval required above an amount | company setting (amount, or always, or never) | R6 |
| Payment authorisation: whoever prepares a batch payment does not approve it | built 23 Dec 2026 ([payments.md](payments.md)): company setting "approval of batch payments" (on by default); the batch is submitted (payments.update) and approved (payments.approve) by a user without a part in it (not who created or submitted it, registered or changed one of its payments, changed the batch, or trusted or changed the IBAN of one of its vendors: `batch_payments_conflict`), checked in the server and by trigger `batch_payments_guard`; only an approved batch can be validated, which makes the pain.001 file. A refused approval is written to `payment_events` and `access_audit` (`sod_refused`). Any change to an approved batch clears the approval | built |
| Supplier IBAN change | built 23 Dec 2026: a vendor IBAN is "trusted" (Vertrouwd) only after a user with contacts.approve, other than who changed it last, marks the IBAN he sees (audited in `payment_events`, refusals also in `access_audit`); a changed IBAN is untrusted again (trigger `customers_iban_trust`) and blocks SEPA payments and validation | built |
| Roles and users | nobody changes his own roles; the audit log cannot be changed by anyone | R2, R4 |
| Role conflicts | the role editor and member screen warn when one user can both register and approve purchase invoices, or prepare and authorise payments | R4 |

Small companies have one or two users, so segregation of duties is a
company setting, off by default; when on, the server and the database
enforce it, and the company must have two users with the rights (decision
12). Without the setting, the approval step can still be used as a
workflow.

## Migration of existing companies

| Today | After R1 |
|---|---|
| `user_tenants.role = 'owner'` | role bedrijfsbeheerder |
| `'member'` | role **lid (overgang)**: every permission except users.administer and company.administer: today's rights minus user and company administration. Onboarding is owner-only today; the owner profile and the invoicing settings, which any member may change today, become company.administer too. Nobody gains rights, and nobody loses access to the bookkeeping (decision 1) |
| `'accountant'` (`land-nl`, no user has it) | externe accountant |
| any other value | lid (overgang), and a warning in the server log |
| a company without any `'owner'` row | its creator (`tenants.created_by`) gets bedrijfsbeheerder if still a member; otherwise the members keep lid (overgang) and the systeembeheerder is told to use the recovery command |

The migration runs at server start after the company migrations, per
company, writes one `access_audit` entry per grant (actor "migration"), and
does nothing on a second run. The bedrijfsbeheerder sees a notice while
members still hold lid (overgang) (on the dashboard and the members page, since R4b). In practice only owners exist today
(no code adds a member), so the transitional role is a safety net.

`user_tenants.role` keeps being written (`'owner'` for the creator,
`'member'` for invited users) for upstream compatibility; the server no
longer reads it after R2.

## Audit log

`access_audit` in the company database, append-only (trigger refuses
UPDATE and DELETE, as ADR 0004), `uuidv7` ids.

| Field | Content |
|---|---|
| `at` | time |
| `actor_user_id` | who; null for migration and system, with `actor_kind` (user, migration, instance_admin, system, integration); a call through the MCP server is an integration entry with `"channel": "mcp"` in `detail` |
| `event` | role_created, role_changed, role_deleted, role_granted, role_revoked, scope_changed, member_invited, member_joined, member_removed, member_blocked, recovery_grant, denied, sod_refused; since point 9 and 11 also the integration, key, webhook, export and import events and `mcp_tool_call` (a write tool call through MCP, `mcp.md`) |
| `subject_user_id`, `role_id` | where it applies |
| `detail` | JSON: for changes the permissions added and removed; for a refusal the route template (`/api/vat_returns/close`, never the query string or body), method and the missing permission |
| `request_id` | correlation with the server log |

Not logged: tokens, passwords, two-factor codes, request bodies, amounts,
names of customers or suppliers, query strings, IP addresses (decision 13).
Refusals are throttled: at most one entry per user, route and minute, with
a count. The audit log screen shows it to users with audit_log.view;
export as CSV with audit_log.export. Retention: as long as the company
(open question 2).

Instance actions go to `instance_audit` in the main database with the same
rules.

## Tests

| Test | What it proves |
|---|---|
| Route matrix (deny by default) | builds the full router of `common/init.rs` with a mock state; for every operation of the OpenAPI document, a request with a valid token of a member without permissions gets 403 and no repository mock is called. A source test counts the method routes in every `routes.rs` and compares them with the OpenAPI operations, so a route missing from the docs fails too. A new route without a permission fails both |
| Permission table | the declared permission of every route is written to `backend/testing/permissions.txt` and compared, as a golden file: a changed or new permission shows in the review diff and is rewritten only on purpose |
| Catalogue | every standard role holds only catalogue pairs; every catalogue module has at least one route; `all_permissions` only on bedrijfsbeheerder |
| Positive per role | per standard role, one allowed and one refused route per module, from the role table above |
| Escalation | a user with users.administer but no vat_returns.close cannot make a role with it, cannot grant bedrijfsbeheerder, cannot change his own roles; removing the last bedrijfsbeheerder is refused; a removed member's still valid token gets 403 at once; a blocked user gets 403 |
| Cross-tenant | user is bedrijfsbeheerder in A and verkoper in B: with B active, admin routes give 403; a role or scope id of A used in B gives 404; a token whose active company the user left gives 403; roles of A do not appear in B |
| Scopes | a journal-scoped user lists, gets, posts only in his journals; a record outside gives 404; same for warehouses |
| Segregation of duties | SQL test script in `backend/testing/sql/` for the approval trigger; handler test for the 422 |
| Audit | every change writes one entry; a refusal writes one throttled entry; the log holds no body, token or query string; UPDATE and DELETE on it fail |
| Screens | `useCan` and the sidebar filter in `vitest`; a browser test with a verkoper and an auditor |
| Migration | owner, member, accountant, unknown value and a company without owner, each on a test database; a second run changes nothing |

AI and MCP (built 26 Dec 2026, [mcp.md](mcp.md), ADR 0020 and decision 34
approved by the owner, 26 Dec 2026): an AI assistant works through the MCP server at `/mcp` with the
API key of an integration, never with a person's token. Each tool is an
operation of `/api/v1` and declares that route's permission; a tool call
is dispatched in process through the router of version 1, so the route's
permission layer, module gate, forbidden areas and idempotency decide, as
for the API. It never has a path around the checks. The tool list shown
to the model is filtered by the same check (`crates/app/src/tests/mcp.rs`
compares it with the routes for every standard role, key scope set,
inactive app and write setting); refusals are logged as the
integration's with `"channel": "mcp"`, write tool calls as
`mcp_tool_call`. What the assistant may do is what the key may: narrower
than its integration's roles, never wider.

## Steps

Each step is a separate merge, all existing tests stay green, golden files
unchanged. R0-R3 come before a company gets a second user (backlog 5).

| Step | Content | Size |
|---|---|---|
| R0 (built 17 Dec 2026) | ADR "role-based access control" (0016); `Module`, `Action`, catalogue; `permission(...)` declared on all 212 routes (and the 10 of `manager`) in **report mode** (checks and writes the would-be refusal to the server log, refuses nothing); the route matrix and the permission table tests (the matrix asserts "declared" in this step) | medium |
| R1 (built 17 Dec 2026) | Tables in the main and company databases; standard roles written at start from the code; migration of `owner`, `member`, `accountant`; `is_instance_admin` and the server command for the first systeembeheerder and for recovery; `access_audit` with its trigger | medium |
| R2 (built 17 Dec 2026) | Enforcement: `require_permission` refuses (deny by default), membership checked per request, `Access` in the request, 403 and audit of refusals; the three string checks replaced; the matrix test asserts 403; escalation and cross-tenant tests | medium |
| R3 (built 17 Dec 2026) | Screens: `GET /api/access`, `useCan`, sidebar and buttons, "no access" page, 403 handling | medium |
| R4a (built 18 Dec 2026) | Server: invitations (e-mail link, 7 days, token stored as hash), members, grant and revoke, custom roles, escalation rules, last-admin guard, audit log routes | large |
| R4c (built 18 Dec 2026) | Two-factor authentication required for the bedrijfsbeheerder and the systeembeheerder (decision 17): TOTP with an encrypted secret, recovery codes, the `mfa` claim checked per request, setup screens, `access reset-2fa` | medium |
| R4b (built 18 Dec 2026) | Screens: members, invitations and the invitation page, roles grid, audit log, notice for lid (overgang). Scopes come with R5, conflict warnings with R6 | large |
| R5 | Scopes per journal and per warehouse: repository filters, 404 outside scope, tests | medium |
| R6 | Purchase invoice approval (open point of 3 Dec 2026) with segregation of duties as a company setting; SQL test script | medium |
| R7 | Systeembeheerder screens: companies, users, the self-service setting shown (the setting itself is in the config since R2), recovery visible | small |
| later | payment authorisation and IBAN confirmation (with pain.001); scopes per legal entity, department, project when those exist; roles for production and projects when those modules exist | |

### R0 as built (17 Dec 2026)

| Piece | Where |
|---|---|
| Catalogue, `Permission`, `PUBLIC_ROUTES` | `backend/src/access/mod.rs` |
| Layer `permission(&state, module, action)` (since R1; `permission(module, action)` in R0) and `requires(permission)`, a `route_layer` on every method route | `backend/src/access/layer.rs`, every `routes.rs` |
| Route test: every OpenAPI operation that is not public is probed through the full router and must answer with its declared permission, from the catalogue; every catalogue module except users and audit_log (R4) has a route | `backend/crates/app/src/tests/access.rs` |
| Source test: the routes read from the source (method and full path, comments and test code skipped, any handler form) are exactly the OpenAPI operations; `.route(` only in `routes.rs`, nested routers built inline, no `route_service`, `nest_service` or `fallback` | `backend/crates/app/src/tests/route_source.rs`, `tests.rs` |
| The probe passes `require_feature` whatever the pack (test builds only), so country-gated routes are probed too | `backend/src/countries/middleware.rs` |
| Table of route and permission | `backend/testing/permissions.txt` (222 routes; rewrite with `OBVIA_UPDATE_PERMISSIONS=1 cargo test --lib access::`) |

230 method routes: 8 public, 222 with a permission (207 module pairs,
3 member, 8 self-service, 1 instance, 3 derived; 10 of them in `manager`).
Report mode reads only the token: the roles do not exist until R1, so
every member holds every permission, and the only would-be refusals logged
(`access would be refused`, level warn, with route template, method,
permission, user) are a request without login or a company permission
without an active company. From R1 report mode also logs the refusals of the
roles; R2 enforces them and removes report mode. The layer ran inside
`require_feature` on the four report modules; R2 moved it outside, so a
refusal comes before the pack check.

### R1 as built (17 Dec 2026)

| Piece | Where |
|---|---|
| `roles`, `role_permissions`, `user_roles`, `access_audit` (append-only: UPDATE, DELETE and TRUNCATE refused) and `access_setup` in the company database; a standard role and its permissions change only in the server's own transaction (`obvia.access_sync`). These triggers guard against mistakes (a hand-written query, a bug), not against a compromised application, which can set the same variable | `migrations/tenant/20261217110000_access_control.up.sql` |
| `users.is_instance_admin` and `instance_audit` (append-only) in the main database; `user_tenants.status` set to `active` for every existing row (it was never written, all rows had the default `pending`) and `active` as the new default | `migrations/main/20261217110000_instance_admin.up.sql` |
| The nine standard roles (the eight of the table plus lid (overgang)) | `backend/src/access/roles.rs` |
| At start, per company after its migrations, and when a company is created: standard roles written from the code (logged as `role_created`, `role_changed`), then each active member who never had a role gets the role of his `user_tenants.role` (`role_granted`, actor `migration`); members missing from the company's `users` table are copied from the main database. Each standard role and each member runs in a savepoint: one that fails (an e-mail address of another user in the company database, a custom role holding a standard key) does not stop the others. The outcome is stored in `access_setup` (complete, problems) and logged once per start; R2 refuses the users of an incomplete company with a clear message. A failure when a company is created is logged, not returned: the company exists, and the next start sets it up | `backend/src/access/repository.rs`, `common/database.rs`, `manager/tenants/service.rs` |
| `obvia_cli access grant-instance-admin <email>`, `revoke-instance-admin`, `list-instance-admins`, `recover --tenant <id> --email <member>` (only when no active member is bedrijfsbeheerder). The commands do not migrate: with a pending migration they refuse. The e-mail address must match exactly, or be the only one that matches without case. The OS user is recorded as the operator, the actor is `cli`; the instance audit is written before the company grant commits | `backend/crates/app/src/bin/obvia_cli.rs` |
| Report mode by role (replaced by enforcement in R2): a module permission is checked against the user's roles in the company database; a would-be refusal is logged with reason "no role with the permission"; a company that is not set up, or whose roles cannot be read, is logged once per company every ten minutes, not per request; nothing is refused | `backend/src/access/layer.rs` |
| Tests: role table against the catalogue and the decisions; the log of report mode; on a scratch database the migration, idempotence, no lockout, an e-mail clash and a taken standard key (the others still set up, the company marked incomplete, healed on the next run), the database guards and report mode by role; on copies of the main database and of a real company the same, plus the systeembeheerder flag and recovery | `roles.rs`, `tests.rs`, `db_tests.rs` |

Active member: the `user_tenants` row and the user not deleted, the row
`active`, the user not `suspended`, `disabled` or `locked`. Only active
members are migrated and counted as bedrijfsbeheerder.

Idempotence: a member is migrated once. Who has a role, or once got one
from the migration (and may since have lost it), is left alone. Not built
in R1: `user_scopes` (R5) and `invitations` (R4a). Handler tests use an
access repository that grants everything, so they are unchanged.

### R2 as built (17 Dec 2026)

| Piece | Where |
|---|---|
| Deny by default: every route with a permission runs the check before the handler; without it 403 with `{"message", "permission"}` (message translated, ADR 0003), and the handler never runs. Without login 401, without an active company 403 | `backend/src/access/layer.rs`, `check.rs` |
| Per request: the membership in the main database (active member: row and user not deleted, row `active`, user not `suspended`, `disabled` or `locked`), then one query in the company database for the roles' permissions and the `access_setup` state. On success `Access { user, tenant, granted, scopes }`, the `Permission` and the `Checker` go into the request | `check.rs` `check_in`, `repository.rs` `MembershipRepository`, `AccessRepository::check` |
| A company not set up (`access_setup` missing or incomplete): the setup runs again for that company, at most once a minute, then the check is repeated; still incomplete: 403 "the company's permissions are not set up; contact the administrator", logged once per company every ten minutes. Membership or roles that cannot be read: 503, fail closed | `check.rs` |
| Refusals for a missing permission, a non-member or a company not set up go to `access_audit` (`denied`, actor the user; detail: method, route template, permission, reason). At most one entry per company, user, method and route per minute; the next entry says how many were suppressed. No IP, body or query string. The foreign key on `actor_user_id` is dropped, so a refusal of a user missing from the company's `users` table is still written | `check.rs` `audit_refusal`, the R1 tenant migration |
| `require_owner` on onboarding replaced by company.administer on the route. Company delete: `Permission::InNamedCompany(Company, Administer)`, checked in the company named in the body, with the same membership and role check; the creator rule is removed from the repository (decision 18). The systeembeheerder has no company access without membership (decision 14); deleting a company as systeembeheerder comes with R7 | `countries/onboarding.rs`, `manager/tenants/handler.rs`, `repository.rs` |
| Derived routes: posting a comment and the activity feed need view on the module of the record (`resource_type`, e.g. `tasks` gives work.view, unknown types are refused); deleting a comment needs that view plus being its author or users.administer | `tenant/comments`, `tenant/activity_feed`, `check.rs` `module_of_resource` |
| On the four report modules (VAT returns, VAT listings, 281.50, annual accounts) `require_feature` now runs per route inside the permission layer: a refusal comes before the pack check | their `routes.rs` |
| Screens: a 403 shows the server's message in an error toast (or the translated 403 text without one), the screen stays; hiding menus and buttons is R3 | `frontend/src/lib/api/messages.ts` (unchanged), tests in `messages.test.ts`, `customers/Edit.test.tsx` |
| Tests: a member without roles gets 403 on every module route (206, 205 after the review); every standard role against every route, and a sample per role; the bedrijfsbeheerder keeps everything, lid (overgang) loses exactly onboarding POST and `/confirm`, company delete, owner profile and invoicing settings update; cross-tenant (another company active, delete by name of a company where the user is not a member or only lid, a user who left); a company not set up, retried once; audit throttling; unreadable access gives 503. On a scratch database and on copies of the four dev companies the same check against the real tables | `access/enforce_tests.rs`, `db_tests.rs` |

222 routes with a permission: 206 module pairs, 1 in the named company,
3 member, 8 self-service, 1 instance, 3 derived (after the review: 205
and 4). Escalation through roles is tested since R4a (below); 239 routes
with a permission since R4a (220 module pairs, 10 self-service).
Two queries per request, no cache (open question 1); measure before adding
one.

R2 review (17 Dec 2026):

| Change | Where |
|---|---|
| Peppol: the UBL download (`GET /api/peppol/xml`) is derived: view on sales invoices for a sent document, on purchase invoices for a received one. `POST /api/peppol/refresh` handles only sent documents (transmission and state) and needs sales_invoices.update | `tenant/peppol/routes.rs`, `handler.rs` |
| Decision 16 built: `[instance] allow_self_service_company_creation` in the config, default true. Off: `tenants/create` (permission `instance`) only for a systeembeheerder (`users.is_instance_admin`); the others get 403 with permission `instance`. The LPI server sets it to false | `common/config/instance_config.rs`, `check.rs`, `config/default.toml.example`, `README.md` |
| Self-service and instance routes read the user's state per request: a deleted, suspended, disabled or locked user gets 403 "user account not active". Activating a company checks the membership (active row, active user, company not deleted). A deleted company in the token or the request gives 403 "this company no longer exists", not 503 | `check.rs`, `repository.rs` (`company_exists`, `user_state`), `manager/tenants/handler.rs` |
| Select lists of another module's records need view on that module, per `?list=` value: `worksheets` work, `customers` contacts, `services` and `products` products, `warehouses` warehouses, `inventory` stock. Reference lists (taxes, currencies, countries, units, makes and models) need nothing more | `check.rs` `select_list_permission`, the `select_list` handlers of inventory, inventory_movements, inventory_reservations, worksheets, tasks, handover_and_acceptance |
| Refusals inside handlers (company delete by name, comments, activity feed, Peppol UBL, select lists, activation) are logged and audited like those of the layer, with the same throttle: the layer puts a `Gate` (checker, method, route template) in the request | `check.rs` `Gate` |
| The throttle maps (setup retry, company log, audit) are pruned at most once per window; a key with held-back refusals is kept up to 60 windows, so its count still reaches the audit log | `check.rs` `Throttle` |
| Screens: the same error message within 3 seconds is shown once (a screen with several refused requests gets one toast); the onboarding state of a company that refuses it (403) is not asked again on every page; the 281.50 data on the customer screen is optional and stays silent on 403 | `lib/api/notifyApiErrors.ts`, `countries/lib/use_onboarding.ts`, `customers/Edit.tsx`, `fiches_28150/BeneficiaryRows.tsx` |

The R1 migrations were edited in place in R2 (the foreign key on
`access_audit.actor_user_id`): acceptable because `rechten` is not merged
and no real database has them, only scratch databases and copies. From the
merge on, every change is a new migration. The R2 review changed no
migration, so the copies used for the browser test keep working.

205 module routes, 4 derived (`peppol/xml` added).

### R3 as built (17 Dec 2026)

| Piece | Where |
|---|---|
| `GET /api/access` (self-service): the active company, `all`, the permissions as `module:action` (with `all`, every pair of the catalogue), the role keys, `instance_admin` and `can_create_company` (decision 16). With an active company the same checks as every request (membership, setup, roles; refused 403, unreadable 503, audited); without one, no permissions, but the two instance flags. The user's state is read once, by the layer (`Access::user_state`) | `backend/src/access/handler.rs`, `routes.rs`; `AccessRepository::role_keys` |
| The one map from pages to permissions: per page segment the module, view on a list or detail page, create on `letrehozas`, update on `modositas`; ids (`:id`, uuids, numbers) are skipped and the last page in the path decides (`/munkalap/:id/raktarkeszlet-mozgas/letrehozas` is stock create, `/munkalap/:id/feladat/letrehozas` work create); the year close and the opening balance under `uzleti-ev` have their own module. The menu, the page guard and the dashboard read it; a test fails when a menu item or a page of `App.tsx` is missing from it | `frontend/src/components/modules/access/lib/permissions.ts` |
| `useAccess`, `useCan(module, action)`: cached per user and company (another user in the same tab never sees the previous user's permissions; cleared on logout and on a switch of user or company). Read again on a token refresh and on window focus (at most once a minute), and at once after a 403 whose permission the cache says the user holds (`onRefusal` in `lib/api/request.ts`); while it is read again the previous permissions stay, so an open form is not lost. A failed read is retried after 5 s, 15 s, 1 min, 5 min, and on the next focus. An answer about another company than the active one counts as failed. While loading nothing that needs a permission shows; when the permissions cannot be read, everything shows and the server decides | `access/lib/use_access.ts`, `context/auth/AuthProvider.tsx` |
| Menu: an item shows only when its page may be opened; an app without a page of its own to show disappears from the start page. "To do" on the start page reads each count only with the view permission of its list | `components/apps.tsx`, `layout/TopBar.tsx`, `dashboard/Dashboard.tsx`, `dashboard/Todo.tsx` |
| A page opened by its URL without the permission shows "no access" (nl, en, fr, hu), not an empty list with an error. Links to such pages are hidden (general ledger from an account, year close and opening balance from a fiscal year) | `access/AccessGate.tsx`, in `PrivateRoute` of `App.tsx` |
| Buttons hidden with `<Can module action>`: new, edit, delete, post/finalize/issue, send, Peppol send and refresh, credit, quote to invoice, accept/reject, file (XML, XBRL, JSONL), export (PDF of the annual account), close (VAT return, year), import (CODA, opening balance), bank matching, attachments, load chart template and create default journals (administer), Peppol registration (peppol administer), Peppol check of a contact (contacts update), the company settings (owner profile and invoicing settings need company.view to show and company.administer to save). The 281.50 fields of a contact show only with fiches_28150 update; without it the contact saves without them. A menu separator hides itself when nothing visible follows it (`DropdownMenuSeparator`). The company list shows "new company" only with `can_create_company`. On invoices, quotes, purchase invoices (the aankoper sees no "finalize"), journal entries, bank statements, VAT returns and listings, 281.50, annual accounts, year end, opening balances, contacts, products, services, stock, reservations, warehouses, taxes, accounts, journals, fiscal years, tasks, worksheets, handover, Peppol inbox, settings | the `List`, `View` and form components |
| Tests: `/api/access` per role, without company, not a member, unreadable (backend); `useCan`, the cache and its invalidation, the map, the menu filter, the page guard, the purchase invoice buttons per role (vitest) | `enforce_tests.rs`; `access/**/*.test.ts*`, `purchases/View.test.tsx` |

Component tests run with every permission (a mock in `src/test/setup.ts`),
as before R3; the access tests unmock it.

### R4a as built (18 Dec 2026)

| Piece | Where |
|---|---|
| Members: list (users.view); set roles, suspend, reactivate, remove (users.administer). Suspend sets `user_tenants.status = 'suspended'`, remove sets `deleted_at` and deletes the roles; the next request of that member is refused (membership checked per request). A member keeps at least one role | `backend/src/access/admin.rs`, `admin_handler.rs`, `routes.rs`; `/api/members/*` |
| Invitations: create, list, resend, revoke (users.administer, list users.view); accept as the logged-in user (self-service); preview and register through the link (public, `PUBLIC_ROUTES`). The token: 256 random bits, in the e-mail link `/meghivas#<token>` only (the fragment, never sent to a server; the old path form is not accepted), stored as its SHA-256 hash, 7 days, used once. Resend gives a new token (the old link stops working) and 7 more days; a new invitation for the same address replaces the open one. Preview, register and accept answer the same 410 for an unknown, used, revoked or expired token, and for a deleted company | `admin.rs` (`invite`, `resend`, `revoke`, `accept`, `preview`), main migration `20261218100000_invitations` |
| Accept: the account's address must be the invitation's (else 403), the inviter must still be an active member holding the roles (else 410; the preview answers the same 410); the membership row is created or, after a removal, restored; roles and membership audited. Register through the link: only when no account exists for the address, or one that is still `unchecked_email` (taken over: new password and names, address confirmed, active, its open verification links closed, audited as `account: taken_over` and in the account's own log as a password change; the e-mail confirmation link uses itself and changes only the status of a still unconfirmed account, in one statement, so it cannot undo a takeover). Two registrations at the same moment: the second gets 409 like an existing account; any other account gets 409 "log in to accept". The account is active at once (decision 23): the company admin who invited the address vouches for it. Registering is the same `accept` with a new account: every check runs first and the account, membership and invitation are written in one main transaction, so a refused invitation leaves no account | `admin.rs` `accept`, `Joiner`, `joining_account`, `still_offered` |
| No enumeration: creating an invitation answers the same whether or not an account exists; only an address that is already a member of this company is refused (409; the member list shows it anyway). Rate limit: 20 invitations (new or resent) per user and 50 per company per hour, counted in `access_audit` (429). Mails, counted in `invitation_sends` (main migration `20261218110000_invitation_sends`) over the last 24 hours, under a lock of their own in the main transaction (no two sends pass the last place): 4 per invitation (the first and 3 resends) and 50 per sender over all companies, else 429; 5 per recipient address from one company, and 20 per address over all companies as a safety cap. Beyond those the invitation is made and answered exactly the same but no mail goes out (no enumeration), and the link is not changed: an open invitation for the address keeps its token (new roles and days), a resend keeps the old link working. The e-mail is sent in a background task in every case, so the answer and its timing do not show a held-back mail; a failed send is only logged (the invitation stays and can be resent) | `admin.rs` `invite`, `rate_limit`, `record_send` |
| E-mail: the existing mail setup (`MailTransporter`); with `mail_enabled = false` (dev) it is logged as a dry run and not sent. Texts in the catalogue (nl, en, fr, hu). Sent off the request path (see the limits row). Control characters in the company and inviter names become spaces, and the subject is rendered without HTML escaping, so a name cannot add a mail header | `admin_handler.rs` `send_invitation` |
| Custom roles: create (from scratch or as a copy of any role, plus extra permissions), change (name, description, permissions), delete; list with permissions and holders (users.view). Only catalogue pairs; the keys of the standard roles are reserved; standard roles cannot be changed or deleted (409, "copy it"); a role still held, or named in an open invitation, cannot be deleted (409). Taking a permission out of a role is refused (403) while a member holds it whom the actor may not change (see escalation), or when the actor holds it himself ("another administrator must change it"); adding is allowed | `admin.rs`; `/api/roles/*` |
| Escalation: nobody changes his own roles or membership, also not the bedrijfsbeheerder (403). A user grants, revokes, copies, changes, deletes or invites with only roles whose permissions he holds; he changes (roles, suspend, reactivate, remove) only members whose permissions he holds. Only who holds every permission gives a role with all of them: only the bedrijfsbeheerder grants bedrijfsbeheerder | `admin.rs` `holds`, `may_change_member` |
| Last-admin guard: removing, suspending or taking the role from the last active bedrijfsbeheerder is refused (409). Every change of members, roles and invitations takes the company's access lock (the advisory lock of the role setup and the recovery command) and reads the admins and the actor's permissions under it, so two concurrent changes cannot leave the company without one. The lock is a session lock on the same connection as the company transaction (one company connection per change), taken before any row of the main database (one lock order), and released only after both the company and the main transaction committed (a waiter otherwise reads the main database before the other's commit). It is taken with `pg_try_advisory_lock` in a loop, never waiting in the server, for at most 10 seconds (then 503 "try again"); the connection is closed when the change ends or is cancelled, never returned to the pool, so a cancelled request cannot leave a pooled connection holding the lock | `admin.rs` `lock`, `Locked`, `commit_both`, `active_admins` |
| Audit: every change in `access_audit` with the actor, the subject, the role and old and new values (`member_blocked` and `member_unblocked` with `old`/`new`, `role_changed` with `added`, `removed` and the old and new name). New events `member_unblocked`, `invitation_resent`, `invitation_revoked` (tenant migration `20261218100000_access_audit_events`). Never a token, an e-mail address or an IP address. Audit log routes: `GET /api/audit_log/list` (audit_log.view, paged, by event or user) and `/export` (audit_log.export, CSV). The export needs `from` and `to` (the user's days, in the timezone of his login; at most a year apart, else 422), writes at most 100 000 rows, streamed in pages of 1 000, and says in the headers `x-obvia-rows` and `x-obvia-truncated: true` when the period held more. Changes and their audit: the company transaction (with the audit entry) commits first, then the main one (membership, invitation, account); if the main commit fails the change did not happen and the audit entry names a change that is not there (logged as an error). The other way round, a live change without its audit entry, cannot happen. Refusals (`denied`): one entry per user, route and minute (the existing throttle) and at most 20 per user and company per minute over all routes; beyond that only the server log, and the refusal stays counted on its route (`suppressed_before` of its next entry) | `admin.rs` `audit`, `audit_log`, `audit_csv`, `AuditExport`, `commit_both`; `check.rs` `Budget` |
| The role setup at start gives no role to a member who ever got or lost one (also by an invitation or an administrator), so a member whose roles were changed does not get lid (overgang) back | `repository.rs` `migrate_members` |
| Tests: on a scratch main and company database: invitation of a new and an existing address, token stored as hash, replay, expiry, wrong address, revoked, resent, replaced; an inviter suspended before acceptance (preview and accept 410, no account left); a role shared with a member the actor may not change; taking over an `unchecked_email` account; the resend and recipient limits; cross-tenant (accepting A's token with B's database, B resending or revoking A's invitation, a member of A reading B); escalation (custom role with users.administer but no VAT close: no role with close, no copy of bedrijfsbeheerder, no grant of bedrijfsbeheerder, no own roles, no change to the bedrijfsbeheerder); standard and reserved keys; delete of a held role; suspension and removal refused at once; the last-admin guard with two admins racing six rounds (fails without the lock) and with a just-suspended admin; audit entries without token or address; the rate limit. On copies of the four dev companies: invite, register, accept, suspend, remove. Unit: rules, keys, tokens, CSV, the e-mail (no header injection), the export period, the refusal budget, `Referrer-Policy: no-referrer` on every API response (also in `index.html`), status codes; the route matrix and `permissions.txt` include the 18 routes | `access/admin_db_tests.rs`, `db_tests.rs`, `admin.rs`, `admin_handler.rs`, `enforce_tests.rs` |

The decisions taken in R4a are approved as decisions 22-25 (18 Dec 2026).
The R4a security review (18 Dec 2026) is in the rows above: the fragment
link and no-referrer, registration through `accept`, the inviter checked in
the preview, the takeover of an `unchecked_email` account, the mail limits,
the shared-role guard, the commit order with the lock held, the export
period and cap, the refusal budget. The password reset and e-mail
verification links still carry their token in the path (`open-points.md`).

For R5 (scopes): the escalation check must also compare scopes (a user
grants or changes only scopes he holds himself, and changes only members
whose scopes are within his), and `remove_member` must delete the member's
`user_scopes` with his roles.

### R4b as built (18 Dec 2026)

| Piece | Where |
|---|---|
| Menu: dropdown "Gebruikers en rollen" in the Settings app with Leden (`/tagok`), Uitnodigingen (`/meghivok`), Rollen (`/szerepkorok`) by users.view and Toegangslogboek (`/hozzaferesi-naplo`) by audit_log.view, through the one page map; buttons that change something are inside `<Can>` (users.administer, audit_log.export) | `apps.tsx`, `access/lib/permissions.ts`, `App.tsx` |
| Members: name, address, roles, status, since; change roles (checkboxes), suspend and remove after a confirmation, reactivate. The guards are explained before the server is asked: the own row ("you cannot change your own roles"), a member with permissions the user lacks (escalation), the last active bedrijfsbeheerder (no suspend or remove). A role the user may not give cannot be ticked; lid (overgang) is offered only to who holds it. Any refusal of the server is shown above the list in the user's language | `access/admin/Members.tsx`, `RoleChoice.tsx`, `access/lib/admin.ts` |
| Invitations: invite an address with roles; the open invitations with roles, open or expired, expiry, times sent; resend and revoke | `access/admin/Invitations.tsx` |
| Invitation page `/meghivas#<token>` (public): reads the token from the fragment and moves it at once into the history state (the address bar shows `/meghivas`), shows company, address and expiry (preview); logged in with the invited address: accept; logged in with another address: log out first; not logged in: register (first and last name, password) or log in, and the login comes back to the page (path and token pass in the history state; only a path of the app, no `//` or backslash). An invalid, used, revoked or expired link shows one message | `access/admin/InvitationLanding.tsx`, `auth/lib/next_page.ts`, `auth/Login.tsx` |
| Roles: standard and custom roles with holders; the permissions as a grid of areas and actions in words (nl, en, fr, hu; no keys); standard roles read only ("copy to adapt"); new from scratch or as a copy (the copy keeps only the permissions the user holds); edit and delete custom roles after a confirmation; a permission the user does not hold cannot be ticked. The grid is read from the bedrijfsbeheerder's permissions, so it follows the server's catalogue | `access/admin/Roles.tsx` |
| Lists show "loading" and "could not load" instead of an empty list. Audit log: entries in words (event, by, concerns, role, the refused or changed permissions, how an account joined), filter by event and (with users.view) by member, pages of 50; CSV export of a period (both dates required, at most a year); a cut-off file is said with the number of entries; the export goes through the common request helper (token refresh, timeout) | `access/admin/AuditLog.tsx` |
| Notice for lid (overgang): who administers users sees, on the dashboard and the members page, how many members still hold it, with a link to the members | `access/admin/TransitionNotice.tsx`, `dashboard/Dashboard.tsx` |
| Tests (vitest): each screen, the guard texts and the server's refusals, the states of the invitation page, the labels in four languages, the grid, the menu mapping of users.view and audit_log.view | `access/admin/*.test.tsx`, `access/lib/admin.test.ts`, `access/lib/permissions.test.ts` |

Not in R4b: scopes per user (R5) and conflict warnings of segregation of
duties (R6). The screens were tested with vitest, not yet in a browser
against a server.

### R4c as built (18 Dec 2026)

The upstream OTP (`/api/users/otp/*`) was not sound: the secret in plain
text, only the current 30 seconds, a code usable again, no recovery codes.
It is replaced.

| Piece | Where |
|---|---|
| TOTP (RFC 6238: SHA-1, 6 digits, 30 s), the step before and after accepted; a code only in a step later than the last one accepted (`users.mfa_last_step`, one conditional update), so never twice; compared in constant time | `manager/two_factor/mod.rs`, `repository.rs` |
| The secret encrypted (AES-256-GCM, the user id as associated data) in `users.mfa_secret_enc`; a pending one in `mfa_pending_secret_enc` until a code confirms it. Key: `auth.two_factor_key` (32 bytes, base64), or derived from `auth.jwt_secret` (HKDF) with a warning in the log; a new `jwt_secret` without `two_factor_key` makes the secrets unreadable (then `reset-2fa`). An upstream plain secret is encrypted and removed at its first use | `manager/two_factor/mod.rs`, `config/auth_config.rs` |
| Five wrong codes in a row (login, confirm, disable, new codes) lock the second factor 15 minutes. Each attempt is counted before it is checked, in one statement (`mfa_failures + 1 ... RETURNING`), so parallel attempts each get their own number and at most five are checked; the lock is written to `account_event_log` (`account_locked`) once, with a warning in the log. The limit per address of the login (10 failures an hour) also applies to `setup`, `confirm`, `recovery_codes` and `disable` | `two_factor/service.rs`, `repository.rs`, `two_factor/handler.rs` |
| Ten recovery codes (60 bits, `XXXX-XXXX-XXXX`), shown once, stored as HMAC-SHA256 (key from the same configuration, per user), each used once (conditional update); a login with one writes `mfa_recovery_code_used` to `account_event_log` | `mfa_recovery_codes`, `two_factor/service.rs`, `auth/service.rs` |
| Token: claim `mfa`, set only by a login that passed the second factor, with `mfa_epoch`, the setup counter at that login (`users.mfa_epoch`, raised when the second factor is turned on or off, at `reset-2fa` and at a password reset); the check lets the claim pass only with the current counter. The refresh keeps both claims of its refresh token; a token without them (before R4c) reads as not passed | `auth/dto/claims.rs`, `auth/service.rs`, migration `20261219110000_two_factor_epoch` |
| Who needs it: the systeembeheerder, and whoever holds every permission (bedrijfsbeheerder) in a company, recorded in `users.mfa_required_at`: at the migration (systeembeheerders and company creators), at a grant (members page, invitation, `grant-instance-admin`, `recover`), and at the first company request as bedrijfsbeheerder | migration `20261219100000_two_factor`, `access/admin.rs`, `access/repository.rs` |
| The check, in every request after the other checks: required and the second factor off: 403 `two_factor_setup_required` ("Two-factor setup required"); on but the token without `mfa`: 403 `two_factor_login_required`. Open without it: `GET /api/access`, `GET /api/users/get_claims` and the routes of the second factor (`Permission::TwoFactorSetup`, "self before two-factor" in `permissions.txt`) | `access/check.rs` |
| Grace: `auth.two_factor_grace_hours` (default 0) from `mfa_required_at`, only while the second factor is not set up; a systeembeheerder without a record gets none | `access/check.rs` |
| Routes `/api/users/two_factor/`: `status`, `setup` (the password; new pending secret: key and `otpauth://` address), `confirm` (code and the password: on, recovery codes; only the pending secret the code was checked against is turned on, a setup started meanwhile is not), `recovery_codes` (code: new ones, old ones void), `disable` (code; refused while a role requires it: the companies of the user are read again; a user who is no bedrijfsbeheerder any more is cleared, also when the status is asked) | `two_factor/handler.rs` |
| Break glass: `obvia_cli access reset-2fa --email <address>`: second factor off, secret and codes removed, sessions (refresh tokens) ended, the setup counter raised, `two_factor_reset` with the operator in `instance_audit`; the access tokens stop at once and a role that requires it asks for the setup at the next login. Runbook: reset only after verifying the person's identity (in person or by a call-back to a known number), and pair it with a password reset, so whoever holds only the old password cannot set up a second factor of his own | `bin/obvia_cli.rs`, `access/repository.rs` |
| A password reset (forgotten-password link) ends every session: the refresh tokens revoked and the setup counter raised | `auth/service.rs`, `auth/repository.rs` (`end_sessions`) |
| `is_mfa_enabled` without a secret (upstream data) counts as not set up: no code at login, the setup is open | `two_factor/repository.rs` (`TwoFactorRow::is_on`), `auth/service.rs` |
| Screens: a user who needs it sees only the setup (the password first, then the QR code and the key in groups of four, a code, then the recovery codes with download and "I saved them"), then logs in again with a code; with the second factor on but this login without it: "log in again". Login: the code, or "use a recovery code". Settings: on or off, codes left, new codes, turn off (not offered while required). Texts in nl, en, fr, hu | `two_factor/*.tsx`, `auth/Login.tsx`, `App.tsx` |
| Tests: enforcement per role and route, the setup routes open, an old token, a reset, the refresh path, the grace, replay, the lock, recovery codes once, the RFC 6238 vectors, encryption per user and key, the login with a code and a recovery code, 50 wrong codes at once (at most five checked, one lock), confirm against another pending secret, the setup counter, the password and the limit per address on the routes; on scratch databases the SQL (also the 50 at once), the grant records and the command-line reset with its audit; the screens with vitest | `access/enforce_tests.rs`, `two_factor/tests.rs`, `auth/handler.rs`, `access/admin_db_tests.rs` (`two_factor_on_databases`), `two_factor/*.test.ts*` |

Notes: a code of the step used to confirm the setup (or a previous login)
is refused, so the login right after the setup waits for the next code of
the app. A member who loses the bedrijfsbeheerder role keeps the record
until the setup screen or a disable reads his companies again (on the safe
side).

Order: R0, R1, R2, R3, R4a, R4b, R4c; then R5, R6, R7 in any order. R0 can be
merged alone: it changes no behaviour and makes the next steps reviewable
route by route.

`land-nl`: R2 merges first, so the branch switches when it is rebased on
it. Both permissions exist in the catalogue and the externe accountant holds
both. The switch, in `land-nl`:

| Where | Today (string check) | After R2 |
|---|---|---|
| `countries/routes.rs`, `PUT /api/countries/small_business` (KOR) | `matches!(role, Some("owner" \| "accountant"))` in `countries/handler.rs` `put_small_business` | `.route_layer(permission(&module, Module::VatReturns, Action::Administer))` on the PUT; the GET gets `requires(&module, Permission::Member)` (it is read by the pack view); the role check and its 403 text are removed from the handler |
| `tenant/audit_file/routes.rs`, `GET /api/audit_file/xaf` (XAF) | `require_owner_or_accountant` in `tenant/audit_file/service.rs` | `.route_layer(permission(&module, Module::AccountingReports, Action::Export))` on the route, and `require_feature` moved from the router to the route, before the permission layer (as in `vat_returns/routes.rs`); the function and its call are removed |
| tests | the handler tests per role (`owner`, `accountant`) | the role tests use the standard roles; the route test and `testing/permissions.txt` pick up the two routes (rewrite with `OBVIA_UPDATE_PERMISSIONS=1`) |

The migration maps `'accountant'` to the externe accountant either way.

## Integrations and API keys

Built 25 Dec 2026 ([integrations.md](integrations.md)). An
**integration** is a principal of one company, like a user without a
login: a row in the company's `users` (`kind = 'integration'`) and in
`integrations`, holding roles from the same roles as the members, deny by
default. It has no row in the main database (no membership, no password,
no second factor); its API keys are its only way in.

| Rule | Where |
|---|---|
| An integration never holds the bedrijfsbeheerder role (every permission, and the second factor a key cannot pass) | `integrations::role_allowed_for_integrations`, refused when granting; a key of an integration whose roles hold every permission is refused anyway (`check_key`) |
| A key holds scopes (`module:action`) within its integration's roles; what the handler sees (`Access.granted`) is narrowed to them | `KeyGrant::narrow` |
| Whatever its scopes, a key never reaches users and roles (module users), integrations, company administration (company.administer) or the data export, nor any two-factor, self-service, instance or named-company route | `integrations::forbidden_for_keys`, `check_key`, `Gate::check_in`; tested against every route in `crates/app/src/tests/integrations.rs` |
| Escalation: an administrator grants an integration only roles, and a key only scopes, whose permissions he holds himself | `crates/integrations/src/repository.rs` |
| Every request of a key goes through the same permission layer, module gate and refusal audit as a user's; the audit log shows the integration (`actor_kind = 'integration'`, its name) | `access::check`, `record_denied` |
| A revoked key stays revoked; a key never changes what it grants | trigger `api_keys_guard` |
| A key works only on the frozen operations of `/api/v1`; under `/api` it is refused with 403 `api_key_only_v1` before it is looked up | `integrations::keys::only_on_v1`, `internal_layers` |
| A write of a key can be made to wait for a person (`202 approval_required`, [approvals.md](approvals.md)); it then runs with the integration's rights of that moment, never with the approver's; the approver is a person, never the integration (four eyes, decision 37 proposed) | `obvia-approvals` (`gate`, `execute`), trigger `approval_requests_guard` |
| Through the MCP server (`/mcp`, [mcp.md](mcp.md)) a key does exactly what it does on `/api/v1`: every tool call goes through the route of its operation; MCP and its write tools are off per integration until the bedrijfsbeheerder turns them on (decision 34, approved by the owner, 26 Dec 2026) | `obvia-mcp` (`transport::dispatch`), `crates/app/src/tests/mcp.rs` |

## Open questions

1. Cache of permissions per request: two queries per request are expected
   to be cheap; measure in R2 before adding a cache (and its invalidation).
2. Retention of the audit log: kept as long as the company. To verify
   against the bookkeeping retention (7 years in Belgium,
   `accounting-legal.md`) and the GDPR (the log holds user ids, no other
   personal data).
3. Does the auditor see personal data of contacts (names, addresses)? The
   table says yes (V E on contacts); an audit usually needs it.
4. A suspended company (R7): read-only for its members, or closed? To
   decide with R7.

## Decisions for the owner

All 20 approved by the owner as recommended, 17 Dec 2026 (ADR 0016); decision 21 added and approved the same day; decisions 22-25 (taken in R4a) approved 18 Dec 2026; decision 26 (orders, deliveries and the roles around them) set by the owner 19 Dec 2026.

| Nr | Question | Recommendation (approved 17 Dec 2026) |
|---|---|---|
| 1 | Existing `'member'` rows: which role? | A transitional role "lid (overgang)": today's rights minus user and company administration (onboarding, owner profile and invoicing settings become company.administer), nobody locked out of the bookkeeping; the bedrijfsbeheerder is reminded to assign real roles (R4b) |
| 2 | Does the bedrijfsbeheerder hold every permission, also of modules added later? | Yes (`all_permissions`), only for that role |
| 3 | Standard roles fixed and kept up to date by Obvia, adapted by copying to a custom role? | Yes: updates reach every company, and a company's changes are never overwritten |
| 4 | Several roles per user, permissions added up? | Yes |
| 5 | Roles, scopes and audit in the company database; membership stays in the main database? | Yes (reasons under "Model") |
| 6 | Split export (read copies) and file (official declaration files)? | Yes: the auditor exports but produces no Intervat XML, Belcotax or XBRL |
| 7 | Externe accountant: beyond read, export and VAT returns, also the 281.50 fiches, the annual account and the KOR switch? | Yes for those three (they are declarations, like VAT); no journal entries and no year close by default; a custom role can add them |
| 8 | Verkoper makes sales invoices final and sends them? | Yes (small companies work that way); a custom role without post if a company wants the bookkeeper to finalize |
| 9 | Who closes a VAT period? | Bedrijfsbeheerder, financieel directeur, externe accountant; the boekhouder prepares only. Revised by decision 26 (19 Dec 2026): the boekhouder closes too |
| 10 | A journal scope does not cover reports; reports need their own permission? | Yes |
| 11 | Records outside a scope answer 404, missing permissions 403? | Yes |
| 12 | Segregation of duties as a company setting, off by default, enforced by server and database when on; purchase invoice approval built in R6 (open point of 3 Dec 2026)? | Yes |
| 13 | Audit log without IP addresses, bodies or query strings; refusals throttled? | Yes |
| 14 | Systeembeheerder separate from company roles, no access to company data without membership, recovery only from the command line and logged in the company? | Yes |
| 15 | First systeembeheerder set by a server command, not "the first registered user"? | Yes |
| 16 | May any registered user create a company? | Keep upstream's behaviour as default, with an instance setting to turn it off; the LPI server turns it off |
| 17 | Two-factor authentication required for bedrijfsbeheerder and systeembeheerder? | Yes, from R4 (TOTP exists, `manager/auth`) |
| 18 | Deleting a company: bedrijfsbeheerder, or only its creator as today? | company.administer and the systeembeheerder; drop the creator rule, which locks the company once the creator leaves |
| 19 | Order R0-R7 as above, R0-R3 before any company gets a second user? | Yes |
| 20 | Tasks, worksheets and handover (upstream "work" modules): verkoper edits, magazijnmedewerker reads? | Yes; adapt when the owner uses these modules |
| 21 | The reads the forms need outside a role's modules (17 Dec 2026, after the R2 review) | Approved by the owner, 17 Dec 2026: company.view for verkoper, aankoper, magazijnmedewerker; work.view for boekhouder; peppol.view for verkoper (see the notes under the role table) |
| 22 | May a member change his own roles? | No, nobody, not even the bedrijfsbeheerder (approved 18 Dec 2026) |
| 23 | Is an account registered through an invitation active at once? | Yes: the company admin who invited the address vouches for it, and the link confirms the address (approved 18 Dec 2026) |
| 24 | What does revoking roles from, suspending or removing a member need? | All of that member's permissions (else a user with users.administer could strip a bedrijfsbeheerder who is not the last) (approved 18 Dec 2026) |
| 25 | May a member be left without a role? | No: a member always keeps at least one role (approved 18 Dec 2026) |
| 27 | Rights for supplier payments (module payments) | Approved by the owner, 24 Dec 2026. Financieel directeur: payments V C U D A P E and contacts approve (marks a vendor IBAN trusted). Boekhouder: payments and contacts all but approve: prepares payments and batches, validates an approved batch, but approves neither a batch nor a vendor IBAN. Auditor and externe accountant: payments V. Bedrijfsbeheerder: all. Verkoper, aankoper, magazijnmedewerker: none. The company setting "approval of batch payments" (company.administer) is on by default |
| 26 | Rights for orders and deliveries, and the roles around them | Approved by the owner, 19 Dec 2026. Verkoper: customers, quotes, orders (all but administer) and the invoices of his orders; no view of purchase prices or the accounting (accounts and journals removed). Magazijnmedewerker: only the delivery work (deliveries V U P, products V, warehouses V, stock V C U D, reservations V C U D, company V; contacts and work removed); no orders. Boekhouder: everything except the module users and company administration (deleting the company and its settings stay with the bedrijfsbeheerder; confirmed by the owner, 23 Dec 2026), also closing VAT returns and the year (revises decision 9). Prices of stock movements (the cost) only with purchase_invoices.view until a cost price permission exists. Bedrijfsbeheerder unchanged. Financieel directeur V on orders and deliveries; auditor and externe accountant V E; aankoper V. Two-factor stays required for bedrijfsbeheerder and systeembeheerder (decision 17); with these rights it is advisable for the boekhouder too (not changed, for the owner) |
| 28 | Rights for the payment follow-up (module followup: dunning of overdue customer invoices) | Approved by the owner, 24 Dec 2026. Verkoper: V U on all customers, as for invoices (no restriction to his own customers): he sees the follow-up and sends reminders (e-mail, letter, do it later, exclude, block a disputed invoice), by e-mail to any address he enters, as with invoices. Boekhouder: all (configures levels and the automatic mode). Financieel directeur: V U E Ad. Auditor and externe accountant: V E. Bedrijfsbeheerder: all. Aankoper, magazijnmedewerker: none. The interest invoice also needs sales_invoices.create. The aged balances and the partner ledger are accounting reports (accounting_reports V, E for CSV and PDF), no new module |
| 29 | Rights for stock valuation and fixed assets (modules stock_valuation and assets) | Approved by the owner, 24 Dec 2026. Verkoper: none. Magazijnmedewerker: none, and no prices (as decision 26). Aankoper: stock_valuation V C U D: landed costs as drafts, product costs of standard products, start the valuation run; validating a landed cost (an entry) is post, not his. Boekhouder: all (catalogue rule of decision 26). Financieel directeur: stock_valuation all; assets V C D P E Ad. Auditor and externe accountant: V E on both. Bedrijfsbeheerder: all. Viewing the valuation shows purchase prices, so stock_valuation.view is only given with purchase_invoices.view (checked by the roles test) |
| 30 | Who manages apps (activates or deactivates modules per company, ADR 0017)? | Approved by the owner, 24 Dec 2026: only the bedrijfsbeheerder manages apps (activates or deactivates modules per company). The routes need company.administer, which no other standard role holds (checked by the roles test); every member reads the list. The effective permission is the role's permission and the module being active (`docs/modules.md`) |
| 31 | Rights for purchase orders and receipts (modules purchase_orders and receipts, [purchase-orders.md](purchase-orders.md)) | Approved by the owner, 25 Dec 2026. Aankoper: purchase_orders V C U D P E Ad (requests for quotation, confirm, send, cancel, lock, vendor prices, settings) but not A: approving an order above the approval amount is for the financieel directeur or the bedrijfsbeheerder; receipts all. Magazijnmedewerker: receipts V C U P (set quantities, validate, make a return; no delete), no purchase_orders: he sees no prices (receipts carry none, checked by a test on every receipt route). Boekhouder: purchase_orders V E and receipts V E, plus the bill matching through his purchase_invoices rights (`to_bill`, `link_bill`, `match`, `bill_match`); this deviates from the catalogue rule of decision 26 (the boekhouder holds all), because confirming orders and receiving goods is not bookkeeping. Financieel directeur: all on both. Auditor and externe accountant: V E on both. Bedrijfsbeheerder: all. Verkoper: none. purchase_orders.view is only given with purchase_invoices.view (checked by the roles test). The purchase settings need administer; changing the approval of orders in them (approval on or off, the amount) also needs purchase_orders.approve, so only the financieel directeur and the bedrijfsbeheerder change it (approved by the owner, 25 Dec 2026; checked in the handler and by the test `only_who_may_approve_changes_the_approval_of_orders`) |
| 32 | Integrations, API keys and the full data export: who manages them, what may a key hold at most, who may export everything? | **Approved by the owner, 25 Dec 2026**, as proposed, with (d) and (e). (a) Only the bedrijfsbeheerder manages integrations, API keys and webhooks (module integrations, view and administer), like decision 30: no other standard role holds it (checked by the roles test); a custom role only if the bedrijfsbeheerder grants it. (b) An integration holds roles of the company, never the bedrijfsbeheerder; a key holds scopes within its integration's roles and at most every pair except users (all), integrations (all), company.administer and data_export (all); whatever its scopes it never reaches two-factor, self-service, instance or named-company routes. (c) The full data export (module data_export, view and export): the bedrijfsbeheerder and the externe accountant (read-only, as his role); not the boekhouder (this deviates from the catalogue rule of decision 26, as decision 31 did), the auditor or any other role, and never a key. Lid (overgang) gets neither module (nobody gains rights). (d) Owner, 25 Dec 2026: the export of anyone but the bedrijfsbeheerder (the externe accountant) leaves out `users` (names, e-mail addresses, phone numbers) and `access_audit` (the access log); the bedrijfsbeheerder's export has them; every export strips the user name, password, query string and fragment of webhook URLs (`data-export.md`, "Scope"). (e) Review of 25 Dec 2026: an API key works only on the operations of `/api/v1`; under `/api` (the screens' routes) it is refused with 403 `api_key_only_v1`. Defaults approved: 600 requests per minute per key, idempotency 24 hours, webhook timeout 10 s, 8 attempts, export link 24 hours |
| 33 | The data import (module data_import, [migration.md](migration.md)): who may bring data into a company from a file or Odoo? | **Approved by the owner, 25 Dec 2026**, as proposed. (a) Bedrijfsbeheerder (every permission) and boekhouder (decision 26: every module, also later ones): all, including the Odoo connections (administer). (b) Financieel directeur and auditor: view (the history and the reports, as they read the rest). (c) Externe accountant, verkoper, aankoper, magazijnmedewerker: none; lid (overgang): none (nobody gains rights, as decision 32). (d) Never an API key (`forbidden_for_keys`). (e) On top of data_import, each target needs the permissions of what it writes (contacts, products, accounts and opening_balances create and update; stock create and stock_valuation post; purchase_invoices create), checked when the job is made and when it runs, so the import is never a way around a role. (f) An execute needs `post` besides `create`, so a custom role can prepare and test without importing |
| 34 | The MCP server (app mcp, [mcp.md](mcp.md), ADR 0020): who lets an AI assistant in, and with what? | **Approved by the owner, 26 Dec 2026**, as proposed, with the addition in (d). (a) Only the bedrijfsbeheerder turns MCP on or off for an integration, and separately its write tools (`PUT /api/mcp/settings/update` needs integrations.administer, which only he holds, decision 32); who holds integrations.view sees the settings. (b) MCP adds no right: an assistant uses an integration's API key and gets exactly what that key gets on `/api/v1` (its scopes within its integration's roles), through the same routes; a person's login token is not accepted. (c) Keys never reach the forbidden areas (decision 32 (b), `forbidden_for_keys`), so neither does MCP; there is no tool for them. (d) MCP is off for every integration, and the write tools are off, until he turns them on; write tools only with MCP on. The write toggle gates MCP only: the same key can still write through `/api/v1` if its scopes allow it, so an integration made for an AI assistant that should not write gets a key with read scopes only. (e) The app `mcp` is active for every company by default (as every app, owner 24 Dec 2026) and needs the app Integraties; without an integration with MCP on, it does nothing. (f) Every write tool call is in the audit log (`mcp_tool_call`), every refusal as the integration's with channel mcp. Defaults approved: 25 records per page, at most 100, 256 KiB per result |
| 37 | Approvals of requests of integrations (app approvals, [approvals.md](approvals.md)): who approves, who sets the policy? | **Proposed**, 26 Dec 2026, not yet approved. (a) Approving or rejecting needs approvals.approve **and** the permission of the operation itself (finalizing an invoice: sales_invoices.post; confirming a purchase order: purchase_orders.post), so nobody approves what he could not do himself. Standard roles: bedrijfsbeheerder (every permission) and boekhouder (decision 26: every module, also later ones) approve; financieel directeur V A (proposed: he approves purchase orders, which he may confirm, but not invoice finalizing, for which he lacks sales_invoices.post); auditor V; the others none; lid (overgang) none (nobody gains rights). (b) The policy (which operations wait, thresholds, mode per integration, expiry) is set by the bedrijfsbeheerder only (integrations.administer, decision 32); whoever holds integrations.view reads it. (c) Four eyes: the approver is always a person (`users.kind = 'person'`), never an integration and never the principal that asked; a key never holds approvals (`forbidden_for_keys`); the request runs with the integration's rights at the moment of approval, not the approver's. (d) Defaults proposed: invoice finalizing (also credit notes) and purchase order confirmation wait; no threshold; every integration on the company policy; expiry 7 days (1 to 30); the app on for every company. (e) The app off: no request waits, the stored ones stay and cannot be decided |
