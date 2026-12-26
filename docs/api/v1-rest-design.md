# REST API v1 Design

## Goals

- Keep the backend in Rust and Axum.
- Introduce RESTful, versioned routes under `/api/v1`.
- Make destructive and import operations explicit resources.
- Hide external provider names such as J-Quants from first-class API resources
  unless provider-specific behavior is intentionally exposed.

## Non-Goals

- Replacing Axum.
- Changing the database schema as part of the first API redesign step.
- Rewriting the frontend in the same PR as backend route additions.
- Changing the session cookie storage model.

## Naming Rules

- Use nouns for resources.
- Use query parameters for search.
- Use `DELETE /collection` for collection deletion, not `/all`.
- Use `PUT /collection` when the operation replaces the user's full collection.
- Model CSV preview as an import validation resource.
- Model CSV save as an import resource.


## Backend Module Structure

`/api/v1` handlers are organized by resource, not as one large flat module.
The parent `backend/src/handlers/v1.rs` owns route composition only.
Resource-specific HTTP adapters live under `backend/src/handlers/v1/`:

- `auth.rs`
- `stocks.rs`
- `dividends.rs`
- `domestic_stocks.rs`
- `mutual_funds.rs`
- `asset_balances.rs`
- `csv_import.rs`
- `dividend_per_share.rs`

Function names inside resource modules should not repeat the version prefix.
Use `handlers::v1::auth::get_session`, not `handlers::v1::v1_get_session`.
OpenAPI `operation_id` values may keep a `v1_` prefix because they are global
API identifiers and must not collide with legacy operation IDs.

## Destructive Operation Guard

`DELETE /api/v1/account` is intentionally stricter than the retired
`DELETE /auth/delete-account` route was. A client must first call
`POST /api/v1/account-deletion-confirmations`, which sets a short-lived
HttpOnly confirmation cookie scoped to `/api/v1/account`. The delete endpoint
requires both a valid session cookie and that confirmation cookie.

## Pagination

The list endpoints for dividends, domestic stock transactions, mutual fund transactions, and asset balances accept `page` and `per_page` query parameters.

- `page`: defaults to `1`, minimum effective value is `1`.
- `per_page`: defaults to `200`, clamped to `1..1000`.
- Responses use the pagination envelope `data`, `total`, `page`, and `per_page`; searchable list endpoints may also include optional `summary` and `facets`.

## Routes

The [OpenAPI contract](../openapi.json) lists the v1 routes and is served at `GET /api-docs/openapi.json`.
See the [routing diagram](../design/20-backend-structure.md#ルートの振り分け) for rate limits and probes.

- The shared stock master has no API write path, so `POST /stocks` was removed (#1010).
- `GET /jquants/fins/summary` was removed because it had no callers (#829).
