# Type aliases in the OpenAPI document

**Rule.** A field whose type is an alias of a primitive says its real type:
`#[schema(value_type = i64)]`, and likewise `Option<i64>`, `Vec<i64>`. A `serde_json::Value` needs nothing.

**Measured** with `utoipa` 6.0 on the probe of `crates/wzdr-server/examples/openapi.rs`:

```rust
type Timestamp = i64;
type CardId = i64;
struct Probe { card: CardId, ended_at: Option<Timestamp>, payload: serde_json::Value }
```

prints these schemas (`make types`, then `openapi.json`):

```json
{
  "Probe": {
    "type": "object",
    "required": [
      "card",
      "payload"
    ],
    "properties": {
      "card": {
        "$ref": "#/components/schemas/i64"
      },
      "ended_at": {
        "oneOf": [
          {
            "$ref": "#/components/schemas/i64"
          },
          {
            "type": "null"
          }
        ]
      },
      "payload": {}
    }
  },
  "i64": {
    "type": "integer",
    "format": "int64"
  }
}
```

The aliases do not come out as `integer`: they are references to a schema called `i64`. That schema **is**
registered, so the document is valid, but it leaks into `schema.d.ts` as `components["schemas"]["i64"]`, and the
name says nothing of what the field holds. `serde_json::Value` is free-form (`{}`), as wanted.

With the override, tried on the same probe, `card` is `{"type": "integer", "format": "int64"}`, `ended_at` is
`{"type": ["integer", "null"], "format": "int64"}`, a `Vec<CardId>` is an array of integers, and no `i64`
schema is left.
