# secret-masking Specification

## Purpose
Defines display masking modes (`Smart`, `Reveal`, and `HideAll`), mode cycling, recursive JSON masking, URI credential redaction, sensitive key/value heuristics, and consistent masking enforcement across all views.

## Requirements

### Requirement: Mask Modes and Cycling Order
The application SHALL support three masking modes—`Smart` (default), `Reveal`, and `HideAll`—and cycle them in the order `Smart → Reveal → HideAll → Smart`. Empty values MUST always render empty in every mode.

#### Scenario: Cycling mask modes via keyboard
- **WHEN** the user presses `Alt+h` (`⌥h` on macOS) or `H` outside text-editing modes
- **THEN** the mask mode advances `Smart → Reveal → HideAll → Smart`
- **AND** the toolbar badge updates to ` HIDE: smart `, ` REVEALED `, or ` HIDE: all `

#### Scenario: HideAll masks every non-empty value without exemptions
- **WHEN** mask mode is `HideAll`
- **THEN** every non-empty value renders as `"••••••••"`

### Requirement: Selective Recursive JSON Masking
In `Smart` mode, JSON objects and arrays MUST be masked recursively at the field level so sensitive fields are redacted (`"••••"`) while non-sensitive sibling fields remain readable. Keys whose normalized name contains `escher` SHALL NOT be whole-object masked.

#### Scenario: Selective recursive JSON masking
- **WHEN** mask mode is `Smart` and a value parses as a JSON object or array
- **THEN** non-empty string values under sensitive field names (or whose value looks like a secret) are replaced with `"••••"`, numbers/booleans under sensitive field names become `"••••"`, and connection strings inside JSON strings have their passwords masked

#### Scenario: Escher key pool partial masking
- **WHEN** mask mode is `Smart` and key is `ESCHER_KEY_POOL` containing `[{"keyId":"billing_storefront_v1","secret":"escher_super_secret_key","acceptOnly":0}]`
- **THEN** `keyId` and `acceptOnly` remain visible while `secret` renders as `"••••"`

### Requirement: Smart Masking for Connection Strings, Sensitive Names, and Secret Prefixes
In `Smart` mode, keys starting with `FLIPPER_` (case-sensitive) MUST remain unmasked. For other keys, the application SHALL redact passwords inside URI credentials and mask full values (`"••••••••"`) for sensitive key names, PEM private keys, and recognized secret token prefixes.

#### Scenario: FLIPPER_ prefix exemption
- **WHEN** mask mode is `Smart` and a key starts with `"FLIPPER_"` (for example `FLIPPER_CHECKOUT_TOKEN_V2`)
- **THEN** its value is displayed unmasked

#### Scenario: URI connection string password redaction
- **WHEN** mask mode is `Smart` and a value contains `scheme://user:password@host`
- **THEN** only the non-empty password portion is replaced with `"••••"` while scheme, username, host, port, path, and query remain visible

#### Scenario: Sensitive key-name and token-prefix matching
- **WHEN** mask mode is `Smart` and the key name matches any of the 25 sensitive substrings (`secret`, `token`, `apikey`, `password`, `passwd`, `dbpass`, `pwd`, `privatekey`, `tlskey`, `sshkey`, `rsakey`, `masterkey`, `clientkey`, `accesskey`, `signingkey`, `encryptionkey`, `authkey`, `credential`, `passphrase`, `bearer`, `jwt`, `hmac`, `stripekey`, `stripelivekey`, `stripetestkey`) or the value is a PEM private key or starts with one of the 20 token prefixes (`AKIA`, `ASIA`, `ghp_`, etc.)
- **THEN** the value renders as `"••••••••"`

### Requirement: Cross-View Masking Consistency
The active mask mode SHALL be enforced consistently across the secret list, search filter (preventing probing hidden values in `HideAll`), `ValueModal` `View`, `KeyDiff` modal, and `ConfirmSave` diff preview.

#### Scenario: Masked diff notice when masked representations match
- **WHEN** a changed entry's old and new values differ in plaintext/bytes but render identically under the active mask mode
- **THEN** `KeyDiff` and `ConfirmSave` display `"Value changed (masked — press Alt+h / ⌥h to reveal)."`

#### Scenario: HideAll mode blocks value probing during search
- **WHEN** mask mode is `HideAll` and the user filters the list
- **THEN** matching evaluates entry keys only and does not match against secret values
