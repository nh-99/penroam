# Penroam Sync Protocol v1: implemented contract

**Status:** Implemented as public Rust types and fixtures. The wire *shapes* in this document (envelope header, canonical bytes, batch framing, error codes) are what `penroam-sync-protocol` encodes and what the committed fixtures pin. The HTTP mapping (§12) is frozen for protocol 1.0. Encryption, signatures and the key log (§13–§15) are implemented by the client crate `penroam-sync`; **they have not been independently reviewed** (see [`../security/threat-model.md`](../security/threat-model.md)). The design rationale is in `agent-docs/01-SYNC-PROTOCOL-V1.md`.

| Crate | Purpose | Dependencies |
|---|---|---|
| `crates/penroam-sync-protocol` | Versions, ids, limits, envelope header and validation, canonical bytes, batch framing, DTOs, error codes, retry policy, contract manifest | `serde`, `serde_json`, `thiserror`, `sha2` only. No `penroam-core`, storage, Tauri, UI or device SDKs |
| `crates/penroam-sync-testkit` | `InMemoryServer` fake server (test scaffolding, not production), deterministic fixture generator `penroam-sync-fixtures` | the protocol crate, `serde`, `serde_json`, `thiserror`, `sha2`, `uuid` |

The protocol crate itself contains no cryptography and no network code. It fixes the bytes that signatures and AEAD cover; the client crate implements them (§13).

## 1. Version numbers

Each number is independent. None is derived from another.

| Constant | Value | Describes |
|---|---|---|
| `PROTOCOL_MAJOR` / `PROTOCOL_MINOR` | 1 / 10 | HTTP sync protocol. A different major is never compatible. A minor adds features, and each new feature is gated by a capability. |
| `ENVELOPE_VERSION` | 1 | Opaque remote container: envelope header, canonical bytes, framing |
| `OP_SCHEMA_VERSION` (min supported `OP_SCHEMA_MIN_SUPPORTED`) | 6 (1) | Encrypted semantic operation payload |
| `FILE_FORMAT_VERSION` | 1 | Local `.prp` page file |
| `JOURNAL_FORMAT_VERSION` | 1 | Local operation journal |
| `ARCHIVE_FORMAT_VERSION` | 2 | `.penroam` archive |
| `NOTEBOOK_SCHEMA_VERSION` | 2 | Notebook model schema |
| `PAGE_SCHEMA_VERSION` | 1 | Page model schema |

The local-format numbers are copied into the protocol crate on purpose, because it must not depend on storage. They are advertised in `contract-manifest.json`:

```json
{ "protocol": {"major": 1, "minor": 10}, "envelope_version": 1,
  "op_schema": {"min": 1, "max": 6},
  "formats": {"file_format": 1, "journal_format": 1, "archive_format": 2, "notebook_schema": 2, "page_schema": 1},
  "git_sha": null }
```

`git_sha` is `null` in the committed fixture. Release tooling will fill it in. A cross-check test against the real storage/core constants is planned. It is owned by the storage/core side.

## 2. Compatibility and negotiation

* `GET /v1/meta` returns `ServerMeta { min_client_protocol, max_client_protocol, capabilities, limits, server_instance_id }`.
* `negotiate(ProtocolRange::CLIENT, &meta)` picks the **highest version both sides support**. If the ranges do not overlap, it returns `Incompatible`:
  * `ClientTooOld`: the client needs an update.
  * `ServerTooOld`: the server is outdated.
  * `MalformedRange`: an advertised range has min > max.

  Every `Incompatible` maps to `upgrade_required`. The client stops syncing, keeps its outbox and local data, and shows an actionable state. It never "tries anyway".
* Minor features are **never assumed from the version number**. Use them only if `meta.has_capability(..)` is true. Current capability strings: `ops.batch.v1`, `ops.pull.v1`, `acks.v1`, `usage.v1` (1.0), `keylog.v1`, `blobs.v1`, `checkpoints.v1` (1.0, §12), `auth.v1` (1.1, §12a; redirect options 1.2), `account.v1` (1.3, §12b), `models.v1` (1.4, §12c), `store-purchases.v1` (1.5, §12d), `account-key.v1` and `vaults.v1` (1.6, §12e), `sharing.v1` (1.7, §12f), `live.v1` (1.8, §12g), `comments.v1` (1.9, §12h), `history.v1` (1.10, §12i). Clients ignore unknown capabilities.
* Minor history: 1.0 is the original HTTP mapping; 1.1 adds `auth.v1` and nothing else. A 1.0 client works unchanged against a 1.1 server that also accepts its tokens. 1.2 adds two optional `AuthConfig` fields, the `loopback-ports` redirect kind and the mobile redirect (§12a). A 1.1 client works against a 1.2 server whose `redirect` is `loopback`; it refuses `loopback-ports` as an unknown kind. 1.3 adds `account.v1` (§12b) and the error code `reauth_required`; older clients never call the new routes and read the new code as `unknown`. 1.4 adds `models.v1` (§12c) and nothing else. 1.7 adds `sharing.v1` (§12f) and the error codes `access_revoked`, `invitation_expired` and `invalid_role`; older clients never call the new routes and read the new codes as `unknown`. 1.8 adds `live.v1` (§12g), a WebSocket that carries hints and awareness but never notebook data; clients without it sync exactly as before. 1.9 adds `comments.v1` (§12h), the `commenter` role and the live frames `comment_committed` and `notification`. 1.10 adds `history.v1` (§12i): attribution and the previous checkpoint.
* Clients must call `Limits::validate()` on advertised limits. They refuse values that are 0 or above the hard maxima.
* Op schema: servers relay payloads whose `op_schema_version` is newer than they know, because the payload is opaque to them. A client that cannot apply a newer schema calls `EnvelopeHeader::check_op_schema_supported()`. On failure it pauses with `upgrade_required` and keeps the ciphertext. It never drops the operation.
* Unknown `ErrorCode` strings deserialize to `unknown`, which is treated as not retryable.
* `EnvelopeHeader` JSON uses `deny_unknown_fields`, so a header cannot carry unsigned extra data that a receiver would ignore.

## 3. Identifiers

`DeviceId`, `OpId`, `NotebookRoutingId`, `AccountId` and `BlobId` are opaque strings. They are validated when constructed and when deserialized:

* non-empty
* at most 128 bytes (`ID_MAX_LEN`). A server may advertise a lower `max_id_length`.
* charset `[A-Za-z0-9_-]`

The client generates op ids (for example a hyphenated UUIDv4/v7) and keeps each one stable across retries. A sortable id never implies causal order. Notebook routing ids must not be titles.

## 4. Envelope header (`envelope_version = 1`)

```json
{
  "envelope_version": 1,
  "op_id": "0190c6f2-7b1a-7cc0-9d1e-000000000002",
  "device_id": "dev-a-3b1f",
  "device_seq": 2,
  "notebook_id": "nb-7f3c2a9e",
  "depends_on": [{"device_id": "dev-b-c94e", "device_seq": 9}, {"device_id": "dev-a-3b1f", "device_seq": 1}],
  "key_epoch": 1,
  "op_schema_version": 1,
  "ciphertext_sha256": "<64 lowercase hex>",
  "ciphertext_length": 1962,
  "signature": "<unpadded base64url>"
}
```

| Field | Type | Rule |
|---|---|---|
| `envelope_version` | u16 | Must be 1 |
| `op_id`, `device_id`, `notebook_id` | id | See §3. Length must be ≤ `limits.max_id_length` |
| `device_seq` | u64 | Per-device, strictly increasing |
| `depends_on` | `[{device_id, device_seq}]` | ≤ `max_depends_on`, no duplicates. A reference to the **own** device must have `device_seq < own device_seq` (no self-reference or cycle). Order on the wire does not matter. |
| `key_epoch` | u32 | Content key epoch |
| `op_schema_version` | u16 | ≥ 1 (0 is invalid). Newer values are relayed (§2). |
| `ciphertext_sha256` | string | Exactly 64 **lowercase** hex characters |
| `ciphertext_length` | u64 | `1..=max_ciphertext_bytes_per_op` |
| `signature` | string | 1..=512 characters of canonical unpadded base64url: the Ed25519 signature (§13). The server does not verify it (it does not hold the membership log); receiving clients verify it before decrypting. Fixtures use a placeholder (64 × `0xA5`). |

`EnvelopeHeader::validate(&limits)` returns a typed `EnvelopeError`. Each error has a stable `kind()` and an `error_code()`:

| kind | wire code |
|---|---|
| `unsupported_envelope_version`, `unsupported_op_schema_version` | `upgrade_required` |
| `ciphertext_too_large` | `payload_too_large` |
| `invalid_op_schema_version`, `id_too_long`, `too_many_dependencies`, `duplicate_dependency`, `dependency_cycle`, `empty_ciphertext`, `invalid_ciphertext_hash`, `invalid_signature_encoding` | `invalid_envelope` |

`verify_ciphertext(header, bytes)` checks the declared length and SHA-256. A mismatch returns `integrity_mismatch`. This is an integrity check only; authenticity comes from the device signature, which receiving clients check (§13).

## 5. Canonical bytes

These are the bytes a device signs and the bytes used as AEAD associated data (the signing and encryption are done by the client, §13). The rules:

* A fixed ASCII domain prefix that ends in `\0`. The prefix has no length prefix.
* Fields always appear in the same fixed order.
* **All integers are u64 little-endian**, whatever their Rust width.
* **All strings are a u32 little-endian byte length followed by the UTF-8 bytes.**
* `depends_on` is a u32 LE count, then the entries **sorted by (device_id bytes, device_seq)**.
* No JSON and no string concatenation.

Always validate a header before signing or verifying it.

### 5.1 `canonical_signing_bytes`: everything except `signature`

| # | Offset | Field | Encoding | Size |
|---|---|---|---|---|
| 0 | 0 | domain | `"penroam/envelope/v1\0"` (`70656e726f616d2f656e76656c6f70652f763100`) | 20 |
| 1 | 20 | envelope_version | u64 LE | 8 |
| 2 | 28 | op_id | u32 LE len ‖ bytes | 4 + n |
| 3 | … | device_id | u32 LE len ‖ bytes | 4 + n |
| 4 | … | device_seq | u64 LE | 8 |
| 5 | … | notebook_id | u32 LE len ‖ bytes | 4 + n |
| 6 | … | depends_on | u32 LE count ‖ sorted (u32 LE len ‖ device_id ‖ u64 LE device_seq)* | 4 + Σ(12 + n) |
| 7 | … | key_epoch | u64 LE | 8 |
| 8 | … | op_schema_version | u64 LE | 8 |
| 9 | … | ciphertext_sha256 | u32 LE len (= 64) ‖ ASCII lowercase hex | 68 |
| 10 | … | ciphertext_length | u64 LE | 8 |

Fixtures: `envelope-header.valid.json` produces `envelope-header.valid.signing-bytes.hex` (245 bytes). Its `depends_on` is deliberately unsorted on the wire.

### 5.2 `canonical_aad_bytes`: AEAD associated-data layout

This layout binds the payload to its identity, versions, key epoch, length and causal dependencies. It excludes `ciphertext_sha256` and `signature`. `ciphertext_length` is known before encryption for a fixed-tag AEAD.

| # | Offset | Field | Encoding | Size |
|---|---|---|---|---|
| 0 | 0 | domain | `"penroam/aead/v1\0"` | 16 |
| 1 | 16 | envelope_version | u64 LE | 8 |
| 2 | 24 | op_schema_version | u64 LE | 8 |
| 3 | 32 | key_epoch | u64 LE | 8 |
| 4 | 40 | op_id | u32 LE len ‖ bytes | 4 + n |
| 5 | … | device_id | u32 LE len ‖ bytes | 4 + n |
| 6 | … | device_seq | u64 LE | 8 |
| 7 | … | notebook_id | u32 LE len ‖ bytes | 4 + n |
| 8 | … | ciphertext_length | u64 LE | 8 |
| 9 | … | depends_on | as in 5.1 | 4 + Σ(12 + n) |

Fixture: `envelope-header.valid.aad-bytes.hex` (173 bytes).

## 6. Batch framing (`PRSB`)

JSON control headers travel next to the raw binary ciphertext. Ciphertext is never base64-encoded inside JSON. All integers are little-endian:

| Part | Encoding |
|---|---|
| magic | `"PRSB"` (4 bytes) |
| version | u16 = 1 |
| count | u32 |
| item × count | u32 header_len ‖ header JSON (UTF-8, compact) ‖ u32 ct_len ‖ ciphertext |
| end | no trailing bytes allowed |

* Push body (`POST /v1/ops/batch`): each item header is an `EnvelopeHeader`.
* Pull frame: each item header is a `PulledOp { server_seq, header }`, in the same order as `PullOpsResponse.items`.
* Media type: `application/vnd.penroam.batch.v1`.

The decoder rejects all of the following **before allocating**:

* a body larger than `max_batch_bytes`
* bad magic or version
* truncation at any byte
* trailing bytes
* `count > max_batch_envelopes`
* a count that cannot fit in the remaining bytes (8 bytes minimum per item)
* an empty header
* a header larger than `max_header_json_bytes`
* ciphertext larger than `max_ciphertext_bytes_per_op`

The encoder enforces the same limits. If any header does not parse, the server rejects the whole batch, because the op id is unknown and a per-op ack is impossible. Size failures map to `payload_too_large`. Everything else maps to `malformed_batch`.

## 7. Limits

| Field | Default | Hard max |
|---|---|---|
| `max_batch_envelopes` | 256 | 1024 |
| `max_batch_bytes` | 8 MiB | 64 MiB |
| `max_ciphertext_bytes_per_op` | 1 MiB | 16 MiB |
| `max_header_json_bytes` | 16 KiB | 64 KiB |
| `max_blob_bytes` | 64 MiB | 1 GiB |
| `max_depends_on` | 64 | 256 |
| `max_pull_page_size` (larger requests are clamped) | 500 | 1000 |
| `max_id_length` | 128 | 128 |

Quotas and pricing are server policy (`UsageResponse.quota_bytes`). They are never permanent client limits.

## 8. DTOs and routes

Routes are defined in `penroam_sync_protocol::routes` and frozen for protocol 1.0 (HTTP mapping in §12). Every route except `/v1/meta` needs `Authorization: Bearer <token>`.

| Route | Request | Response |
|---|---|---|
| `GET /v1/meta` | — | `ServerMeta` |
| `POST /v1/devices`, `GET /v1/devices`, `DELETE /v1/devices/{id}` | `DeviceRegistrationRequest { device_id?, signing_public_key, encryption_public_key, label? }` (keys opaque to the server; the label is server-visible, so clients send a generic one) / `DeviceListResponse { devices: [DeviceInfo] }` | `DeviceRegistrationResponse { device_id }`. Clients never trust keys from these routes; membership comes from the key log (§14) |
| `POST /v1/ops/batch` | PRSB frame of `EnvelopeHeader`s | `PushOpsResponse { acks: [{op_id, result}] }` |
| `GET /v1/ops?cursor=..&limit=..` | `PullOpsRequest { cursor?, limit }` | `PullOpsResponse { items: [{server_seq, header}], next_cursor, has_more }` plus a PRSB frame of `PulledOp`s (§8.1) |
| `POST /v1/acks` | `AckRequest { applied_cursor }` | — |
| `GET /v1/usage` | — | `UsageResponse` |
| `POST /v1/checkpoints`, `GET /v1/checkpoints/latest` | `CheckpointRecord` | 204 / `CheckpointRecord` (§15a) |
| `/v1/blobs/uploads` | constant only | not implemented (blobs use `PUT /v1/blobs/{id}`) |

The `result` of each op is tagged:

* `{"status":"accepted","server_seq":N}`
* `{"status":"duplicate","server_seq":N}` (an identical retry)
* `{"status":"rejected","error":ErrorBody}`

Acks always name exact operations, never just "the batch". A `Cursor` is opaque bounded base64url (at most 512 characters). Persist `next_cursor` only after the items have been applied durably. `has_more` says whether more items existed when the query ran.

### 8.1 Pull transport mapping

The JSON control document carries the headers. The ciphertexts travel in a PRSB frame whose items match `items` one to one. Over HTTP, the proposal is: a framed response (`Accept: application/vnd.penroam.batch.v1`) carries the pagination in the `Penroam-Next-Cursor` and `Penroam-Has-More` response headers. The testkit returns both forms as `PullPage { response, frame }`. This mapping is not frozen until a real HTTP client and server exist.

## 9. Errors

`ErrorBody { code, message, request_id, retry_after_ms? }`. `message` is safe to display and never contains secrets or plaintext.

| code | HTTP | auto-retry | client guidance |
|---|---|---|---|
| `malformed_request` | 400 | no | Bug. Report it and keep the outbox. |
| `unauthenticated` | 401 | no | Re-authenticate. Never erase the outbox. |
| `forbidden` | 403 | no | Account/device mismatch. Surface it. |
| `device_revoked` | 403 | no | Re-enroll the device. Keep local data. |
| `reauth_required` | 403 | no | The action needs a recent sign-in (§12b). Sign in again, then retry with the new account session. |
| `access_revoked` | 403 | no | The caller's membership of a shared notebook was removed, or they left (§12f). Stop syncing that space and keep every local copy and unsent operation. |
| `not_found` | 404 | no | Unknown resource |
| `conflict` | 409 | no | State conflict. Refresh and decide. |
| `op_id_conflict` | 409 | no | The op_id or device_seq was reused with different content. This is a local bug or corruption. Do not overwrite. |
| `recovery_required` | 409 | no | Run the recovery/rebase flow. Preserve unsent ops. |
| `cursor_expired` | 410 | no | Fetch the latest checkpoint, import it, then continue from the cursor it covers (§15a). Without a usable checkpoint the client stops pulling (`rebaseRequired`) and keeps uploading its own operations. |
| `checkpoint_required` | 410 | no | Same as `cursor_expired` |
| `invitation_expired` | 410 | no | The invitation can no longer be accepted or declined (§12f). Ask the owner for a new one. |
| `payload_too_large` | 413 | no | Split the batch or respect the limits. |
| `invalid_envelope` | 422 | no | The header failed validation. |
| `malformed_batch` | 422 | no | Framing error |
| `integrity_mismatch` | 422 | no | Length/SHA-256 mismatch. Re-read the ciphertext and retry once as a new request. |
| `invalid_cursor` | 422 | no | The cursor was tampered with or belongs to another account. Restart from the last applied cursor. |
| `validation_failed` | 422 | no | Other semantic validation failure |
| `invalid_role` | 422 | no | Only `editor` and `viewer` can be granted (§12f). |
| `upgrade_required` | 426 | no | Pause sync and prompt the user to update. Keep all data. |
| `rate_limited` | 429 | **yes** | Back off, and wait at least `retry_after_ms` |
| `quota_exceeded` | 507 | no | Show a quota state. Ops stay queued. |
| `internal_error` | 500 | **yes** | Back off |
| `service_unavailable` | 503 | **yes** | Back off, and wait at least `retry_after_ms` |
| `unknown` (any unrecognized code) | — | no | Surface it |

`error-codes.json` pins this table (code, status, retryable).

**Retry policy.** `RetryPolicy { base_delay_ms = 500, max_delay_ms = 60000, max_attempts = 8, max_retry_after_ms = 15 min }` uses exponential backoff with **full jitter**:

* `delay = random % (min(cap, base·2^attempt) + 1)`
* The random `u64` is an input, so tests are deterministic.
* `delay_for(error, attempt, random)` returns `None` when the error is not retryable or the attempts are used up.
* Otherwise it returns `max(jitter, min(retry_after_ms, max_retry_after_ms))`.

This prevents retry storms. HTTP success means the server accepted the request. It does not mean the remote change was applied.

## 10. Fake server (`InMemoryServer`, testkit only)

* **Accounts and devices.** Accounts and devices are created through admin calls. Authentication is simulated: callers pass the account and device.
  * A pushed envelope's `device_id` must equal the pushing device. Otherwise the push fails with `forbidden`.
  * Revoked devices get `device_revoked`.
* **Push.**
  * Each envelope is validated, then its length and SHA-256 are checked.
  * Idempotency is keyed on `(account, op_id)`. An identical header returns `duplicate`. The same op_id with different content returns `op_id_conflict`. A `(device_id, device_seq)` reused by another op_id also returns `op_id_conflict`.
  * A quota check runs before acceptance.
  * One lock covers assigning the next `server_seq` and storing the op, so every accepted op gets a strictly increasing, gap-free sequence number.
* **Pull.**
  * The cursor encodes the last delivered `server_seq`, so pagination stays stable while other clients append.
  * Pages are clamped to `max_pull_page_size` and `max_batch_bytes`.
  * Cursors are `base64url(payload ‖ HMAC-SHA256(secret, payload)[..16])`. The payload binds account, stream and protocol major. The secret is random per server. **This is testkit-only and not a production crypto design.**
  * `expire_cursors_before(account, seq)` simulates compaction: an older cursor gets `cursor_expired`, and a request with no cursor gets `checkpoint_required`.
* **Acks.** Each device's applied cursor is tracked separately and only moves forward.
* **Usage.** Op count and bytes are counted. Blob counters stay 0.
* **Sharing spaces** (extended mode, §12f). The sync methods take `impl Into<Caller>`: a plain
  account id as before, or `Caller::member(space, member)` for a member's account session on a
  space; on device routes the member is the one who registered the device there. Membership is
  resolved under the same lock as the request, so a removal and a concurrent push serialize.
  `set_verified_email` and `set_clock_ms` / `advance_clock_ms` drive invitation matching and
  expiry; `state_fingerprint()` lets tests show that a refused request changed nothing.
* **Fault injection.**
  * `fail_next_requests(n, code)`: the next n requests fail without being processed.
  * `drop_next_responses(n)`: the request is processed and persisted, but the caller gets `RequestError::ResponseLost`. The retry must then come back as `duplicate`.

## 11. Fixtures and the compatibility check

`crates/penroam-sync-protocol/fixtures/v1/` holds the generated fixtures. They are deterministic: fixed ids, fixed pseudo-ciphertext (`SHA-256(label ‖ counter)` blocks), a fixed server secret and a placeholder signature. They include:

* meta and contract manifest
* the error-code table
* a valid header with its signing/AAD hex
* nine invalid headers, each with its expected `kind` and code
* two push batches (`.bin`) and their responses (accepted; and duplicate / op_id_conflict / integrity_mismatch / accepted)
* two pull pages (JSON and `.bin`)
* ack, usage and device registration
* error bodies
* the shared-notebook documents of §12f (`sharing-*.json`) and the `access_revoked`,
  `invitation_expired` and `invalid_role` error bodies
* every live frame of §12g (`live-*.json`, one compact JSON frame per file, including one `bye` per
  code) and the awareness associated data (`live-awareness.aad.hex`)
* the comment documents of §12h (`comment-*.json`, a comment push batch `comment-push-batch.bin`,
  `notification-*.json`)
* an attribution page of §12i (`attribution-page.json`, with an erased account)

```sh
cargo run -p penroam-sync-testkit --bin penroam-sync-fixtures -- crates/penroam-sync-protocol/fixtures/v1          # write
cargo run -p penroam-sync-testkit --bin penroam-sync-fixtures -- --check crates/penroam-sync-protocol/fixtures/v1  # verify (exit 1 + diff summary)
```

`crates/penroam-sync-protocol/tests/fixtures.rs` is the public schema compatibility check. Every fixture must:

* deserialize into the current types
* re-serialize **byte-identically** (pretty JSON plus a trailing newline)
* if it is binary or hex, be reproduced exactly by the current encoders

The fixture set itself is also pinned. `crates/penroam-sync-testkit/tests/fixtures.rs` runs the `--check` comparison as a test.

Changing a committed fixture is a wire-visible change. It needs an explicit version decision.

## 12. HTTP mapping (frozen for 1.0)

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/meta` | none | — | `ServerMeta` |
| `POST /v1/devices` | account | `DeviceRegistrationRequest` | `DeviceRegistrationResponse` |
| `GET /v1/devices` | account | — | `DeviceListResponse` |
| `DELETE /v1/devices/{id}` | device | — | 204 |
| `POST /v1/ops/batch` | device | PRSB frame of `EnvelopeHeader`s (`application/vnd.penroam.batch.v1`) | `PushOpsResponse` |
| `GET /v1/ops?cursor=&limit=` | device | `Accept: application/vnd.penroam.batch.v1` | PRSB frame of `PulledOp`; `Penroam-Next-Cursor` and `Penroam-Has-More: true\|false` headers. With `Accept: application/json`: `PullOpsResponse` without ciphertexts |
| `POST /v1/acks` | device | `AckRequest` | 204 |
| `GET /v1/usage` | account | — | `UsageResponse` |
| `GET /v1/keylog?from=N` | account | — | `KeyLogPage` (at most 256 entries) |
| `POST /v1/keylog` | account | `KeyLogAppendRequest` | `KeyLogAppendResponse`; 409 `conflict` when `index` is not the current length |
| `PUT /v1/blobs/{id}` | device | raw bytes, `Penroam-Content-Sha256: <hex>` | `BlobPutResponse` |
| `GET /v1/blobs/{id}` | device | — | raw bytes |
| `POST /v1/checkpoints` | device | `CheckpointRecord` (blob uploaded first) | 204; 409 `conflict` if older than the stored one |
| `GET /v1/checkpoints/latest` | device | — | `CheckpointRecord`, or 404 `not_found` |

* "Account" tokens identify an account; "device" tokens identify a registered device of it.
  How tokens are obtained is not part of this protocol (the development test server has a
  `POST /_test/session` stub; a hosted service uses its own sign-in).
* Every response carries `Penroam-Request-Id`. Errors are an `ErrorBody` with the status of
  §9 and, when `retry_after_ms` is set, `Retry-After` in whole seconds (rounded up).
* Bodies need `Content-Length`; servers check size limits before reading the body.
* New capabilities in 1.0: `keylog.v1`, `blobs.v1`, `checkpoints.v1`. Clients use these routes only when the
  capability is listed.

## 12a. Sign-in and sessions (`auth.v1`, protocol 1.1; redirect options 1.2)

Servers with real accounts list `auth.v1`. Types are in `penroam_sync_protocol::auth`; the
client side is `penroam_sync::auth`.

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/auth/config` | none | — | `AuthConfig { issuer, client_id, scopes, redirect, loopback_ports?, mobile_redirect_uri? }` |
| `POST /v1/auth/session` | none | `SessionRequest { id_token }` | `SessionTokens` (account session) |
| `POST /v1/auth/refresh` | none | `RefreshRequest { refresh_token }` | `SessionTokens` (same scope) |
| `POST /v1/auth/logout` | account or device | — | 204 |
| `POST /v1/auth/device-challenge` | account or device | `DeviceChallengeRequest { device_id }` | `DeviceChallenge { challenge, expires_in_s }` |
| `POST /v1/auth/device-session` | account or device | `DeviceSessionRequest { device_id, challenge, signature }` | `SessionTokens` (device session) |

`SessionTokens { account_id, device_id?, access_token, expires_in_s, refresh_token }`. Tokens are
opaque; clients store them in the keychain and never log them. Once a client has a device session it
ends its account session: only an account session can fetch the account key (§12e), and a removed
device shouldn't be left holding one.

1. **Provider sign-in (client).** Fetch `{issuer}/.well-known/openid-configuration`; its
   `issuer` must equal `AuthConfig.issuer`. Run the authorization-code flow with PKCE `S256`
   (RFC 7636) in the **system browser**, never an embedded web view. Check `state` on the
   callback and the ID token's `nonce` after the code exchange. Clients must refuse settings
   that fail `AuthConfig::validate()`. How the answer comes back:
   * **Desktop, `redirect: "loopback"`:** `http://127.0.0.1:{port}/callback` on a port chosen
     per attempt (RFC 8252 §7.3). The provider must accept any port.
   * **Desktop, `redirect: "loopback-ports"` (1.2):** the same URI on the first free port of
     `loopback_ports` (1 to 8 distinct ports, tried in order), for providers that require every
     redirect URI to be registered exactly. If all are busy, the sign-in fails; it never falls
     back to another port.
   * **Mobile (1.2):** `mobile_redirect_uri`, a private-use URI scheme in reverse domain-name
     form (RFC 8252 §7.1), e.g. `ink.penroam.app://callback`. The operating system hands the
     link to the app that claims the scheme; the app only accepts its own scheme. Without
     `mobile_redirect_uri` the mobile apps cannot sign in to that server. Fixture:
     `auth-config.loopback-ports.json`.
2. **Session exchange (server).** The server verifies the ID token's signature against the
   issuer's JWKS, `iss`, `aud` (= `client_id`), `exp` and `iat`, maps `(iss, sub)` to an
   account and returns an **account session**. An account session may use `/v1/devices`
   (register, list), `/v1/keylog`, `/v1/usage`, `/v1/account*` (§12b) and `/v1/auth/*`. Every other protected route
   answers 403 `forbidden`.
3. **Device session.** The device asks for a challenge, signs
   `canonical_device_auth_bytes(account_id, device_id, challenge, server_instance_id)` with its
   Ed25519 key, and sends the signature. Layout: domain `"penroam/device-auth/v1\0"`, then the
   four strings, each as u32 LE length + UTF-8 bytes. The server issues a **device session** only
   if the challenge is unused and unexpired, the signature verifies against the device's
   registered signing key, and the device is an **active member of the key log with that same
   key** (§14). So a stolen account session cannot read or write notes on its own. Fixture:
   `auth-device-session.signing-bytes.hex`.
4. **Refresh and revocation.** Access tokens are short-lived. Each refresh token works once and
   is replaced by the one in the response; presenting a used refresh token revokes the whole
   session. A device session stops working (refresh included) when the device is revoked or
   removed from the key log. `unauthenticated` (401) means sign in again; local notes and the
   outbox are kept.

The development test server does not list `auth.v1`; it keeps its `/_test/session` stub.

## 12b. Plan, storage allowance and billing links (`account.v1`, protocol 1.3)

Servers that give accounts a storage allowance, and possibly sell larger ones, list
`account.v1`. Types are in `penroam_sync_protocol::account`; the client calls are inherent
methods of `penroam_sync::transport::HttpTransport`. Payment providers are **not** part of the
protocol: the app never sees a provider id or a price id, and never reports a payment. Plans
bought through an app store are in §12d.

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/account` | account or device | — | `AccountState` |
| `POST /v1/account/billing-link` | account or device | `BillingLinkRequest { action, offer_id? }` | `BillingLink { url, expires_in_s }` |
| `POST /v1/account/deletion` | account session from a recent sign-in | `{}` | `DeletionState { requested_at_unix_s, erase_after_unix_s }` |
| `DELETE /v1/account/deletion` | account or device | — | 204 |

`AccountState { account_id, plan, storage, writable, read_only_reason?, offers, actions,
deletion?, store_account_token? }`:

* `plan { id, name, status, renews_at_unix_s?, ends_at_unix_s?, managed_in? }`. `status` is one of `free`,
  `trialing`, `active`, `canceling` (ends at `ends_at_unix_s`), `past_due` (a payment failed; the
  plan's allowance holds until `ends_at_unix_s`, the end of the grace period) or `granted`
  (operator allowance, may end at `ends_at_unix_s`).
* `storage { used_bytes, quota_bytes, free_quota_bytes? }`. `quota_bytes` is the allowance in
  force now (`null` = unlimited); `free_quota_bytes` is what every account keeps without a plan.
* `writable` is false exactly when `read_only_reason` is set: `over_quota` (stored data exceeds
  the allowance, for example after a plan ended), `suspended` (operator) or `deletion_pending`.
  A read-only account still pulls, downloads blobs and lets the user export; uploads fail with
  `quota_exceeded` and stay queued on the device. Nothing on the device is deleted or locked.
* `offers [{ id, name, price_label, quota_bytes, store_products? }]`: paid plans the account can start. The
  server formats `price_label`; the billing page shows the binding price.
* `actions`: what the user can do now, from `subscribe`, `subscribe_in_store`, `manage_billing`,
  `request_deletion`, `cancel_deletion`. Clients only call an action that is listed.

All strings except ids are open sets: clients ignore unknown statuses, reasons and actions.
Clients call `AccountState::validate()` and refuse responses that fail it.

**Billing links.** `subscribe` names an offer id from `offers`; `manage_billing` takes none. The
server creates the page (for example a hosted checkout or billing portal session) for the
session's account and returns its URL. Clients accept only what `BillingLink::validate()`
accepts (absolute `https://`, no credentials, at most 2048 characters) and open it in the
**system browser**. The app does not learn the outcome from the browser: it reads
`GET /v1/account` again when it returns to the foreground. The server derives the plan from its
payment provider's verified records, never from the client. A client build distributed through
an app store whose rules forbid outside purchase links does not open billing links; that is a
client decision.

**Deletion.** `POST /v1/account/deletion` needs an **account** session created by a sign-in within
the server's re-authentication window (the hosted service uses 10 minutes); otherwise it answers
403 `reauth_required`. During the cooling-off period (until `erase_after_unix_s`) the account is
read-only (`deletion_pending`), downloads keep working, and `DELETE /v1/account/deletion`
withdraws the request. Erasing the cloud copy never touches notes on devices.

The development test server lists `account.v1` in its extended mode: a free plan whose
allowance is the account's quota, no offers and no actions (the action routes answer
`forbidden`). Fixtures: `account-state.free.json`, `account-state.over-quota.json`,
`account-state.past-due.json`, `account-billing-link-request.json`, `account-billing-link.json`,
`account-deletion.json`.

## 12c. Model distribution (`models.v1`, protocol 1.4)

Servers that distribute models (handwriting recognition, and sketch generation, see the `kind`
field below) list `models.v1`. Types are in
`penroam_sync_protocol::models`; signature checking and the HTTP calls are in
`penroam_sync::models`. Models have nothing to do with the notes in an account: both routes take
no token, and clients send none.

| Route | Response |
|---|---|
| `GET /v1/models/catalog` | `SignedCatalog`, or 404 `not_found` when nothing is published |
| `GET /v1/models/files/{sha256}` | The `.penroam-model` archive with that SHA-256 (raw bytes), or 404 `not_found` |

`SignedCatalog` is `{ key_id, catalog, signature }`. `catalog` is the `ModelCatalog` as JSON
**text**, and `signature` is the base64url Ed25519 signature over the bytes
`penroam/model-catalog/v1\0` followed by that text. The signature covers the text as sent, so
nothing is re-serialized to check it.

```json
{
  "format": "penroam-model-catalog",
  "format_version": 1,
  "sequence": 12,
  "models": [{
    "kind": "handwriting",
    "id": "penroam-handwriting-en",
    "version": "2026.11.0",
    "name": "Penroam handwriting model (English)",
    "license": "…",
    "languages": ["en"],
    "sha256": "<64 lowercase hex digits>",
    "bytes": 41234567,
    "model_format_version": 1,
    "min_app_version": "0.2.0",
    "access": "free",
    "recommended": true
  }]
}
```

Client rules:

1. Catalogs are signed by a release process, with a key the API server does not hold. The API
   server is a mirror and is not trusted: a client accepts a catalog only if `key_id` names a key
   built into the app and the signature verifies, and it checks the signature before parsing the
   text. A client with no trusted key makes no request.
2. A client refuses a catalog whose `sequence` is below the highest it has accepted, so an old
   signed catalog cannot be replayed. Publishers increase `sequence` with every catalog.
3. A client offers the first entry with `recommended: true` that it can use: `access` is `free`,
   its app version is at least `min_app_version`, and it reads `model_format_version`.
   **An unknown `access` value means the entry is not for this client.** That is how entries
   needing something more, such as a paid plan, can be added without older clients trying them.
4. `version` is compared for equality only. An installed model that differs from the recommended
   one is offered as an update, which lets a catalog replace a model with one of another id, or
   move back to an earlier version.
5. A client discards a download whose size or SHA-256 differs from the entry, and then installs
   it as described in [`../formats/handwriting-model.md`](../formats/handwriting-model.md).
6. Unknown JSON fields are ignored. A higher `format_version` is refused and the client offers
   nothing.
7. `kind` says what sort of model an entry is: `handwriting` (also when the field is absent, so
   catalogs written before it existed read unchanged), `sketch` (a model that draws what a few typed words describe,
   [`../formats/sketch-model.md`](../formats/sketch-model.md)), or a kind a later version
   defines. A client looks entries up by kind and ignores kinds it does not use, so a catalog
   may list several kinds side by side. `model_format_version` is the format version of that
   kind's bundle, and a client compares it with the newest it reads *for that kind*. For
   `handwriting` the rules above apply as written (including `recommended`); for any other kind
   the first usable entry in catalog order is the one to offer and `recommended` is ignored.
   Clients that predate `kind` read every entry as a handwriting model, so a publisher gives
   entries of other kinds `recommended: false`: those clients only look at recommended entries.
   That is what keeps them out. `min_app_version` cannot do it alone, because it ignores `-pre`
   and `+build` suffixes and so cannot tell two pre-releases of one version apart. The handwriting flow in the app uses
   `ModelCatalog::recommended`, which returns only handwriting entries.

Servers may answer 429 and 503 like any route. Nothing about models affects sync.

## 12d. Plans bought through an app store (`store-purchases.v1`, protocol 1.5)

Servers that sell plans through the App Store or Google Play list `store-purchases.v1`. It adds
to §12b, and a client that doesn't know it loses nothing.

| Route | Token | Request | Response |
|---|---|---|---|
| `POST /v1/account/store-purchase` | account or device | `StorePurchaseRequest { store, transaction }` | `AccountState` |

* `offers[].store_products { apple_product_id?, google_product_id?, google_base_plan_id? }` name the
  plan in each store. A store app shows the price the store reports, never `price_label`.
* `actions` lists `subscribe_in_store` when the account can start a store plan. Each account has one
  paid plan at a time, across every way of paying.
* `store_account_token` is an opaque UUID. The app attaches it to the purchase, as Apple's
  `appAccountToken` or Play's `obfuscatedAccountId`. It isn't the account id.
* `plan.managed_in` says where a paid plan is changed or cancelled: `web`, `app_store` or
  `google_play`. A store plan can't be changed through this server, so the app links to the store's
  subscription settings. The server can't cancel a store plan either, so a client warns about that
  before requesting account deletion.

**Purchase flow.**

1. The app buys `store_products` through the store, attaching `store_account_token`.
2. It sends `POST /v1/account/store-purchase`, with `store` `app_store` and an App Store transaction
   id as `transaction`, or `google_play` and a Play purchase token.
3. The server looks the identifier up with the store and derives the plan from the answer. The
   identifier is only a lookup key, so a client can't claim a payment.
4. On success the app finishes the store transaction. The app must not finish it earlier: a
   transaction left unfinished is delivered again, which is what makes a crash or an outage safe.

`conflict` (409) means the purchase already belongs to another account: the plan stays there, and the
app finishes the transaction and tells the user. `validation_failed` (422) means the store doesn't
know the purchase or it isn't active. A retryable error means the store couldn't be reached.

Restoring repeats step 2 with the store's current purchases. It's idempotent.

## 12e. Stored account keys and vaults (`account-key.v1`, `vaults.v1`, protocol 1.6)

**Stored account key.** With `account-key.v1`, signing in is all that adding a device takes. Types
are in `penroam_sync_protocol::vault`.

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/account/key` | account | — | `AccountKeyDocument { key }`, or 404 `not_found` |
| `PUT /v1/account/key` | account | `AccountKeyDocument { key }` | 204; 409 `conflict` if one is stored |

`key` is the base64url root secret of §14. To connect, a client fetches it. If there is none and the
key log is empty, it generates a root secret, stores it, and only then appends genesis, so a crash in
between leaves a key the next attempt reuses and two first devices settle on the one stored first.
If the key log isn't empty but no key is stored, only the recovery code can add a device, and doing so
stores the key. The client then enrolls itself with `addDevice`, signed by the account key.

The server can therefore read an account's ordinary notebooks. It should seal the key at rest, and
must refuse these routes for a device session, which is what a stolen device holds, and for a vault
session.

**Vaults.** A vault holds notebooks whose keys the server never receives. On the wire it's a hidden
second account of the same user: its own operation log, key log, blobs and checkpoints, under all the
rules of §13 to §15a. Only the account differs, so nothing in the envelope changes.

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/vaults` | account or device | — | `VaultListResponse { vaults }` |
| `POST /v1/vaults` | account or device | `CreateVaultRequest { lock, name }` | `VaultRecord` |
| `PUT /v1/vaults/{id}` | account or device | `UpdateVaultLockRequest { lock }` | 204 |
| `DELETE /v1/vaults/{id}` | account or device | — | 204 |
| `POST /v1/vaults/{id}/session` | account or device | `{}` | `SessionTokens` (account session on the vault) |

These tokens are the owner's; a session scoped to a vault gets 403 `forbidden`, as it does on
`/v1/account/*`. A vault of someone else is 404 `not_found`. `{id}` is `VaultRecord.vault_id`, which is
also the vault's account id.

* **Lock.** `VaultLock { kdf, memory_kib, iterations, parallelism, salt, wrapped_root }` wraps the
  vault's 32-byte root secret: the passphrase, NFC-normalized, goes through Argon2id (version 19, 32
  bytes out; new locks use 64 MiB, 3 iterations, 1 lane and a 16-byte salt), and the result seals the
  secret as in §13 with associated data `"penroam/vault-lock/v1"`. Clients refuse any `kdf` but
  `argon2id` and the parameters `VaultLock::validate()` refuses, before doing any work: the lock comes
  from the server. Passphrases have at least 12 characters.
* **Name.** `name` is opaque to the server: `seal(HKDF(root, info = "penroam/vault-name/v1"))` of the
  UTF-8 name, associated data `"penroam/vault-name/v1"`.
* **Opening.** A client opens the lock, or takes the root from the vault's recovery code (the same
  `PRK1-` format), asks for a vault session, then verifies the vault's **whole key log** against the
  root's account key and appends `addDevice`. A swapped lock fails there. If the key log is empty, the
  creating device never finished, and this device writes genesis. A client then gets a device session
  on the vault as in §12a.
* **Device ids.** A device uses its main account device id in each vault. When a device is removed
  from the owning account, the server must revoke the same id in every vault of that account, because
  the remover may not have them unlocked. A client that has one unlocked also removes the device from
  its key log, which rotates that vault's key.
* **Storage** counts towards the owner's allowance, and `read_only_reason` applies to vaults too.
  Erasing an account erases its vaults.
* **Which notebooks.** A client keeps its own record of which notebooks belong to which vault, and
  must record a notebook there before the main account's engine can see it, since that engine uploads
  every notebook it isn't told to leave alone. A notebook moves into a vault as a copy under a new id,
  and the original is purged; the purged original's operations remain in the main account.

The development test server lists both capabilities in its extended mode. Fixtures: none yet.

## 12f. Shared notebooks (`sharing.v1`, protocol 1.7)

A shared notebook lives in a **sharing space**: a hidden account, like a vault, owned by the
sharing account and holding exactly one notebook. It has its own operation log, key log, blobs,
checkpoints and cursors under every rule of §13 to §15a, so nothing in the envelope changes. What a
space adds is membership. Types are in `penroam_sync_protocol::sharing`; `{id}` is a `SpaceId`,
which is the space's account id.

**Privacy.** The space's root secret is stored on the server, exactly like an ordinary account key
copy (§12e), so **the server can read shared notebooks**. They are not zero-knowledge, and a vault
notebook cannot be shared.

**Removal is enforced by the server, not by keys.** Every member's devices hold the space root,
and a removed member keeps it. From the root they can unwrap every epoch key, including the ones
created after their removal, so they could read new ciphertext if they ever obtained it (for
example from a server compromise). What stops them is the server refusing all their requests
(`access_revoked`). Rotating the epoch on removal keeps their *devices* out of the key log, but
doesn't lock *them* out. Removal also **cannot erase copies their devices already downloaded**.

| Route | Token | Request | Response | Who |
|---|---|---|---|---|
| `GET /v1/shared-notebooks` | account or device | — | `SharedNotebookList { spaces }` | any account |
| `POST /v1/shared-notebooks` | account or device | `CreateSpaceRequest { idempotency_key, sealed_meta }` | `SharedNotebookRecord` | any account |
| `PUT /v1/shared-notebooks/{id}/meta` | account or device | `UpdateSpaceMetaRequest { sealed_meta }` | 204 | owner |
| `POST /v1/shared-notebooks/{id}/session` | account or device | `{}` | `SessionTokens` (account session on the space, acting as the caller) | active member |
| `GET /v1/shared-notebooks/{id}/key` | account or device | — | `AccountKeyDocument`; 404 until stored | active member |
| `PUT /v1/shared-notebooks/{id}/key` | account or device | `AccountKeyDocument` | 204; 409 `conflict` if one is stored | owner |
| `GET /v1/shared-notebooks/{id}/members` | account or device | — | `MemberList { members, invitations }` | every active member, whatever their role (viewers and commenters too); `invitations` only for the owner |
| `POST /v1/shared-notebooks/{id}/invitations` | account or device | `CreateInvitationRequest { email, role, idempotency_key }` | `InvitationRecord` | owner |
| `PATCH /v1/shared-notebooks/{id}/members/{account_id}` | account or device | `ChangeRoleRequest { role, version }` | `MemberRecord` | owner |
| `DELETE /v1/shared-notebooks/{id}/members/{account_id}` | account or device | — | 204 | owner (not themselves); a member removing themselves (leaving) |
| `GET /v1/invitations` | account or device | — | `IncomingInvitationList { invitations, reauth_required? }` | the invitee |
| `POST /v1/invitations/{inv}/accept` | account or device | `{}` | `SharedNotebookRecord`; 403 `reauth_required` if the email verification is too old | the invitee |
| `POST /v1/invitations/{inv}/decline` | account or device | `{}` | 204; 403 `reauth_required` as for accept | the invitee |
| `DELETE /v1/invitations/{inv}` | account or device | — | 204 | the space owner (cancel) |

These tokens are the caller's own; a vault or space session gets 403 `forbidden` on all of them.

* **Records.** `SharedNotebookRecord { space_id, role, state, owner, sealed_meta, version,
  created_at_ms }`; `MemberRecord { account_id, role, state, display, is_you, version, since_ms }`;
  `InvitationRecord { invitation_id, email, role, state, expires_at_ms, version }`;
  `IncomingInvitation { invitation_id, space_id, role, invited_by, expires_at_ms }`. Roles are
  `"owner"`, `"editor"`, `"viewer"` and, from protocol 1.9, `"commenter"` (§12h); a client reads a
  role it doesn't know as `"unknown"` and treats it as read-only (clients before 1.9 can't read
  `"commenter"` at all); membership states `"active"` and `"revoked"`; invitation
  states `"pending"`, `"accepted"`, `"declined"`, `"cancelled"` and `"expired"`. Times are Unix
  milliseconds.
* **Listing.** `GET /v1/shared-notebooks` returns owned spaces, active memberships and revoked
  memberships, one record per space, oldest first. A revoked record is how a member's other
  devices learn that access was removed.
* **Sealed title.** `sealed_meta` is canonical unpadded base64url of at most 4096 characters:
  `seal(HKDF(space_root, info = "penroam/space-meta/v1"))` of the JSON `{"notebook_id", "title"}`,
  sealed as in §13 with associated data `"penroam/space-meta/v1"`. The server never parses it.
  `version` increases on every change. Only the owner may change it (editors get 403 `forbidden`),
  because it names the notebook id and an editor could point members at another notebook.
* **Who is who.** `display` and `invited_by` are verified sign-in emails, shown only to members of
  that space (and to an invitee, the owner's). An incoming invitation carries no title or content.
* **Invitations.** The server matches them against the invitee's verified sign-in email after
  `normalize_email`: trim surrounding whitespace, then lowercase the whole address with Unicode
  simple lowercasing. No normalization form is applied, so clients send NFC. Addresses with
  whitespace, control characters or bidirectional formatting characters (U+202A–U+202E,
  U+2066–U+2069, U+200E, U+200F, U+061C) are refused (`validation_failed`), as verified emails and
  in `display` and `invited_by`, so a member's name can't be made to read as someone else's. Creating one answers
  with the same status and shape whether or not the address belongs to an account. The same
  `idempotency_key` returns the same invitation; the same key with another email or role, a second
  pending invitation to one address, or inviting a current member is 409 `conflict`. `owner` is
  422 `invalid_role`. Invitations expire 14 days after creation (`INVITATION_TTL_MS`). A server
  should cap pending invitations per space and per owner (429 `rate_limited`); the test server
  allows 50 per space.
* **Answering.** Accept is idempotent: accepting again returns the same record, and a member who was
  removed after accepting gets 403 `access_revoked` rather than being let back in. An expired
  invitation is 410 `invitation_expired` for accept and decline. A declined invitation can't be
  accepted (409 `conflict`), and decline is idempotent; the owner may invite the same address again.
  A cancelled invitation is 404 `not_found` to the invitee. Cancelling twice succeeds; cancelling an
  answered or expired invitation is 409 `conflict`.
* **Fresh sign-in for invitations.** Invitations are addressed by email, so the server may require
  the caller's email to have been verified by a sign-in within a re-authentication window it
  chooses. If it is older, accept and decline answer 403 `reauth_required`: sign in again, then
  retry. `GET /v1/invitations` never fails for this, so a client's periodic refresh keeps working:
  it answers an empty list with `"reauth_required": true`, and the client shows a "sign in again to
  see invitations" state. The field is omitted when false, and servers before this rule never send
  it. An account with no verified email gets an empty list without the flag. For accept and decline
  the check comes after the invitation is matched to the caller, so it reveals nothing to anyone
  else.
* **Role changes and removal.** A role change names the member's current `version` (stale: 409
  `conflict`) and grants only `editor` or `viewer`; the owner's own role never changes (403). The
  owner removes members and cannot leave (403). Removing an already removed member succeeds. A
  removed member's state becomes `revoked`, their sessions on the space stop working, and their
  devices in the space are revoked. The owner's client then appends `removeDevice` for those devices
  to the space's key log, which starts a new epoch. A member invited back is re-admitted with a new
  role and `version`, and must enroll a new device id, because the key log never re-adds a removed
  one.
* **Probing.** A caller who isn't a member of a space gets 404 `not_found` for every route about it,
  identical to an unknown id, never 403. Accept, decline and cancel answer an invitation id the
  caller may not act on (not addressed to them for accept and decline, not in a space they own for
  cancel, which includes the space's other members) with the same 404 `not_found` and message as
  an id that doesn't exist.
* **Sync routes on a space session.** `/v1/ops*`, `/v1/acks`, `/v1/keylog`, `/v1/blobs/*`,
  `/v1/checkpoints*`, `/v1/devices` and `/v1/usage` behave exactly as for an account, plus:
  * a removed member gets 403 `access_revoked` on **everything**, before any other check;
  * a viewer gets 403 `forbidden` on push and blob upload;
  * only the owner may publish a checkpoint (`POST /v1/checkpoints`); editors and viewers get 403
    `forbidden`. A checkpoint is what a lagging device recovers from, and an editor could otherwise
    publish one that leaves out other members' operations. Every member may read the latest one;
  * a device registered in the space belongs to the member who registered it. A device session acts
    as that member, a device id registered by someone else is 403 `forbidden`, and only the owner may
    revoke another member's device;
  * a member may have only a limited number of live (not revoked) devices in one space; registering
    one more is 409 `conflict` (remove a device first). Re-registering an existing device doesn't
    count. The test server's cap is 10;
  * a non-owner may append to the key log only `addDevice`, `renameDevice` or `removeDevice` for a
    device they registered in the space. The server reads `entry.kind` and the device id from the
    entry body of §14 to enforce this; anything else, including an unreadable entry, is 403
    `forbidden`;
  * every `removeDevice`, the owner's included, must grant its `newEpoch` to every device that stays
    active (by the server's reading of the stored key log: the genesis device and every
    `addDevice`, minus every earlier `removeDevice`) and to `"recovery"`. Otherwise it's 422
    `validation_failed`, so no member can start an epoch the others can't read. Apart from that,
    the owner may append anything;
  * `/v1/account/key` is refused (403) on a space session. The space key is only at
    `/v1/shared-notebooks/{id}/key`.
  A real server must re-check membership in the same transaction as each write (push, blob commit,
  checkpoint, key-log append), so a removal and a concurrent write serialize.
* **Epoch keys in a space (client rule).** Every member holds the space root, and so the recovery
  key, so in a space a client trusts only the recovery grant. Each epoch's key is whatever that
  epoch's grant to `"recovery"` opens. A device grant that opens to anything else is ignored. If an
  epoch's recovery grant doesn't open, the epoch is void: members don't use it, and keep sealing
  under the last good epoch's key and number. A member can therefore append a key-log entry that
  others refuse to use, but can't give different members different keys for one epoch.
* **Storage** counts towards the owner's allowance, and when the owner is over it the space is
  read-only for everyone (reads and exports keep working).
* **Notebook history.** Sharing keeps the notebook's id and history: the owner's client
  re-publishes the notebook's operations into the space, so members see earlier versions.

The development test server implements all of this in its extended mode. Its `POST /_test/session`
accepts `"email"` (a verified sign-in email) and `"member"` (the member an account session on a
space acts as), `/_test/clock` and `/_test/advance-clock` move the clock invitations expire
on, `/_test/reauth-window {"ms"}` turns on the re-authentication check (a `/_test/session` with
`"email"` counts as a fresh verification), and `/_test/device-cap {"n"}` sets the per-member device
cap. Fixtures: `sharing-*.json`.

## 12g. Live co-editing channel (`live.v1`, protocol 1.8)

A WebSocket per shared notebook that makes collaborators' edits appear promptly and shows who is
where. Types are in `penroam_sync_protocol::live`. **The socket never writes.** Durable truth stays
the operation log of §8 and its `server_seq`; the channel only tells clients when to pull, relays
encrypted awareness, and reports membership changes. Clients always do a normal HTTP catch-up when
they connect, when they reconnect and on every hint, so a lost, late or duplicated frame costs
latency, never data. Accounts and vaults have no live channel.

**Connecting.** `GET /v1/live` with the WebSocket upgrade headers and `Authorization: Bearer` of a
**device session on the space** (never a token in the query string). The server checks, before
upgrading, that the token is valid (401 `unauthenticated`), that it's a device session on a space
(403 `forbidden` otherwise, including account sessions), that the caller is a member (404
`not_found`) whose membership and device are active (403 `access_revoked`, 403 `device_revoked`),
that the device was registered by that member (403), and that the device has fewer than the allowed
live sessions (429 `rate_limited`). When a browser sends an `Origin` header it must be on the
server's allow-list (403 otherwise); native clients send none.

**Frames** are JSON text frames tagged by `"type"`, at most `max_frame_bytes` (default 16 KiB;
clients accept 4 KiB to 64 KiB). Binary frames are refused.

| Frame | Direction | Fields |
|---|---|---|
| `hello` | C → S, first | `protocol` (at least 1.8, same major), `device_id` (the session's device), `last_server_seq`, `presence` |
| `welcome` | S → C | `session_id`, `server_seq` (the space's latest), `heartbeat_ms` (5 s to 30 s), `max_frame_bytes`, `role` |
| `committed` | S → C | `server_seq`: operations up to here are committed; pull |
| `awareness` | C → S, S → C | `payload`, `ttl_ms` (1 s to 60 s); from the server also `session_id`, `member`, `device_id` |
| `membership` | S → C | `account_id`, `role`, `state` |
| `bye` | S → C, last | `code`, `retry_after_ms?` |
| `comment_committed` | S → C (1.9) | `server_seq` of the comment stream (§12h) |
| `notification` | S → C (1.9) | `notification_id`, `space_id` (§12h) |
| `ping` / `pong` | both | none |

* **Hello.** An older protocol gets `bye upgrade_required`; a `device_id` other than the session's
  gets `bye unauthenticated`; any frame before `hello`, or a second `hello`, gets `bye
  invalid_frame`.
* **Hints.** After the server commits operations to the space's log it sends `committed` with the
  latest `server_seq` to the space's sessions. Hints are coalesced (a slow reader holds at most one)
  and may be dropped, delayed or duplicated; they never carry operations. A server with several
  instances may pass them on through any broadcast mechanism; correctness never depends on
  delivery.
* **Awareness.** `payload` is unpadded base64url of `nonce ‖ ciphertext ‖ tag`, sealed as in §13
  with the key `HKDF(space_root, info = "penroam/awareness/v1")` and associated data
  `awareness_aad(space_id, sender_device_id)`: `"penroam/awareness/v1\0"`, then each id as a u32
  little-endian length and its bytes. The plaintext is at most 2 KiB of JSON `{page_id, kind:
  "here"|"caret"|"selection"|"viewport", rect?, caret?, block_id?, color_hint?}` in page
  coordinates, so `payload` is at most 2784 characters. The server never opens it. It relays each
  awareness frame to the space's **other** sessions only, after replacing `session_id`, `member`
  and `device_id` with the sender's verified values (whatever the sender claimed), and lowers
  `ttl_ms` to at most twice its heartbeat. Receivers open the payload with the relayed `device_id`
  and show it until `ttl_ms` passes. A session whose hello said `presence: false` has its awareness
  dropped; it still receives hints and others' awareness. Viewers may share presence.
* **Heartbeat.** Clients send `ping` every `heartbeat_ms`; the server answers `pong`. The server
  re-checks membership on every client frame, at least every heartbeat, and immediately when it
  changes. A session silent for two heartbeats ends with `bye idle_timeout`.
* **Membership.** A role change or removal is sent to every session of the space as `membership`.
  A removed member's sessions get only that frame (anything queued for them is withheld) and then
  `bye access_revoked`; a revoked device's sessions get `bye access_revoked`. The client then
  switches the notebook to read-only access removal (§12f).
* **Limits.** Servers rate-limit awareness per session (recommended 30 frames/s, burst 60) and per
  space. Excess frames are dropped; sustained excess ends the session with `bye rate_limited`. Each
  session has a bounded outgoing queue: awareness to a full queue is dropped, and too many drops,
  or a hint that can't be queued, end it with `bye slow_consumer`. A frame over `max_frame_bytes`,
  malformed, binary or out of range ends it with `bye invalid_frame`.
* **Bye codes.** `access_revoked`, `slow_consumer`, `rate_limited`, `server_restart` (graceful
  shutdown, with `retry_after_ms`), `unauthenticated`, `upgrade_required`, `invalid_frame`,
  `idle_timeout`. Unknown codes read as `unknown`. Clients reconnect with full jitter (and not
  before `retry_after_ms`), except after `access_revoked`, `upgrade_required` and
  `unauthenticated` (refresh the session first).

The development test server implements the hub in-process (`InMemoryServer::live_*`) and over
WebSocket in its HTTP front end, with fault knobs to drop, duplicate and hold hints. Fixtures:
`live-*.json`.

## 12h. Comments and mentions (`comments.v1`, protocol 1.9)

Comments on a shared notebook live in the space's **comment stream**, a second durable stream next
to its operation log. Types are in `penroam_sync_protocol::comments`. The stream follows every rule
of §4 to §15a (envelope, signatures, PRSB framing, key log and epochs, idempotency by op id, gap-free
`server_seq`) with its own `server_seq`, cursors and acks; a cursor of one stream is
`invalid_cursor` on the other. Comments never enter the document's operation log, history or
checkpoints. **The server never sees comment text.**

| Route | Token | Request | Response | Who |
|---|---|---|---|---|
| `POST /v1/comments/batch` | device on a space | PRSB frame of `CommentPushItem` headers | `PushOpsResponse` | owner, editor, commenter |
| `GET /v1/comments?cursor=&limit=` | device on a space | — | PRSB frame of `PulledComment`, or `PullCommentsResponse` with `Accept: application/json` | every active member |
| `POST /v1/comments/acks` | device on a space | `AckRequest` (a comment cursor) | 204 | every active member |
| `GET /v1/notifications?cursor=&limit=` | account or device | — | `NotificationPage` | the caller |
| `PATCH /v1/notifications/{id}` | account or device | `UpdateNotificationRequest { read }` | `NotificationRecord` | the caller |
| `GET`, `PUT /v1/notification-prefs` | account or device | `NotificationPrefs` | `NotificationPrefs`, 204 | the caller |

The comment routes need a device session on a space (ordinary accounts get 403 `forbidden`); the
notification routes need the caller's own account (a vault or space session gets 403). A removed
member gets `access_revoked` and a non-member `not_found` on the comment routes, as on every space
route (§12f).

* **Roles.** `commenter` (protocol 1.9) reads the notebook and writes comments, nothing else: push,
  blob upload, checkpoints, the sealed title and member management (inviting, role changes,
  removal) answer 403 `forbidden`. Like every active member, a commenter may read the member list
  (`GET /v1/shared-notebooks/{id}/members`), which mention suggestions need. Owner, editor and
  commenter write the comment stream; a viewer reads it and gets 403 on push. The owner
  may grant `commenter` by invitation or role change. Clients before 1.9 can't read the role, and
  servers show it as `viewer` to live sessions whose hello is older than 1.9.
* **Push items.** Each PRSB item's JSON header is `CommentPushItem { envelope, thread_id, kind,
  mentions? }`: the signed `EnvelopeHeader`, plus a server-visible side-car. `thread_id` is the
  thread's random routing id. `kind` is `"comment"` for a new comment (a thread's first comment or
  a reply) and `"update"` for anything else on a thread (an edit, a deletion, resolving, reopening,
  moving the anchor); clients must send it, and a server reads an item without it as `"comment"`.
  `mentions` lists at most 20 distinct account ids. Unknown side-car fields are
  refused. The side-car is not signed and clients never rely on it; the authoritative thread and
  mentions are inside the sealed comment. Each item is checked like a document push (header, the
  envelope's device is the session's, ciphertext, idempotency, sequence reuse, quota), and is
  rejected with `validation_failed` when a mentioned account isn't an active member of the space,
  or there are more than 20 or repeats. Comment bytes count towards the owner's allowance.
* **Pulled items.** `PulledComment { server_seq, header, thread_id, member }`, where `member` is the
  account whose session pushed it. Clients still verify the signing device against the key log and
  that the device belongs to that member.
* **Payloads (client rules).** Comment payloads are sealed with `HKDF(epoch, salt = alias, info =
  "penroam/comment/v1")` instead of the notebook payload key, and decode only as comment operations
  (their own magic). A client rejects (quarantines, and reports as a security event) a comment-stream
  envelope that doesn't decode as a comment, and a document-stream envelope that does. Since the
  server lets commenters write only the comment stream, this is what stops a commenter from
  smuggling document edits. Bodies are plain text of at most 8 KiB, rendered escaped.
* **Notifications.** After a comment commits, the server creates rows per recipient, carrying ids
  only: `NotificationRecord { notification_id, space_id, thread_id, comment_op_id, kind, actor,
  created_at_ms, read }`. `kind` is `"mention"` for each mentioned account, of an item of either
  kind, and `"reply"` (for items of kind `"comment"` only) for each member who earlier pushed an
  item of kind `"comment"` in the same thread and isn't mentioned by this one. Updates neither create
  replies nor make their sender a participant, so resolving or editing a thread notifies only whom
  it mentions; a mention added by an edit notifies under the thread's real id, so thread mutes
  apply. The sender
  is never notified, nor anyone who isn't an active member or has muted the space or thread. At most
  one row exists per (recipient, comment op id, kind), so retries never notify twice; a push whose
  response was lost still notifies. Unknown kinds read as `"unknown"`. There's no email.
* **Listing.** `GET /v1/notifications` pages oldest first with an opaque cursor (at most 200 per
  page) and reports `unread` across all visible notifications. It shows only notifications from
  spaces the caller is still an active member of, so removal hides them at once.
  `PATCH /v1/notifications/{id}` marks one read or unread; anyone else's is `not_found`.
* **Mutes.** `NotificationPrefs { muted_spaces, muted_threads: [{space_id, thread_id}] }`, at most
  500 entries in each list and no repeats (`validation_failed`). `PUT` replaces the whole document.
  Mutes stop new notifications only.
* **Live.** Sessions whose hello said 1.9 or later get `comment_committed { server_seq }`
  (coalesced, like `committed`) after comments commit, and `notification { notification_id,
  space_id }` on every live session of the recipient. Both are hints: clients pull
  `/v1/comments` or `/v1/notifications`.

The development test server implements all of this in its extended mode. Fixtures: `comment-*`,
`notification-*`, `live-comment-committed.json` and `live-notification.json`.

## 12i. Attribution and checkpoint fallback (`history.v1`, protocol 1.10)

Types are in `penroam_sync_protocol::history`.

| Route | Token | Request | Response |
|---|---|---|---|
| `GET /v1/attribution?from_seq=&limit=` | device (account, vault or space) | — | `AttributionPage` |
| `GET /v1/comments/attribution?from_seq=&limit=` | device on a space | — | `AttributionPage` |
| `GET /v1/checkpoints/previous` | device | — | `CheckpointRecord`, or 404 `not_found` |

On a space these follow the membership rules of §12f: any active member may read them, whatever
their role; a removed member gets `access_revoked` and anyone else `not_found`.

* **Attribution.** `AttributionPage { items: [AttributionEntry { server_seq, op_id, account_id,
  device_id, accepted_at_ms }], next_from_seq, has_more }` lists, for each operation of the stream
  from `from_seq` on (1-based and inclusive; 0 counts as 1), the account whose session pushed it and
  when the server accepted it. `limit` defaults to 200 and is capped at 1000. In a space,
  `account_id` is the member who registered the pushing device; on an ordinary account or a vault
  it's the account. `accepted_at_ms` is 0 if the server didn't record it. Operations the server no
  longer holds have no entry, and neither has an operation whose author the server can't
  establish. `limit` bounds the operations scanned, so a page may be empty while `has_more` is
  true; `next_from_seq` is one past the last operation scanned. Clients keep paging while
  `has_more` is true and `next_from_seq` advances, and stop if it doesn't. This is metadata the server already has; there's no extra plaintext.
* **Client rules.** Attribution is the server's word, not proof. A client keys it by op id and
  shows an author only when the envelope's verified signing device equals `device_id`; otherwise it
  labels the operation unverified. Operations without an entry (for example history from before the
  notebook was shared) have no author. An operation's own time far older than `accepted_at_ms` means
  it was made offline.
* **Erased accounts.** When an account is erased, its id is replaced in attribution, member lists
  and comment authorship by a tombstone: `erased-` followed by 32 lowercase hex digits
  (`is_erased_account`). The tombstone is stable for that account and can't be turned back into
  the original id. Servers never give ordinary accounts ids with that prefix. An erased owner's
  spaces are erased with the account.
* **Two checkpoints.** A server keeps the two newest checkpoints of the document stream: a new
  checkpoint covering more operations pushes the latest down to `previous`, and one covering the
  same position replaces the latest only. It compacts at most up to the older one. A client whose
  latest checkpoint fails verification (signature, blob hash or decryption) fetches
  `/v1/checkpoints/previous`, imports it as in §15a, and pulls the tail from its `covers_cursor`. If
  that fails too, it pulls the full log, which works while nothing has been compacted.
* **Rollback.** A client remembers the highest `server_seq` and checkpoint position it has applied.
  It refuses a checkpoint older than one it has already applied and a log whose head moved
  backwards.

The development test server records attribution for both streams, keeps two checkpoints, and has
`erase_account` (also `/_test/erase-account`) and retained compaction
(`compact_to_retained_checkpoints`, `/_test/compact-retained`). Fixtures: `attribution-page.json`.

## 13. Payloads, encryption and signatures (client rules)

These rules are implemented in `penroam-sync` (`crypto.rs`, `engine.rs`). **Not independently
reviewed.**

* **Payload.** The plaintext of one envelope is one operation encoded exactly like a journal
  record (`penroam_storage::journal::encode_txn` of a single-operation notebook transaction:
  magic, length, CRC-32, binary body with column-encoded ink points). Receivers decode it with
  `decode_txn` and reject trailing bytes.
* **Header ↔ payload binding.** After decryption the operation's id, device, sequence, schema
  version and dependency set must equal the signed header, and the notebook's routing alias
  (below) must equal `notebook_id`. Any mismatch quarantines the envelope.
* **Identities.** `device_id` and `op_id` are hyphenated lowercase UUIDs. The *sync device* is
  created at enrollment and is distinct from the local library's device id. A device's local
  operations are re-sequenced into its own contiguous `device_seq`.
* **Causality.** `depends_on` carries the full version vector the device's local view had
  absorbed when the operation was made (plus its own previous sequence). Receivers deliver an
  operation only when every dependency and the device's previous sequence are delivered;
  concurrency in the merge is decided from this vector, never from server order or clocks.
* **Keys.** Each epoch has a random 32-byte content key (§14). With HKDF-SHA256:
  * notebook routing alias = `"nb-" + base64url(HMAC-SHA256(HKDF(epoch, "penroam/routing/v1"), notebook_uuid)[..16])`
  * notebook payload key = `HKDF(epoch, salt = alias, info = "penroam/notebook-content/v1")`
  * blob key = `HKDF(epoch, salt = alias, info = "penroam/blob/v1")`; blob id = `"b-" + base64url(HMAC(HKDF(epoch, "penroam/blob-id/v1"), alias ‖ asset_sha256)[..20])`
* **Encryption.** XChaCha20-Poly1305. Ciphertext = `nonce(24) ‖ ciphertext ‖ tag(16)`, so
  `ciphertext_length = 40 + payload length`. Associated data = `canonical_aad_bytes(header)`.
  The nonce is `HMAC-SHA256(key, "penroam/nonce/v1" ‖ op_id ‖ SHA-256(payload))[..24]`, so a
  retried operation produces the same ciphertext (required by the server's idempotency check)
  and different plaintexts never share a nonce.
* **Signature.** Ed25519 by the sync device over `canonical_signing_bytes(header)`. Receivers
  look up the signer in the verified key log, verify the signature, check the ciphertext hash,
  and only then decrypt. Failures are quarantined, never applied, and surfaced as a security
  alert.
* **Unknown schema.** A header with a newer `op_schema_version` is kept encrypted and parked;
  the client reports `needsUpgrade` and loses nothing.

## 14. Key log

An append-only list of opaque entries per account (`/v1/keylog`). The server only enforces
"append at the current length". Each entry is JSON
`{"body": base64url(body_json), "signer": "account"|<device_id>, "sig": base64url(ed25519)}`,
signed over `"penroam/keylog/v1\0" ‖ body_json`. The body is
`{"v": 1, "index": n, "prev": hex(SHA-256(previous entry bytes)), "entry": …}` with:

| `entry.kind` | Signed by | Content |
|---|---|---|
| `genesis` (index 0 only) | account key | account public key, recovery public key, first device certificate, epoch 1 key wrapped to that device and to the recovery key |
| `addDevice` | an active member, or the account key | device certificate (id, Ed25519 and X25519 public keys, label), every epoch key wrapped to it |
| `removeDevice` | an active member, or the account key | device id, `new_epoch = current + 1`, the new key wrapped to every remaining device and to the recovery key, and `lastSeq`: the removed device's highest sequence the remover had received (it pulls first). Clients refuse that device's operations above `lastSeq`, so a misbehaving server cannot deliver writes it made after removal. Entries without `lastSeq` impose no cutoff |

A `renameDevice` entry changes an active device's label and nothing else. It is signed by an
active member or the account key, and carries the device id and a label of at most 128 bytes
that is not blank. Older clients do not know this kind and reject the log, so they stop syncing
until updated; no local data is affected.

* The **root secret** (32 bytes) derives the account signing key and the recovery X25519 key. As
  a **recovery code** it's `PRK1-` + Crockford base32 with a 2-byte checksum. Devices do not store
  it. An account's is on the server (§12e); a vault's reaches the server only inside its lock.
* Key wrapping: X25519 ephemeral-static, HKDF-SHA256 (salt = ephemeral ‖ recipient public
  keys, info = `"penroam/wrap/v1" ‖ context`), XChaCha20-Poly1305 with the context as
  associated data; context = `"penroam/epoch-grant/v1/<epoch>/<recipient>"`.
* Clients verify the whole chain, pin `(account key, length, head hash)` and reject a log that
  rewrites a verified prefix. The server can withhold new entries but cannot inject a device
  or change history.
* **Adding a device.** A device that holds the root secret registers its keys and appends
  `addDevice`, signed by the account key, with every epoch key wrapped to itself. It gets the root
  from the server (an account) or from a passphrase lock or recovery code (a vault), and verifies the
  whole log against that root first.

## 15. Blobs

Assets are uploaded **before** any operation that references them, encrypted with the blob key
(nonce derived as in §13, associated data = routing alias), under the opaque blob id. Uploads
are idempotent (same id and bytes → `duplicate`). Receivers download, decrypt, verify the
asset's SHA-256, write it atomically, and only then make it visible.

## 15a. Checkpoints

A checkpoint lets a device that fell behind recover after the server compacted history
(capability `checkpoints.v1`).

* **Content:** the creator's whole operation log in log order (which is causal order), encoded
  as `"PRCP" ‖ u16 version (1) ‖ u32 count ‖ (u32 meta-json length ‖ meta json ‖ u32 record
  length ‖ record)*`. The meta names the operation id, device, sequence, notebook, epoch and the
  SHA-256 its envelope ciphertext has; the record is the §13 payload.
* **Encryption:** XChaCha20-Poly1305 with `HKDF(epoch, info = "penroam/checkpoint/v1")`, nonce
  derived as in §13, associated data `"penroam/checkpoint-blob/v1"`, uploaded as a blob.
* **Record:** `CheckpointRecord { covers_cursor, covers_server_seq, blob_id, blob_sha256,
  blob_length, key_epoch, created_by, signature }`, signed with Ed25519 over
  `canonical_checkpoint_bytes` (domain `"penroam/checkpoint/v1\0"`, then every field except the
  signature, same integer/string encoding as §5). The server keeps the latest record per
  account, checks that the blob exists with that hash and length, that the cursor matches
  `covers_server_seq`, and that records never move backwards. It should compact only up to the
  latest checkpoint; with `history.v1` it keeps the previous one too and compacts only up to that
  (§12i).
* **Recovery:** on `cursor_expired`/`checkpoint_required` the client fetches the latest record,
  requires its signer to be a *current* member, verifies the signature, the blob hash and the
  AEAD, then imports each operation it lacks in order. Each must continue its device's sequence
  and pass the removal cutoff (§14). The cursor then moves to `covers_cursor`. Local operations
  are untouched; they were pushed before pulling.
* **Creation:** clients publish a checkpoint after their log grew by 500 operations (and on
  demand), but not while envelopes are parked, since those would not be covered.

## 16. Not implemented yet

* **Server retention policy:** real compaction and retention windows belong to the hosted
  server. The testkit only *simulates* compaction (`/_test/compact`, `/_test/expire-cursors`).
* **Production server:** the hosted server is private and not part of this repository. The
  public side of its sign-in is §12a; the OpenAPI description is
  [`openapi.yaml`](openapi.yaml) (hand-written; a test checks that it lists every route).
* **Independent security review** of §13–§14 and published cross-language `crypto-vectors.json`
  (the Rust crate pins its own vectors in tests).
* **Release tooling:** filling `git_sha` in the contract manifest, and the cross-check test of
  the duplicated format constants against storage/core.
