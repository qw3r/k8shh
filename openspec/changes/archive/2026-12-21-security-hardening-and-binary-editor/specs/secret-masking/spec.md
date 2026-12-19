## MODIFIED Requirements

### Requirement: Selective Recursive JSON Masking
In `Smart` mode, JSON objects and arrays MUST be masked recursively at the field level so sensitive fields are redacted (`"••••"`) while non-sensitive sibling fields remain readable. Keys whose normalized name contains `escher` SHALL NOT be whole-object masked.

#### Scenario: Selective recursive JSON masking
- **WHEN** mask mode is `Smart` and a value parses as a JSON object or array
- **THEN** non-empty string values under sensitive field names (or whose value looks like a secret) are replaced with `"••••"`, numbers/booleans under sensitive field names become `"••••"`, and connection strings inside JSON strings have their passwords masked

#### Scenario: Escher key pool partial masking
- **WHEN** mask mode is `Smart` and key is `ESCHER_KEY_POOL` containing `[{"keyId":"billing_storefront_v1","secret":"escher_super_secret_key","acceptOnly":0}]`
- **THEN** `keyId` and `acceptOnly` remain visible while `secret` renders as `"••••"`

### Requirement: Cross-View Masking Consistency
The active mask mode SHALL be enforced consistently across the secret list, search filter (preventing probing hidden values in `HideAll`), `ValueModal` `View`, `KeyDiff` modal, and `ConfirmSave` diff preview.

#### Scenario: Masked diff notice when masked representations match
- **WHEN** a changed entry's old and new values differ in plaintext/bytes but render identically under the active mask mode
- **THEN** `KeyDiff` and `ConfirmSave` display `"Value changed (masked — press Alt+h / ⌥h to reveal)."`

#### Scenario: HideAll mode blocks value probing during search
- **WHEN** mask mode is `HideAll` and the user filters the list
- **THEN** matching evaluates entry keys only and does not match against secret values
