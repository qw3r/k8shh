## MODIFIED Requirements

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
