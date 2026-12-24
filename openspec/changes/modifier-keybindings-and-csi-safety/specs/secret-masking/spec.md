## MODIFIED Requirements

### Requirement: Mask Modes and Cycling Order
The application SHALL support three masking modes—`Smart` (default), `Reveal`, and `HideAll`—and cycle them in the order `Smart → Reveal → HideAll → Smart`. Empty values MUST always render empty in every mode.

#### Scenario: Cycling mask modes via keyboard
- **WHEN** the user presses `Alt+h` / `Alt+H` / `˙` outside text-editing modes (or selects `: v m` in the Action Menu)
- **THEN** the mask mode advances `Smart → Reveal → HideAll → Smart`
- **AND** the toolbar badge updates to ` HIDE: smart `, ` REVEALED `, or ` HIDE: all `

#### Scenario: Bare H does not cycle mask mode
- **WHEN** the user presses bare `H` in `Browse` mode
- **THEN** the mask mode does not change (avoiding the `ESC [ H` split-escape trap)

#### Scenario: HideAll masks every non-empty value without exemptions
- **WHEN** mask mode is `HideAll`
- **THEN** every non-empty value renders as `"••••••••"`
