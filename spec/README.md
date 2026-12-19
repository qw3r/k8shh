# k8shh Formal Specification (Quint)

[`k8shh.qnt`](k8shh.qnt) is a [Quint](https://quint-lang.org/) state-machine model of `k8shh`'s reducer (`src/state/store.rs`), merge-patch builder (`src/k8s/secrets.rs`), backup staging (`src/k8s/backups.rs`), undo/redo stack, origin-aware `ValueModal` editing, and dirty-guard confirmation flows.

## State Machine

```mermaid
stateDiagram-v2
    [*] --> Browse : init

    state Browse {
        [*] --> ToolbarZone
        ToolbarZone --> EntriesList : moveDown
        EntriesList --> ToolbarZone : moveUp (at top / empty)
        EntriesList --> EntriesList : moveUp / moveDown / delete / undo / redo / cycleMaskMode
    }

    Browse --> EditName : addEntry / startEditName (non-binary)
    EditName --> Browse : commitEditName / cancelInlineEdit

    Browse --> EditValue : startEditValue (non-binary)
    EditValue --> Browse : commitEditValue / cancelInlineEdit

    Browse --> ValueModal_View : openValueModalView
    Browse --> ValueModal_Edit : openValueModalEdit (origin = FromList, non-binary)

    state "ValueModal" as ValueModal {
        state "ModalView" as ValueModal_View
        state "ModalEdit" as ValueModal_Edit

        ValueModal_View --> ValueModal_Edit : valueModalSwitchToEdit (origin = FromView)
        ValueModal_Edit --> ValueModal_Edit : valueModalType / valueModalEsc (jsonInvalid)
        ValueModal_Edit --> ValueModal_View : valueModalEsc (valid & origin = FromView)
    }

    ValueModal_View --> Browse : valueModalEsc
    ValueModal_Edit --> Browse : valueModalEsc (valid & origin = FromList)

    Browse --> KeyDiff : openKeyDiff (entryIsChanged)
    KeyDiff --> Browse : closeKeyDiff

    Browse --> BackupModal : openBackups (backups non-empty)
    BackupModal --> BackupModal : restoreBackupKey (stages into working copy)
    BackupModal --> Browse : closeBackups

    Browse --> Help : openHelp
    Help --> Browse : closeHelp

    Browse --> ConfirmSave : openConfirmSave (dirty & no blank/dup keys)
    ConfirmSave --> Browse : confirmSave (merge patch + append backup + clear undo/redo)
    ConfirmSave --> Browse : cancelConfirmSave

    Browse --> ConfirmDiscard : requestQuit (dirty) / requestReset (dirty)
    ConfirmDiscard --> Browse : confirmDiscard (PendingReset) / cancelDiscard
    ConfirmDiscard --> [*] : confirmDiscard (PendingQuit)
    Browse --> [*] : requestQuit (clean)
```

## Safety Invariants

| Invariant | Guarantee |
|---|---|
| `invUniqueEntryIds` | All entries in the working copy have distinct IDs |
| `invSelectedIndexInBounds` | `selectedIndex` is `0` when empty, otherwise `0 <= selectedIndex < entries.length()` |
| `invActiveEntryExists` | Any mode referencing an `EntryId` (`EditName`, `EditValue`, `ValueModal`, `KeyDiff`) points to an existing entry |
| `invNoSaveWithInvalidKeys` | `ConfirmSave` is only reachable when dirty and free of blank or duplicate keys |
| `invBinaryValuesNeverMutated` | Binary secret entries are never overwritten |
| `invCleanEntriesHaveEmptyPatch` | A clean working copy always yields an empty merge patch (`upserts = {}`, `deletes = {}`) |
| `invClusterMatchesOriginalAfterSave` | Immediately after `confirmSave`, every entry in `original` matches `clusterSecret` |
| `invFlipperIgnoredBySmartMask` | In `Smart` mask mode, environment variables with the `FLIPPER_` prefix are never masked |

## Running

```sh
# Typecheck
mise x npm:@informalsystems/quint@0.35.0 -- quint typecheck spec/k8shh.qnt

# Simulate and check all invariants
mise x npm:@informalsystems/quint@0.35.0 -- quint run spec/k8shh.qnt --invariant=allInvariants --max-samples=2000 --max-steps=40

# Export an ITF trace for the VS Code ITF Trace Viewer
mise x npm:@informalsystems/quint@0.35.0 -- quint run spec/k8shh.qnt --invariant=allInvariants --out-itf=spec/trace.itf.json

# Interactive REPL
mise x npm:@informalsystems/quint@0.35.0 -- quint -r spec/k8shh.qnt::k8shh
```
